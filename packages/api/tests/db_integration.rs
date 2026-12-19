//! Integration tests for the database layer.
//!
//! Each test runs in an isolated database created and migrated by `sqlx::test`,
//! then dropped automatically on teardown.
//!
//! These tests are gated behind the `integration-tests` feature so that a plain
//! `cargo test` (which has no Postgres available) never runs them. To run them,
//! set `DATABASE_URL` or `TEST_DATABASE_URL` pointing to a Postgres instance and
//! enable the feature:
//!
//!   TEST_DATABASE_URL=postgres://user:pass@localhost/postgres \
//!     cargo test -p api --features integration-tests --test db_integration

#[cfg(feature = "integration-tests")]
use chrono::NaiveDate;
#[cfg(feature = "integration-tests")]
use rust_decimal::Decimal;
#[cfg(feature = "integration-tests")]
use sqlx::PgPool;
#[cfg(feature = "integration-tests")]
use uuid::Uuid;

// ── helpers ──────────────────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
async fn create_household(pool: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO households (name, invite_code) VALUES ('Test Household', $1) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap()
}

#[cfg(feature = "integration-tests")]
async fn insert_tx(
    pool: &PgPool,
    household_id: Uuid,
    date: NaiveDate,
    description: &str,
    amount: Decimal,
    dedup_hash: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO transactions \
         (date, description, amount, source, currency, dedup_hash, is_pending, household_id) \
         VALUES ($1, $2, $3, 'amex', 'SEK', $4, false, $5) \
         RETURNING id",
    )
    .bind(date)
    .bind(description)
    .bind(amount)
    .bind(dedup_hash)
    .bind(household_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[cfg(feature = "integration-tests")]
async fn insert_category(pool: &PgPool, household_id: Uuid, name: &str, color: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO categories (name, color, household_id, ignored) \
         VALUES ($1, $2, $3, false) RETURNING id",
    )
    .bind(name)
    .bind(color)
    .bind(household_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[cfg(feature = "integration-tests")]
async fn insert_subcategory(
    pool: &PgPool,
    household_id: Uuid,
    parent_id: Uuid,
    name: &str,
    color: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO categories (name, color, parent_id, household_id, ignored) \
         VALUES ($1, $2, $3, $4, false) RETURNING id",
    )
    .bind(name)
    .bind(color)
    .bind(parent_id)
    .bind(household_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[cfg(feature = "integration-tests")]
fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[cfg(feature = "integration-tests")]
fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

// ── deduplication ────────────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn on_conflict_skips_duplicate_in_same_household(pool: PgPool) {
    let hid = create_household(&pool).await;

    insert_tx(
        &pool,
        hid,
        date(2026, 1, 15),
        "ICA FOCUS",
        dec("-100.00"),
        "hash-001",
    )
    .await;

    // Second insert with same household + dedup_hash: ON CONFLICT DO NOTHING.
    let affected = sqlx::query(
        "INSERT INTO transactions \
         (date, description, amount, source, currency, dedup_hash, is_pending, household_id) \
         VALUES ('2026-01-15', 'ICA FOCUS', -100.00, 'amex', 'SEK', $1, false, $2) \
         ON CONFLICT (household_id, dedup_hash) DO NOTHING",
    )
    .bind("hash-001")
    .bind(hid)
    .execute(&pool)
    .await
    .unwrap()
    .rows_affected();

    assert_eq!(affected, 0, "duplicate within household should be skipped");

    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM transactions WHERE household_id = $1")
            .bind(hid)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(count, 1);
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn same_dedup_hash_allowed_across_households(pool: PgPool) {
    let h1 = create_household(&pool).await;
    let h2 = create_household(&pool).await;

    insert_tx(
        &pool,
        h1,
        date(2026, 1, 15),
        "ICA",
        dec("-100.00"),
        "shared-hash",
    )
    .await;
    insert_tx(
        &pool,
        h2,
        date(2026, 1, 15),
        "ICA",
        dec("-100.00"),
        "shared-hash",
    )
    .await;

    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transactions")
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(
        total, 2,
        "same hash in different households should both be stored"
    );
}

// ── household isolation ───────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn transactions_isolated_by_household(pool: PgPool) {
    let h1 = create_household(&pool).await;
    let h2 = create_household(&pool).await;

    insert_tx(
        &pool,
        h1,
        date(2026, 1, 15),
        "Expense A",
        dec("-100.00"),
        "hash-h1",
    )
    .await;

    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM transactions WHERE household_id = $1")
            .bind(h2)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(
        count, 0,
        "household B should not see household A's transactions"
    );
}

// ── category hierarchy ───────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn category_list_query_orders_parents_before_subcategories(pool: PgPool) {
    let hid = create_household(&pool).await;

    let food_id = insert_category(&pool, hid, "Food", "#ff0000").await;
    let transport_id = insert_category(&pool, hid, "Transport", "#00ff00").await;
    let groceries_id = insert_subcategory(&pool, hid, food_id, "Groceries", "#ff8800").await;
    let restaurant_id = insert_subcategory(&pool, hid, food_id, "Restaurant", "#ff4400").await;
    let _ = transport_id;

    let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, parent_id FROM categories WHERE household_id = $1 \
         ORDER BY COALESCE(parent_id, id), parent_id NULLS FIRST, name",
    )
    .bind(hid)
    .fetch_all(&pool)
    .await
    .unwrap();

    let pos = |target: Uuid| rows.iter().position(|(id, _)| *id == target).unwrap();

    assert!(
        pos(food_id) < pos(groceries_id),
        "parent Food should appear before subcategory Groceries"
    );
    assert!(
        pos(food_id) < pos(restaurant_id),
        "parent Food should appear before subcategory Restaurant"
    );
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn delete_parent_cascades_and_unclassifies_transactions(pool: PgPool) {
    let hid = create_household(&pool).await;

    let parent_id = insert_category(&pool, hid, "Food", "#ff0000").await;
    let sub_id = insert_subcategory(&pool, hid, parent_id, "Groceries", "#00ff00").await;

    let tx_id = insert_tx(
        &pool,
        hid,
        date(2026, 1, 15),
        "ICA",
        dec("-100.00"),
        "hash-casc",
    )
    .await;
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(sub_id)
        .bind(tx_id)
        .execute(&pool)
        .await
        .unwrap();

    // Deleting the parent category cascades to the subcategory (ON DELETE CASCADE),
    // which then triggers ON DELETE SET NULL on the transaction.
    sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(parent_id)
        .execute(&pool)
        .await
        .unwrap();

    let sub_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM categories WHERE id = $1")
        .bind(sub_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sub_count, 0, "subcategory should be cascade-deleted");

    let cat_id: Option<Uuid> =
        sqlx::query_scalar("SELECT category_id FROM transactions WHERE id = $1")
            .bind(tx_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        cat_id.is_none(),
        "transaction should be unclassified after its category is deleted"
    );
}

// ── transaction filters ───────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn unprocessed_filter_excludes_classified_and_pending(pool: PgPool) {
    let hid = create_household(&pool).await;
    let cat_id = insert_category(&pool, hid, "Food", "#ff0000").await;

    let classified_id = insert_tx(
        &pool,
        hid,
        date(2026, 1, 15),
        "Classified",
        dec("-100.00"),
        "hash-cl",
    )
    .await;
    let _unclassified_id = insert_tx(
        &pool,
        hid,
        date(2026, 1, 14),
        "Unclassified",
        dec("-50.00"),
        "hash-un",
    )
    .await;

    // Insert a pending transaction (is_pending = true).
    sqlx::query(
        "INSERT INTO transactions \
         (date, description, amount, source, currency, dedup_hash, is_pending, household_id) \
         VALUES ($1, 'Pending purchase', -75.00, 'nordea', 'SEK', 'hash-pend', true, $2)",
    )
    .bind(date(2026, 1, 13))
    .bind(hid)
    .execute(&pool)
    .await
    .unwrap();

    // Classify the first transaction.
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(cat_id)
        .bind(classified_id)
        .execute(&pool)
        .await
        .unwrap();

    // Unprocessed = category IS NULL AND NOT pending.
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions \
         WHERE household_id = $1 AND category_id IS NULL AND is_pending = false",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(
        count, 1,
        "only one unclassified, non-pending transaction expected"
    );
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn date_range_filter_returns_matching_transactions(pool: PgPool) {
    let hid = create_household(&pool).await;

    insert_tx(
        &pool,
        hid,
        date(2026, 1, 10),
        "January",
        dec("-100.00"),
        "hash-jan",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 2, 15),
        "February",
        dec("-200.00"),
        "hash-feb",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 3, 20),
        "March",
        dec("-300.00"),
        "hash-mar",
    )
    .await;

    let descriptions: Vec<String> = sqlx::query_scalar(
        "SELECT description FROM transactions \
         WHERE household_id = $1 AND date >= $2 AND date <= $3 \
         ORDER BY date",
    )
    .bind(hid)
    .bind(date(2026, 2, 1))
    .bind(date(2026, 2, 28))
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(descriptions, vec!["February"]);
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn category_filter_returns_only_matching_transactions(pool: PgPool) {
    let hid = create_household(&pool).await;
    let food_id = insert_category(&pool, hid, "Food", "#ff0000").await;
    let transport_id = insert_category(&pool, hid, "Transport", "#00ff00").await;

    let food_tx = insert_tx(
        &pool,
        hid,
        date(2026, 1, 10),
        "ICA",
        dec("-100.00"),
        "hash-food",
    )
    .await;
    let transport_tx = insert_tx(
        &pool,
        hid,
        date(2026, 1, 11),
        "SL Card",
        dec("-50.00"),
        "hash-sl",
    )
    .await;

    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(food_id)
        .bind(food_tx)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(transport_id)
        .bind(transport_tx)
        .execute(&pool)
        .await
        .unwrap();

    let descriptions: Vec<String> = sqlx::query_scalar(
        "SELECT description FROM transactions \
         WHERE household_id = $1 AND category_id = $2",
    )
    .bind(hid)
    .bind(food_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(descriptions, vec!["ICA"]);
}

// ── dashboard: expenses / income aggregation ─────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn dashboard_aggregation_sums_expenses_and_income(pool: PgPool) {
    let hid = create_household(&pool).await;

    insert_tx(
        &pool,
        hid,
        date(2026, 6, 1),
        "Expense A",
        dec("-100.00"),
        "hash-e1",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 6, 5),
        "Expense B",
        dec("-250.00"),
        "hash-e2",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 6, 10),
        "Income",
        dec("3000.00"),
        "hash-i1",
    )
    .await;

    let month_start = date(2026, 6, 1);
    let (expenses, income): (Decimal, Decimal) = sqlx::query_as(
        "SELECT \
           COALESCE(SUM(amount) FILTER (WHERE amount < 0), 0), \
           COALESCE(SUM(amount) FILTER (WHERE amount > 0), 0) \
         FROM transactions t \
         LEFT JOIN categories c ON c.id = t.category_id \
         WHERE t.household_id = $1 AND t.date >= $2 AND t.is_pending = false \
           AND COALESCE(c.ignored, false) = false",
    )
    .bind(hid)
    .bind(month_start)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(expenses, dec("-350.00"));
    assert_eq!(income, dec("3000.00"));
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn dashboard_excludes_ignored_categories(pool: PgPool) {
    let hid = create_household(&pool).await;

    // Insert an "ignored" category.
    let ignored_id: Uuid = sqlx::query_scalar(
        "INSERT INTO categories (name, color, household_id, ignored) \
         VALUES ('Savings transfer', '#888888', $1, true) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let normal_tx = insert_tx(
        &pool,
        hid,
        date(2026, 6, 1),
        "Coffee",
        dec("-50.00"),
        "hash-cof",
    )
    .await;
    let ignored_tx = insert_tx(
        &pool,
        hid,
        date(2026, 6, 2),
        "Savings",
        dec("-1000.00"),
        "hash-sav",
    )
    .await;

    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(ignored_id)
        .bind(ignored_tx)
        .execute(&pool)
        .await
        .unwrap();

    let _ = normal_tx;

    let expenses: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount) FILTER (WHERE amount < 0), 0) \
         FROM transactions t \
         LEFT JOIN categories c ON c.id = t.category_id \
         WHERE t.household_id = $1 AND t.date >= $2 AND t.is_pending = false \
           AND COALESCE(c.ignored, false) = false",
    )
    .bind(hid)
    .bind(date(2026, 6, 1))
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(
        expenses,
        dec("-50.00"),
        "ignored category transactions should be excluded from totals"
    );
}

