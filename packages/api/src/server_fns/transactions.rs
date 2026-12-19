use crate::models::{ImportResult, ImportSource, QueueState, Transaction, TransactionFilter};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::csv,
    crate::db::pool,
    crate::db_rows::{CategoryRow, TransactionRow},
    base64::Engine as _,
    sha2::{Digest, Sha256},
    std::fmt::Write as _,
};

/// Compute the dedup hash for raw transaction fields.
/// This is the single source of truth used by CSV imports and manual entry.
#[cfg(feature = "server")]
fn compute_dedup_hash(
    source_str: &str,
    date: Option<chrono::NaiveDate>,
    description: &str,
    amount: rust_decimal::Decimal,
) -> String {
    let date_str = date
        .map(|d| d.to_string())
        .unwrap_or_else(|| "pending".to_string());
    let hash_input = format!("{}|{}|{}|{}", source_str, date_str, description, amount);
    let mut hasher = Sha256::new();
    hasher.update(hash_input.as_bytes());
    let hash_bytes = hasher.finalize();
    let mut dedup_hash = String::with_capacity(64);
    for b in hash_bytes {
        write!(dedup_hash, "{b:02x}").unwrap();
    }
    dedup_hash
}

/// Compute the dedup hash for a parsed CSV row.
#[cfg(feature = "server")]
fn compute_dedup_hash_for_row(source_str: &str, row: &crate::csv::ParsedRow) -> String {
    compute_dedup_hash(source_str, row.date, &row.description, row.amount)
}

/// Make sure `user` belongs to `household_id` before recording them as payer.
#[cfg(feature = "server")]
pub(super) async fn ensure_member(
    household_id: uuid::Uuid,
    user: uuid::Uuid,
) -> Result<(), ServerFnError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND household_id = $2)",
    )
    .bind(user)
    .bind(household_id)
    .fetch_one(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    if ok {
        Ok(())
    } else {
        Err(ServerFnError::new("That person is not in this household"))
    }
}

/// The signed-in user as payer for things they enter themselves, if they
/// are a member of the household (always true outside odd edge cases).
#[cfg(feature = "server")]
async fn me_as_payer(household_id: uuid::Uuid) -> Option<uuid::Uuid> {
    let me = crate::auth::session::current_user_id().await.ok()?;
    ensure_member(household_id, me).await.ok().map(|_| me)
}

/// Dedup hashes for all rows of one file. Rows that are identical within the
/// same file (two friends swishing the same amount on the same day, two
/// identical coffees) get an occurrence suffix (`#2`, `#3`, …) so none is
/// mistaken for a duplicate. The first occurrence keeps the plain hash, so
/// files imported before this rule still dedupe, and re-importing the same
/// file yields the same suffixes.
#[cfg(feature = "server")]
fn dedup_hashes_for_file(source_str: &str, rows: &[crate::csv::ParsedRow]) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    rows.iter()
        .map(|row| {
            let base = compute_dedup_hash_for_row(source_str, row);
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n == 1 {
                base
            } else {
                format!("{base}#{n}")
            }
        })
        .collect()
}

