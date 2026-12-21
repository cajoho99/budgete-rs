//! Guided weekly checkup: the last seven days, unsorted purchases, upcoming
//! payments, goals and streaks in one place.

use crate::models::WeeklyCheckup;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::insights::UNSORTED_COLOR,
    crate::models::{
        CheckupCategory, CheckupPayer, CheckupTransaction, CheckupUpcoming, RecurringCharge,
    },
    crate::server_fns::{goals, planned, recurring, streaks},
    chrono::{DateTime, Duration, NaiveDate, Utc},
    rust_decimal::Decimal,
    uuid::Uuid,
};

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct TotalsRow {
    spent: Decimal,
    income: Decimal,
    purchases: i64,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct CategoryRow {
    category_id: Option<Uuid>,
    name: Option<String>,
    color: Option<String>,
    spent: Decimal,
    purchases: i64,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct PayerRow {
    name: Option<String>,
    spent: Decimal,
    purchases: i64,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct UnsortedRow {
    id: Uuid,
    date: Option<NaiveDate>,
    description: String,
    amount: Decimal,
    paid_by_name: Option<String>,
}

#[cfg(feature = "server")]
async fn week_totals(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<TotalsRow, ServerFnError> {
    sqlx::query_as(
        r#"
        SELECT
            COALESCE(SUM(CASE WHEN t.amount < 0 THEN -t.amount ELSE 0 END), 0) AS spent,
            COALESCE(SUM(CASE WHEN t.amount > 0 THEN t.amount ELSE 0 END), 0) AS income,
            COUNT(*) FILTER (WHERE t.amount < 0) AS purchases
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false
          AND COALESCE(p.ignored, false) = false
        "#,
    )
    .bind(household_id)
    .bind(start)
    .bind(end)
    .fetch_one(pool())
    .await
    .map_err(db_err)
}

#[cfg(feature = "server")]
async fn top_categories(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Vec<CheckupCategory>, ServerFnError> {
    let rows: Vec<CategoryRow> = sqlx::query_as(
        r#"
        SELECT COALESCE(p.id, c.id) AS category_id,
               COALESCE(p.name, c.name) AS name,
               COALESCE(p.color, c.color) AS color,
               SUM(-t.amount) AS spent,
               COUNT(*) AS purchases
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.amount < 0
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false
          AND COALESCE(p.ignored, false) = false
        GROUP BY 1, 2, 3
        ORDER BY spent DESC, name
        LIMIT 5
        "#,
    )
    .bind(household_id)
    .bind(start)
    .bind(end)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows
        .into_iter()
        .map(|r| CheckupCategory {
            category_id: r.category_id,
            name: r.name.unwrap_or_default(),
            color: r.color.unwrap_or_else(|| UNSORTED_COLOR.to_string()),
            spent: r.spent,
            purchases: r.purchases,
        })
        .collect())
}

#[cfg(feature = "server")]
async fn payers(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Vec<CheckupPayer>, ServerFnError> {
    let rows: Vec<PayerRow> = sqlx::query_as(
        r#"
        SELECT COALESCE(NULLIF(trim(u.name), ''), u.email) AS name,
               SUM(-t.amount) AS spent,
               COUNT(*) AS purchases
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        LEFT JOIN users u ON u.id = t.paid_by
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.amount < 0
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false
          AND COALESCE(p.ignored, false) = false
        GROUP BY 1
        ORDER BY spent DESC
        "#,
    )
    .bind(household_id)
    .bind(start)
    .bind(end)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows
        .into_iter()
        .map(|r| CheckupPayer {
            name: r.name,
            spent: r.spent,
            purchases: r.purchases,
        })
        .collect())
}

#[cfg(feature = "server")]
async fn recent_unsorted(
    household_id: Uuid,
) -> Result<(i64, Decimal, Vec<CheckupTransaction>), ServerFnError> {
    let (count, spent): (i64, Decimal) = sqlx::query_as(
        r#"
        SELECT COUNT(*), COALESCE(-SUM(amount) FILTER (WHERE amount < 0), 0)
        FROM report_transactions
        WHERE household_id = $1
          AND category_id IS NULL
          AND is_pending = false
          AND (split_total IS NULL OR amount <> 0)
        "#,
    )
    .bind(household_id)
    .fetch_one(pool())
    .await
    .map_err(db_err)?;

    let rows: Vec<UnsortedRow> = sqlx::query_as(
        r#"
        SELECT t.id, t.date, t.description, t.amount, u.name AS paid_by_name
        FROM report_transactions t
        LEFT JOIN users u ON u.id = t.paid_by
        WHERE t.household_id = $1
          AND t.category_id IS NULL
          AND t.is_pending = false
          AND (t.split_total IS NULL OR t.amount <> 0)
        ORDER BY t.date DESC NULLS LAST, t.created_at DESC
        LIMIT 5
        "#,
    )
    .bind(household_id)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;

    let recent = rows
        .into_iter()
        .map(|r| CheckupTransaction {
            id: r.id,
            date: r.date,
            description: r.description,
            amount: r.amount,
            paid_by_name: r.paid_by_name,
        })
        .collect();
    Ok((count, spent, recent))
}

#[cfg(feature = "server")]
fn upcoming_items(
    planned: &[crate::models::PlannedPayment],
    recurring: &[RecurringCharge],
    today: NaiveDate,
) -> Vec<CheckupUpcoming> {
    let horizon = today + Duration::days(14);
    let mut items: Vec<CheckupUpcoming> = Vec::new();
    for p in planned.iter().filter(|p| p.due_date <= horizon) {
        items.push(CheckupUpcoming {
            name: p.description.clone(),
            amount: p.amount,
            date: p.due_date,
            from_history: false,
            cadence: None,
            category_name: p.category.as_ref().map(|c| c.name.clone()),
            category_color: p.category.as_ref().map(|c| c.color.clone()),
        });
    }
    for c in recurring
        .iter()
        .filter(|c| c.active && c.next_expected <= horizon)
    {
        items.push(CheckupUpcoming {
            name: c.name.clone(),
            amount: c.last_amount,
            date: c.next_expected,
            from_history: true,
            cadence: Some(c.cadence),
            category_name: c.category.as_ref().map(|c| c.name.clone()),
            category_color: c.category.as_ref().map(|c| c.color.clone()),
        });
    }
    items.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.name.cmp(&b.name)));
    items.truncate(6);
    items
}

/// Everything needed for the guided weekly checkup.
#[server]
pub async fn get_weekly_checkup() -> Result<WeeklyCheckup, ServerFnError> {
    let household_id = current_household_id().await?;
    let today = chrono::Local::now().date_naive();
    let week_end = today;
    let week_start = today - Duration::days(6);
    let prev_end = week_start - Duration::days(1);
    let prev_start = prev_end - Duration::days(6);

    let now = week_totals(household_id, week_start, week_end).await?;
    let prev = week_totals(household_id, prev_start, prev_end).await?;
    let top_categories = top_categories(household_id, week_start, week_end).await?;
    let by_payer = payers(household_id, week_start, week_end).await?;
    let (unsorted_count, unsorted_spent, recent_unsorted) = recent_unsorted(household_id).await?;
    let planned = planned::list_planned_payments().await?;
    let recurring = recurring::get_recurring_charges().await?;
    let upcoming = upcoming_items(&planned, &recurring, today);
    let goals = goals::list_goals().await?;
    let streaks = streaks::list_spending_streaks().await?;
    let last_completed: Option<(DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT completed_at, note FROM weekly_checkups \
         WHERE household_id = $1 ORDER BY completed_at DESC LIMIT 1",
    )
    .bind(household_id)
    .fetch_optional(pool())
    .await
    .map_err(db_err)?;
    let last_completed_at = last_completed.as_ref().map(|(at, _)| *at);
    let last_note = last_completed.and_then(|(_, note)| note);
    let completed_this_week = last_completed_at
        .map(|at| at.with_timezone(&chrono::Local).date_naive() >= week_start)
        .unwrap_or(false);

    Ok(WeeklyCheckup {
        week_start,
        week_end,
        spent: now.spent,
        previous_spent: prev.spent,
        income: now.income,
        previous_income: prev.income,
        purchases: now.purchases,
        previous_purchases: prev.purchases,
        top_categories,
        by_payer,
        unsorted_count,
        unsorted_spent,
        recent_unsorted,
        upcoming,
        goals,
        streaks,
        last_completed_at,
        last_note,
        completed_this_week,
    })
}

/// Mark the weekly checkup as done for the current household, optionally
/// saving a short shared note for next week.
#[server]
pub async fn complete_weekly_checkup(note: Option<String>) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    sqlx::query("INSERT INTO weekly_checkups (household_id, note) VALUES ($1, $2)")
        .bind(household_id)
        .bind(note)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(())
}