// ── spending over time ────────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn spending_over_time_groups_by_month_and_day(pool: PgPool) {
    let hid = create_household(&pool).await;

    insert_tx(
        &pool,
        hid,
        date(2026, 1, 10),
        "Jan A",
        dec("-100.00"),
        "hash-j1",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 1, 20),
        "Jan B",
        dec("-200.00"),
        "hash-j2",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 2, 5),
        "Feb A",
        dec("-150.00"),
        "hash-f1",
    )
    .await;
    insert_tx(
        &pool,
        hid,
        date(2026, 2, 15),
        "Feb salary",
        dec("3000.00"),
        "hash-f2",
    )
    .await;

    let fetch = |bucket: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (NaiveDate, Decimal, Decimal)>(
                api::server_fns::analytics::SPENDING_OVER_TIME_SQL,
            )
            .bind(hid)
            .bind(date(2026, 1, 1))
            .bind(date(2026, 12, 31))
            .bind(None::<Uuid>)
            .bind(bucket)
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(
        fetch("month").await,
        vec![
            (date(2026, 1, 1), dec("300"), dec("0")),
            (date(2026, 2, 1), dec("150"), dec("3000")),
        ]
    );
    assert_eq!(
        fetch("day").await,
        vec![
            (date(2026, 1, 10), dec("100"), dec("0")),
            (date(2026, 1, 20), dec("200"), dec("0")),
            (date(2026, 2, 5), dec("150"), dec("0")),
            (date(2026, 2, 15), dec("0"), dec("3000")),
        ]
    );
}