/// Parse the import content for any supported source into [`ParsedRow`]s.
#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::csv::ParsedRow;
    use chrono::NaiveDate;

    fn dated_row(date: NaiveDate, description: &str, amount: &str) -> ParsedRow {
        ParsedRow {
            date: Some(date),
            description: description.to_string(),
            amount: amount.parse().unwrap(),
            currency: "SEK".to_string(),
            is_pending: false,
        }
    }

    #[test]
    fn identical_rows_in_one_file_get_distinct_hashes() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let rows = vec![
            dated_row(day, "Swish inbetalning", "1917.00"),
            dated_row(day, "Swish inbetalning", "1917.00"),
            dated_row(day, "Kortköp", "-250.00"),
            dated_row(day, "Swish inbetalning", "1917.00"),
        ];
        let hashes = dedup_hashes_for_file("nordea", &rows);
        // First occurrence keeps the plain hash (compatible with old imports).
        assert_eq!(hashes[0], compute_dedup_hash_for_row("nordea", &rows[0]));
        assert_eq!(hashes[1], format!("{}#2", hashes[0]));
        assert_eq!(hashes[3], format!("{}#3", hashes[0]));
        assert_eq!(hashes[2], compute_dedup_hash_for_row("nordea", &rows[2]));
        // Same file again → same hashes, so a re-import still skips everything.
        assert_eq!(hashes, dedup_hashes_for_file("nordea", &rows));
    }

    #[test]
    fn hash_is_deterministic() {
        let row = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-100.50",
        );
        assert_eq!(
            compute_dedup_hash_for_row("amex", &row),
            compute_dedup_hash_for_row("amex", &row)
        );
    }

    #[test]
    fn hash_is_64_hex_chars() {
        let row = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-100.00",
        );
        let hash = compute_dedup_hash_for_row("amex", &row);
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn hash_differs_for_different_sources() {
        let row = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-100.00",
        );
        assert_ne!(
            compute_dedup_hash_for_row("amex", &row),
            compute_dedup_hash_for_row("nordea", &row)
        );
    }

    #[test]
    fn hash_differs_for_different_amounts() {
        let r1 = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-100.00",
        );
        let r2 = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-200.00",
        );
        assert_ne!(
            compute_dedup_hash_for_row("amex", &r1),
            compute_dedup_hash_for_row("amex", &r2)
        );
    }

    #[test]
    fn hash_differs_for_different_descriptions() {
        let r1 = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ICA FOCUS",
            "-100.00",
        );
        let r2 = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "COOP",
            "-100.00",
        );
        assert_ne!(
            compute_dedup_hash_for_row("amex", &r1),
            compute_dedup_hash_for_row("amex", &r2)
        );
    }

    #[test]
    fn pending_row_differs_from_dated_row() {
        let dated = dated_row(
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "ONLINE",
            "-50.00",
        );
        let pending = ParsedRow {
            date: None,
            description: "ONLINE".to_string(),
            amount: "-50.00".parse().unwrap(),
            currency: "SEK".to_string(),
            is_pending: true,
        };
        // "pending" is used as the date string for rows with no date.
        assert_ne!(
            compute_dedup_hash_for_row("nordea", &dated),
            compute_dedup_hash_for_row("nordea", &pending)
        );
    }
}

/// - CSV sources: `content` is raw UTF-8 text.
/// - Swedbank: `content` is the file bytes encoded as standard base64.
#[cfg(feature = "server")]
fn parse_content(
    source: &ImportSource,
    content: &str,
) -> Result<Vec<crate::csv::ParsedRow>, String> {
    match source {
        ImportSource::Amex => csv::amex::parse(content),
        ImportSource::Nordea => csv::nordea::parse(content),
        ImportSource::Ica => csv::ica::parse(content),
        ImportSource::Swedbank => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(content)
                .map_err(|e| format!("Invalid base64 for Swedbank CSV: {e}"))?;
            csv::swedbank::parse(&bytes)
        }
    }
}