// ── auto-categorization rules ────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
async fn insert_rule(
    pool: &PgPool,
    household_id: Uuid,
    pattern: &str,
    category_id: Uuid,
    for_user: Option<Uuid>,
) -> Uuid {
    sqlx::query_scalar(api::rules::UPSERT_RULE_SQL)
        .bind(household_id)
        .bind(pattern)
        .bind(category_id)
        .bind(for_user)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[cfg(feature = "integration-tests")]
async fn category_of(pool: &PgPool, tx_id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT category_id FROM transactions WHERE id = $1")
        .bind(tx_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn rules_sort_unsorted_booked_transactions_longest_pattern_first(pool: PgPool) {
    let hid = create_household(&pool).await;
    let other = create_household(&pool).await;
    let food = insert_category(&pool, hid, "Food", "#111111").await;
    let groceries = insert_subcategory(&pool, hid, food, "Groceries", "#222222").await;
    let big_shop = insert_subcategory(&pool, hid, food, "Big shop", "#333333").await;
    let fun = insert_category(&pool, hid, "Fun", "#444444").await;
    let other_food = insert_category(&pool, other, "Food", "#555555").await;

    let member: Uuid = sqlx::query_scalar(
        "INSERT INTO users (provider, provider_id, household_id)
         VALUES ('test', 'rule-member', $1) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();
    insert_rule(&pool, hid, "ica", groceries, None).await;
    insert_rule(&pool, hid, "ICA Maxi", big_shop, Some(member)).await;
    insert_rule(&pool, other, "ica", other_food, None).await;

    let d = date(2026, 3, 1);
    let maxi = insert_tx(&pool, hid, d, "ICA MAXI LINDHAGEN", dec("-900"), "r1").await;
    let nara = insert_tx(&pool, hid, d, "ica nära", dec("-120"), "r2").await;
    let netflix = insert_tx(&pool, hid, d, "NETFLIX.COM", dec("-129"), "r3").await;
    let sorted = insert_tx(&pool, hid, d, "ICA KVANTUM", dec("-300"), "r4").await;
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(fun)
        .bind(sorted)
        .execute(&pool)
        .await
        .unwrap();
    let pending: Uuid = sqlx::query_scalar(
        "INSERT INTO transactions \
         (date, description, amount, source, currency, dedup_hash, is_pending, household_id) \
         VALUES (NULL, 'ICA PENDING', -50, 'nordea', 'SEK', 'r5', true, $1) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();
    let foreign = insert_tx(&pool, other, d, "ICA MAXI", dec("-10"), "r6").await;

    let result = sqlx::query(api::rules::APPLY_RULES_SQL)
        .bind(hid)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(result.rows_affected(), 2);
    assert_eq!(
        category_of(&pool, maxi).await,
        Some(big_shop),
        "longest wins"
    );
    assert_eq!(category_of(&pool, nara).await, Some(groceries));
    for (transaction, expected) in [(maxi, Some(member)), (nara, None), (sorted, None)] {
        let recipient: Option<Uuid> =
            sqlx::query_scalar("SELECT for_user FROM transactions WHERE id = $1")
                .bind(transaction)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(recipient, expected);
    }
    assert_eq!(category_of(&pool, netflix).await, None, "no rule matches");
    assert_eq!(
        category_of(&pool, sorted).await,
        Some(fun),
        "already sorted"
    );
    assert_eq!(
        category_of(&pool, pending).await,
        None,
        "pending is skipped"
    );
    assert_eq!(category_of(&pool, foreign).await, None, "other household");
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn rule_with_same_text_in_other_case_is_repointed(pool: PgPool) {
    let hid = create_household(&pool).await;
    let a = insert_category(&pool, hid, "A", "#111111").await;
    let b = insert_category(&pool, hid, "B", "#222222").await;

    let member: Uuid = sqlx::query_scalar(
        "INSERT INTO users (provider, provider_id, household_id)
         VALUES ('test', 'spotify-member', $1) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();
    let first = insert_rule(&pool, hid, "Spotify", a, Some(member)).await;
    let second = insert_rule(&pool, hid, "SPOTIFY", b, None).await;
    assert_eq!(first, second, "same rule updated, not duplicated");

    let rows: Vec<(String, Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT pattern, category_id, for_user FROM category_rules WHERE household_id = $1",
    )
    .bind(hid)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, vec![("SPOTIFY".to_string(), b, None)]);
}

// ── savings goals ────────────────────────────────────────────────────────────

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn goal_progress_counts_linked_category_subcategories_and_project(pool: PgPool) {
    let hid = create_household(&pool).await;
    let savings = insert_category(&pool, hid, "Savings", "#111111").await;
    let buffer = insert_subcategory(&pool, hid, savings, "Buffer", "#222222").await;
    let food = insert_category(&pool, hid, "Food", "#333333").await;
    let trip: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, description, household_id) VALUES ('Italy', '', $1) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let classify = |tx: Uuid, cat: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
                .bind(cat)
                .bind(tx)
                .execute(&pool)
                .await
                .unwrap();
        }
    };

    // Before the start date: not counted.
    let old = insert_tx(
        &pool,
        hid,
        date(2026, 1, 10),
        "Transfer",
        dec("-5000"),
        "g0",
    )
    .await;
    classify(old, savings).await;
    // Put aside into the category and its subcategory, then take some back.
    let a = insert_tx(&pool, hid, date(2026, 3, 1), "Transfer", dec("-2000"), "g1").await;
    classify(a, savings).await;
    let b = insert_tx(&pool, hid, date(2026, 4, 1), "Transfer", dec("-1500"), "g2").await;
    classify(b, buffer).await;
    let back = insert_tx(
        &pool,
        hid,
        date(2026, 5, 1),
        "Transfer back",
        dec("500"),
        "g3",
    )
    .await;
    classify(back, buffer).await;
    // Unrelated category: not counted.
    let groceries = insert_tx(&pool, hid, date(2026, 4, 2), "ICA", dec("-300"), "g4").await;
    classify(groceries, food).await;
    // Tagged with the project.
    let hotel = insert_tx(
        &pool,
        hid,
        date(2026, 6, 1),
        "Hotel deposit",
        dec("-800"),
        "g5",
    )
    .await;
    sqlx::query("INSERT INTO transaction_groups (transaction_id, group_id) VALUES ($1, $2)")
        .bind(hotel)
        .bind(trip)
        .execute(&pool)
        .await
        .unwrap();

    for (name, cat, grp) in [
        ("Buffer", Some(savings), None),
        ("Italy", None, Some(trip)),
        ("Unlinked", None, None),
    ] {
        sqlx::query(
            "INSERT INTO savings_goals \
             (household_id, name, target_amount, category_id, group_id, start_date) \
             VALUES ($1, $2, 10000, $3, $4, '2026-02-01')",
        )
        .bind(hid)
        .bind(name)
        .bind(cat)
        .bind(grp)
        .execute(&pool)
        .await
        .unwrap();
    }

    // Another household's goal must not show up.
    let other = create_household(&pool).await;
    sqlx::query(
        "INSERT INTO savings_goals (household_id, name, target_amount) VALUES ($1, 'x', 1)",
    )
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();

    let rows = sqlx::query(api::goals::LIST_GOALS_SQL)
        .bind(hid)
        .fetch_all(&pool)
        .await
        .unwrap();
    use sqlx::Row;
    let saved: std::collections::HashMap<String, Decimal> = rows
        .iter()
        .map(|r| (r.get::<String, _>("name"), r.get::<Decimal, _>("saved")))
        .collect();
    assert_eq!(saved.len(), 3);
    assert_eq!(saved["Buffer"], dec("3000.00"), "2000 + 1500 − 500");
    assert_eq!(saved["Italy"], dec("800.00"));
    assert_eq!(saved["Unlinked"], dec("0"));
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn goal_cannot_link_both_category_and_project(pool: PgPool) {
    let hid = create_household(&pool).await;
    let cat = insert_category(&pool, hid, "Savings", "#111111").await;
    let grp: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, description, household_id) VALUES ('Trip', '', $1) RETURNING id",
    )
    .bind(hid)
    .fetch_one(&pool)
    .await
    .unwrap();
    let result = sqlx::query(
        "INSERT INTO savings_goals (household_id, name, target_amount, category_id, group_id) \
         VALUES ($1, 'Both', 100, $2, $3)",
    )
    .bind(hid)
    .bind(cat)
    .bind(grp)
    .execute(&pool)
    .await;
    assert!(result.is_err());
}

#[cfg(all(feature = "integration-tests", feature = "server"))]
#[sqlx::test]
async fn matches_partial_repayments_and_internal_transfers(pool: PgPool) {
    use api::{server_fns::links::save_transaction_link, TransactionLink};

    let household = create_household(&pool).await;
    let other = create_household(&pool).await;
    let day = date(2026, 12, 19);
    let outlay_category = insert_category(&pool, household, "Outlays", "#123456").await;
    let savings = insert_category(&pool, household, "Savings", "#123456").await;
    let outlay = insert_tx(&pool, household, day, "Dinner", dec("-600"), "outlay").await;
    let first = insert_tx(&pool, household, day, "Swish A", dec("200"), "first").await;
    let second = insert_tx(&pool, household, day, "Swish B", dec("200"), "second").await;
    let excess = insert_tx(&pool, household, day, "Swish C", dec("201"), "excess").await;
    let debit = insert_tx(&pool, household, day, "Savings out", dec("-500"), "debit").await;
    let credit = insert_tx(&pool, household, day, "Savings in", dec("500"), "credit").await;
    let foreign = insert_tx(&pool, other, day, "Foreign", dec("200"), "foreign").await;

    sqlx::query("UPDATE categories SET budget_kind = 'outlay', ignored = true WHERE id = $1")
        .bind(outlay_category)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE categories SET budget_kind = 'savings' WHERE id = $1")
        .bind(savings)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(outlay_category)
        .bind(outlay)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id IN ($2, $3)")
        .bind(savings)
        .bind(debit)
        .bind(credit)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO savings_goals (household_id, name, target_amount, category_id, start_date)
         VALUES ($1, 'Buffer', 1000, $2, $3)",
    )
    .bind(household)
    .bind(savings)
    .bind(day)
    .execute(&pool)
    .await
    .unwrap();

    let repayment = |incoming_id| TransactionLink {
        incoming_id,
        outgoing_id: outlay,
        is_transfer: false,
    };
    for payment in [first, second] {
        save_transaction_link(&pool, household, repayment(payment))
            .await
            .unwrap();
    }
    for payment in [first, excess, foreign] {
        assert!(save_transaction_link(&pool, household, repayment(payment))
            .await
            .is_err());
    }
    // A matched payment that was already categorized as Outlays counts once.
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2")
        .bind(outlay_category)
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    let balance: Decimal =
        sqlx::query_scalar("SELECT SUM(amount) FROM outlay_transactions WHERE household_id = $1")
            .bind(household)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(balance, dec("-200"));

    let transfer = |incoming_id| TransactionLink {
        incoming_id,
        outgoing_id: debit,
        is_transfer: true,
    };
    assert!(save_transaction_link(&pool, household, transfer(excess))
        .await
        .is_err());
    save_transaction_link(&pool, household, transfer(credit))
        .await
        .unwrap();
    let report_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM report_transactions WHERE household_id = $1")
            .bind(household)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(report_ids, vec![excess]);

    use sqlx::Row;
    let saved: Decimal = sqlx::query(api::goals::LIST_GOALS_SQL)
        .bind(household)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("saved");
    assert_eq!(saved, dec("500"));

    assert!(
        sqlx::query("UPDATE transactions SET amount = 450 WHERE id = $1")
            .bind(credit)
            .execute(&pool)
            .await
            .is_err()
    );
    sqlx::query("DELETE FROM transactions WHERE id = $1")
        .bind(debit)
        .execute(&pool)
        .await
        .unwrap();
    let restored: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM report_transactions WHERE id = $1)")
            .bind(credit)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(restored);
}