/// Preview what would be imported without modifying the database.
/// Returns counts of new / duplicate / pending rows.
///
/// For CSV sources (`Amex`, `Nordea`, `Ica`) `content` is the raw UTF-8 file text.
/// For `Swedbank` `content` is the file bytes encoded as standard base64.
#[server]
pub async fn preview_csv(
    source: ImportSource,
    content: String,
) -> Result<ImportResult, ServerFnError> {
    let household_id = current_household_id().await?;

    let rows = parse_content(&source, &content).map_err(ServerFnError::new)?;

    let db = pool();
    let source_str = source.to_string();

    let hashes = dedup_hashes_for_file(&source_str, &rows);

    let existing: std::collections::HashSet<String> = sqlx::query_scalar(
        "SELECT dedup_hash FROM transactions WHERE household_id = $1 AND dedup_hash = ANY($2)",
    )
    .bind(household_id)
    .bind(&hashes[..])
    .fetch_all(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?
    .into_iter()
    .collect();

    let mut imported: u32 = 0;
    let mut skipped: u32 = 0;
    let mut pending: u32 = 0;

    for (row, hash) in rows.iter().zip(hashes.iter()) {
        if existing.contains(hash) {
            skipped += 1;
        } else if row.is_pending {
            pending += 1;
        } else {
            imported += 1;
        }
    }

    Ok(ImportResult {
        imported,
        skipped,
        pending,
        confirmed: 0,
        unconfirmed: 0,
        auto_categorized: 0,
    })
}

/// Import a file for the current household. Returns counts of imported / skipped / pending rows.
///
/// For CSV sources (`Amex`, `Nordea`, `Ica`) `content` is the raw UTF-8 file text.
/// For `Swedbank` `content` is the file bytes encoded as standard base64.
#[server]
pub async fn import_csv(
    source: ImportSource,
    content: String,
    paid_by: Option<uuid::Uuid>,
) -> Result<ImportResult, ServerFnError> {
    let household_id = current_household_id().await?;
    if let Some(user) = paid_by {
        ensure_member(household_id, user).await?;
    }

    let rows = parse_content(&source, &content).map_err(ServerFnError::new)?;

    let db = pool();
    let source_str = source.to_string();
    let mut imported: u32 = 0;
    let mut skipped: u32 = 0;
    let mut pending: u32 = 0;
    let mut confirmed: u32 = 0;
    let mut auto_categorized: u32 = 0;

    let rules = crate::server_fns::rules::load_rules(household_id).await?;
    let hashes = dedup_hashes_for_file(&source_str, &rows);
    for (row, dedup_hash) in rows.into_iter().zip(hashes) {
        // A row already imported before is skipped as usual.
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM transactions WHERE household_id = $1 AND dedup_hash = $2)",
        )
        .bind(household_id)
        .bind(&dedup_hash)
        .fetch_one(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        if exists {
            skipped += 1;
            continue;
        }

        // A booked row may confirm a live Apple Pay purchase instead of
        // being inserted a second time.
        if let (Some(date), false) = (row.date, row.is_pending) {
            let matched = crate::wallet::confirm_with_bank_row(
                household_id,
                date,
                row.amount,
                &source_str,
                &row.currency,
                &dedup_hash,
                paid_by,
            )
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
            if matched {
                confirmed += 1;
                continue;
            }
        }

        // Booked rows a rule matches are sorted straight away.
        let assignment = if row.is_pending {
            None
        } else {
            crate::rules::match_rule(&rules, &row.description)
        };

        let result = sqlx::query(
            r#"
            INSERT INTO transactions (date, description, amount, source, currency, dedup_hash, is_pending, household_id, paid_by, category_id, for_user)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ON CONFLICT (household_id, dedup_hash) DO NOTHING
            "#,
        )
        .bind(row.date)
        .bind(&row.description)
        .bind(row.amount)
        .bind(&source_str)
        .bind(&row.currency)
        .bind(&dedup_hash)
        .bind(row.is_pending)
        .bind(household_id)
        .bind(paid_by)
        .bind(assignment.map(|rule| rule.category_id))
        .bind(assignment.and_then(|rule| rule.for_user))
        .execute(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

        if result.rows_affected() == 0 {
            skipped += 1;
        } else if row.is_pending {
            pending += 1;
        } else {
            imported += 1;
            if assignment.is_some() {
                auto_categorized += 1;
            }
        }
    }

    let unconfirmed = crate::wallet::count_unconfirmed(household_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(ImportResult {
        imported,
        skipped,
        pending,
        confirmed,
        unconfirmed: unconfirmed.max(0) as u32,
        auto_categorized,
    })
}

/// Validate and normalize a manual transaction request.
#[cfg(feature = "server")]
fn normalize_create_request(
    mut req: crate::models::CreateTransactionRequest,
) -> crate::models::CreateTransactionRequest {
    req.description = req.description.trim().to_string();
    req.source = req.source.trim().to_string();
    req.currency = req.currency.trim().to_ascii_uppercase().to_string();
    req
}

/// Validate a manual transaction request, returning a human-friendly error
/// message when it is invalid.
#[cfg(feature = "server")]
fn validate_create_request(req: &crate::models::CreateTransactionRequest) -> Result<(), String> {
    if req.description.is_empty() {
        return Err("Description cannot be empty".to_string());
    }
    if req.source.is_empty() {
        return Err("Source cannot be empty".to_string());
    }
    if req.currency.is_empty() {
        return Err("Currency cannot be empty".to_string());
    }
    if req.amount.is_zero() {
        return Err("Amount cannot be zero".to_string());
    }
    Ok(())
}

/// Insert a single manually-created transaction into the current household.
#[server]
pub async fn create_transaction(
    req: crate::models::CreateTransactionRequest,
) -> Result<crate::models::Transaction, ServerFnError> {
    let household_id = current_household_id().await?;
    let req = normalize_create_request(req);
    validate_create_request(&req).map_err(ServerFnError::new)?;
    // Who paid: as chosen in the form, else whoever enters it.
    let payer = match req.paid_by {
        Some(user) => {
            ensure_member(household_id, user).await?;
            Some(user)
        }
        None => me_as_payer(household_id).await,
    };

    let db = pool();
    let is_pending = req.date.is_none();
    let dedup_hash = compute_dedup_hash(&req.source, req.date, &req.description, req.amount);

    let row: TransactionRow = sqlx::query_as(
        r#"
        INSERT INTO transactions (date, description, amount, source, currency, dedup_hash, is_pending, household_id, paid_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        ON CONFLICT (household_id, dedup_hash) DO NOTHING
        RETURNING
            id,
            date,
            description,
            amount,
            source,
            currency,
            is_pending,
            split_of,
            paid_by,
            NULL::text AS paid_by_name,
            for_user,
            NULL::text AS for_user_name,
            category_id,
            NULL::text AS category_name,
            NULL::text AS category_color,
            NULL::uuid AS category_parent_id,
            NULL::bool AS category_ignored
        "#,
    )
    .bind(req.date)
    .bind(&req.description)
    .bind(req.amount)
    .bind(&req.source)
    .bind(&req.currency)
    .bind(&dedup_hash)
    .bind(is_pending)
    .bind(household_id)
    .bind(payer)
    .fetch_one(db)
    .await
    .map_err(|e| {
        if e.to_string().contains("duplicate") {
            ServerFnError::new("This transaction already exists")
        } else {
            ServerFnError::new(e.to_string())
        }
    })?;

    Ok(row.into())
}

/// Insert many manually-created transactions for the current household.
/// Returns counts of imported / skipped / pending rows. Duplicates are
/// silently skipped exactly like CSV imports.
#[server]
pub async fn create_transactions_bulk(
    reqs: Vec<crate::models::CreateTransactionRequest>,
) -> Result<ImportResult, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    let owners: std::collections::HashSet<_> = reqs.iter().filter_map(|req| req.paid_by).collect();
    for owner in owners {
        ensure_member(household_id, owner).await?;
    }

    let mut imported: u32 = 0;
    let mut skipped: u32 = 0;
    let mut pending: u32 = 0;
    let me = me_as_payer(household_id).await;
    let mut auto_categorized: u32 = 0;

    let rules = crate::server_fns::rules::load_rules(household_id).await?;
    for mut req in reqs {
        req = normalize_create_request(req);
        if validate_create_request(&req).is_err() {
            skipped += 1;
            continue;
        }
        let payer = req.paid_by.or(me);

        let is_pending = req.date.is_none();
        let dedup_hash = compute_dedup_hash(&req.source, req.date, &req.description, req.amount);
        let assignment = if is_pending {
            None
        } else {
            crate::rules::match_rule(&rules, &req.description)
        };

        let result = sqlx::query(
            r#"
            INSERT INTO transactions (date, description, amount, source, currency, dedup_hash, is_pending, household_id, paid_by, category_id, for_user)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ON CONFLICT (household_id, dedup_hash) DO NOTHING
            "#,
        )
        .bind(req.date)
        .bind(&req.description)
        .bind(req.amount)
        .bind(&req.source)
        .bind(&req.currency)
        .bind(&dedup_hash)
        .bind(is_pending)
        .bind(household_id)
        .bind(payer)
        .bind(assignment.map(|rule| rule.category_id))
        .bind(assignment.and_then(|rule| rule.for_user))
        .execute(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

        if result.rows_affected() == 0 {
            skipped += 1;
        } else if is_pending {
            pending += 1;
        } else {
            imported += 1;
            if assignment.is_some() {
                auto_categorized += 1;
            }
        }
    }

    Ok(ImportResult {
        imported,
        skipped,
        pending,
        confirmed: 0,
        unconfirmed: 0,
        auto_categorized,
    })
}

/// Fetch transactions for the current household with optional filtering.
#[server]
pub async fn get_transactions(
    filter: TransactionFilter,
) -> Result<Vec<Transaction>, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();

    let rows: Vec<TransactionRow> = sqlx::query_as(
        r#"
        SELECT
            t.id,
            t.date,
            t.description,
            t.amount,
            t.source,
            t.currency,
            t.is_pending,
            t.split_of,
            t.paid_by,
            pu.name AS paid_by_name,
            t.for_user,
            fu.name AS for_user_name,
            t.category_id,
            c.name     AS category_name,
            c.color    AS category_color,
            c.parent_id AS category_parent_id,
            c.ignored  AS category_ignored,
            EXISTS (SELECT 1 FROM transaction_links l
                    WHERE l.incoming_id = t.id OR l.outgoing_id = t.id) AS is_linked
        FROM transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN users pu ON pu.id = t.paid_by
        LEFT JOIN users fu ON fu.id = t.for_user
        WHERE t.household_id = $1
            AND ($2::boolean = false OR (t.category_id IS NULL AND (t.split_total IS NULL OR t.amount <> 0)))
            AND ($3::uuid IS NULL OR t.category_id = $3)
            AND ($4::uuid IS NULL OR EXISTS (
                SELECT 1 FROM transaction_groups tg
                WHERE tg.transaction_id = t.id AND tg.group_id = $4
            ))
            AND ($5::date IS NULL OR t.date >= $5)
            AND ($6::date IS NULL OR t.date <= $6)
            AND (NOT ($2::boolean OR $7::boolean)
                 OR EXISTS (SELECT 1 FROM report_transactions r WHERE r.id = t.id))
            AND ($7::boolean = false OR COALESCE(c.ignored, false) = false)
        ORDER BY t.date DESC NULLS LAST, t.created_at DESC
        "#,
    )
    .bind(household_id)
    .bind(filter.unprocessed_only)
    .bind(filter.category_id)
    .bind(filter.group_id)
    .bind(filter.date_from)
    .bind(filter.date_to)
    .bind(filter.exclude_ignored)
    .fetch_all(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows.into_iter().map(Into::into).collect())
}

/// Update the mutable fields of a transaction that belongs to the current household.
/// Only the fields provided as `Some` are changed; others are left as-is.
#[server]
pub async fn update_transaction(
    req: crate::models::UpdateTransactionRequest,
) -> Result<crate::models::Transaction, ServerFnError> {
    let household_id = current_household_id().await?;
    let mut db = pool()
        .begin()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Fetch the current row so we can apply partial updates.
    let current: TransactionRow = sqlx::query_as(
        r#"
        SELECT
            t.id,
            t.date,
            t.description,
            t.amount,
            t.source,
            t.currency,
            t.is_pending,
            t.split_of,
            t.paid_by,
            pu.name AS paid_by_name,
            t.for_user,
            fu.name AS for_user_name,
            t.category_id,
            c.name     AS category_name,
            c.color    AS category_color,
            c.parent_id AS category_parent_id,
            c.ignored  AS category_ignored
        FROM transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN users pu ON pu.id = t.paid_by
        LEFT JOIN users fu ON fu.id = t.for_user
        WHERE t.id = $1 AND t.household_id = $2 FOR UPDATE OF t
        "#,
    )
    .bind(req.id)
    .bind(household_id)
    .fetch_one(&mut *db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let new_date = req.date.or(current.date);
    let new_description = req
        .description
        .map(|d| d.trim().to_string())
        .unwrap_or(current.description.clone());
    let new_amount = req.amount.unwrap_or(current.amount);
    let new_currency = req
        .currency
        .map(|c| c.trim().to_ascii_uppercase())
        .unwrap_or(current.currency.clone());
    let new_source = req
        .source
        .map(|s| s.trim().to_string())
        .unwrap_or(current.source.clone());

    if new_description.is_empty() {
        return Err(ServerFnError::new("Description cannot be empty"));
    }

    let new_is_pending = new_date.is_none();
    let new_dedup_hash = compute_dedup_hash(&new_source, new_date, &new_description, new_amount);

    if let Some(payer) = &req.payer {
        for user in [payer.paid_by, payer.for_user].into_iter().flatten() {
            ensure_member(household_id, user).await?;
        }
        sqlx::query(
            "UPDATE transactions SET paid_by = $1, for_user = $2 WHERE id = $3 AND household_id = $4",
        )
        .bind(payer.paid_by)
        .bind(payer.for_user)
        .bind(req.id)
        .bind(household_id)
        .execute(&mut *db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    }

    let updated: TransactionRow = sqlx::query_as(
        r#"
        UPDATE transactions
        SET date        = $1,
            description = $2,
            amount      = $3,
            currency    = $4,
            source      = $5,
            is_pending  = $6,
            dedup_hash  = $7
        WHERE id = $8 AND household_id = $9
        RETURNING
            id,
            date,
            description,
            amount,
            source,
            currency,
            is_pending,
            split_of,
            paid_by,
            NULL::text AS paid_by_name,
            for_user,
            NULL::text AS for_user_name,
            category_id,
            NULL::text AS category_name,
            NULL::text AS category_color,
            NULL::uuid AS category_parent_id,
            NULL::bool AS category_ignored
        "#,
    )
    .bind(new_date)
    .bind(&new_description)
    .bind(new_amount)
    .bind(&new_currency)
    .bind(&new_source)
    .bind(new_is_pending)
    .bind(&new_dedup_hash)
    .bind(req.id)
    .bind(household_id)
    .fetch_one(&mut *db)
    .await
    .map_err(|e| {
        if e.to_string().contains("duplicate") || e.to_string().contains("unique") {
            ServerFnError::new("A transaction with identical fields already exists")
        } else {
            ServerFnError::new(e.to_string())
        }
    })?;

    db.commit()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(updated.into())
}

/// Set who a purchase was for (`None` = shared by the household). Used when
/// sorting, next to choosing the category.
#[server]
pub async fn set_for_user(
    id: uuid::Uuid,
    for_user: Option<uuid::Uuid>,
) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    if let Some(user) = for_user {
        ensure_member(household_id, user).await?;
    }
    sqlx::query("UPDATE transactions SET for_user = $1 WHERE id = $2 AND household_id = $3")
        .bind(for_user)
        .bind(id)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Delete a transaction that belongs to the current household.
#[server]
pub async fn delete_transaction(id: uuid::Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    let mut tx = pool().begin().await.map_err(err)?;

    // Deleting a part of a split purchase gives its amount back to the
    // purchase, so no money silently disappears. Deleting a purchase removes
    // its parts too (ON DELETE CASCADE).
    let part: Option<(uuid::Uuid, rust_decimal::Decimal)> = sqlx::query_as(
        "SELECT split_of, amount FROM transactions \
         WHERE id = $1 AND household_id = $2 AND split_of IS NOT NULL",
    )
    .bind(id)
    .bind(household_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(err)?;

    sqlx::query("DELETE FROM transactions WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(&mut *tx)
        .await
        .map_err(err)?;

    if let Some((parent_id, amount)) = part {
        sqlx::query(
            "UPDATE transactions SET amount = amount + $2, \
                 split_total = CASE WHEN EXISTS (SELECT 1 FROM transactions WHERE split_of = $1) \
                                    THEN split_total END \
             WHERE id = $1",
        )
        .bind(parent_id)
        .bind(amount)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
    }

    tx.commit().await.map_err(err)?;
    Ok(())
}

/// Return the next unclassified (non-pending) transaction for the current household
/// and the total remaining count. The queue is ordered oldest-first, except that
/// `focus` (e.g. a just-made Apple Pay purchase opened from the phone) comes first
/// while it is still unsorted.
#[server]
pub async fn get_queue_state(
    focus: Option<uuid::Uuid>,
    only_mine: bool,
) -> Result<QueueState, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    // "Only my purchases": those paid by the signed-in user.
    let mine: Option<uuid::Uuid> = if only_mine {
        Some(crate::auth::session::current_user_id().await?)
    } else {
        None
    };

    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM report_transactions \
         WHERE household_id = $1 AND category_id IS NULL AND is_pending = false AND (split_total IS NULL OR amount <> 0) \
           AND ($2::uuid IS NULL OR paid_by = $2)",
    )
    .bind(household_id)
    .bind(mine)
    .fetch_one(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let rows: Vec<TransactionRow> = sqlx::query_as(
        r#"
        SELECT
            t.id,
            t.date,
            t.description,
            t.amount,
            t.source,
            t.currency,
            t.is_pending,
            t.split_of,
            t.paid_by,
            pu.name AS paid_by_name,
            t.for_user,
            fu.name AS for_user_name,
            t.category_id,
            c.name     AS category_name,
            c.color    AS category_color,
            c.parent_id AS category_parent_id,
            c.ignored  AS category_ignored
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN users pu ON pu.id = t.paid_by
        LEFT JOIN users fu ON fu.id = t.for_user
        WHERE t.household_id = $1 AND t.category_id IS NULL AND t.is_pending = false AND (t.split_total IS NULL OR t.amount <> 0)
          AND ($3::uuid IS NULL OR t.paid_by = $3)
        ORDER BY (t.id = $2) DESC NULLS LAST, t.date ASC NULLS LAST, t.created_at ASC
        LIMIT 4
        "#,
    )
    .bind(household_id)
    .bind(focus)
    .bind(mine)
    .fetch_all(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut items: Vec<Transaction> = rows.into_iter().map(Into::into).collect();
    let next = if items.is_empty() {
        None
    } else {
        Some(items.remove(0))
    };
    let upcoming = items;

    // A matching rule wins; otherwise suggest the category most often
    // assigned to previously classified transactions with the same
    // description (case-insensitive match).
    let mut suggested_for_user = None;
    let rule_category = if let Some(tx) = &next {
        let rules = crate::server_fns::rules::load_rules(household_id).await?;
        if let Some(rule) = crate::rules::match_rule(&rules, &tx.description) {
            suggested_for_user = rule.for_user;
            sqlx::query_as::<_, CategoryRow>(
                "SELECT id, name, color, parent_id, ignored FROM categories
                 WHERE id = $1 AND household_id = $2",
            )
            .bind(rule.category_id)
            .bind(household_id)
            .fetch_optional(db)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?
        } else {
            None
        }
    } else {
        None
    };
    let suggestion_from_rule = rule_category.is_some();

    let suggested_category = if let Some(row) = rule_category {
        Some(row.into())
    } else if let Some(tx) = &next {
        let row: Option<CategoryRow> = sqlx::query_as(
            r#"
            SELECT
                c.id,
                c.name,
                c.color,
                c.parent_id,
                c.ignored
            FROM transactions t
            JOIN categories c ON c.id = t.category_id
            WHERE t.household_id = $1
                AND LOWER(t.description) = LOWER($2)
                AND t.category_id IS NOT NULL
                AND t.is_pending = false
            GROUP BY c.id, c.name, c.color, c.parent_id, c.ignored
            ORDER BY COUNT(*) DESC, c.name
            LIMIT 1
            "#,
        )
        .bind(household_id)
        .bind(&tx.description)
        .fetch_optional(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

        row.map(Into::into)
    } else {
        None
    };

    Ok(QueueState {
        next,
        upcoming,
        remaining,
        suggested_category,
        suggestion_from_rule,
        suggested_for_user,
    })
}