#[cfg(feature = "integration-tests")]
#[sqlx::test]
async fn bank_confirmation_respects_the_selected_account_owner(pool: PgPool) {
    use api::wallet::{BANK_CONFIRMATION_CANDIDATE_SQL, MATCH_DAYS_AFTER, MATCH_DAYS_BEFORE};

    let household = create_household(&pool).await;
    let day = date(2026, 12, 19);
    let insert_owner = |name| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO users (provider, provider_id, name, household_id)
                 VALUES ('test', $1, $1, $2) RETURNING id",
            )
            .bind(name)
            .bind(household)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let first = insert_owner("First").await;
    let second = insert_owner("Second").await;
    let first_purchase = insert_tx(&pool, household, day, "Coffee", dec("-80"), "first").await;
    let second_purchase = insert_tx(&pool, household, day, "Lunch", dec("-80"), "second").await;
    for (purchase, owner) in [(first_purchase, first), (second_purchase, second)] {
        sqlx::query("UPDATE transactions SET source = 'wallet', paid_by = $1 WHERE id = $2")
            .bind(owner)
            .bind(purchase)
            .execute(&pool)
            .await
            .unwrap();
    }
    let candidate = sqlx::query_scalar::<_, Uuid>(BANK_CONFIRMATION_CANDIDATE_SQL)
        .bind(household)
        .bind("wallet")
        .bind(dec("-80"))
        .bind(day)
        .bind(MATCH_DAYS_AFTER as i32)
        .bind(MATCH_DAYS_BEFORE as i32)
        .bind("SEK")
        .bind(second)
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert_eq!(candidate, Some(second_purchase));
}
