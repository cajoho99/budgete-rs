//! Recurring charges (subscriptions), detected on the fly from the last
//! ~13 months of purchases. The detection itself lives in [`crate::recurring`].

use crate::models::RecurringCharge;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::models::Category,
    crate::recurring::{detect_recurring, Charge},
    rust_decimal::Decimal,
    uuid::Uuid,
};

/// How far back to look: a bit over a year, so yearly charges show up twice.
#[cfg(feature = "server")]
const LOOKBACK_DAYS: i64 = 400;

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct ChargeRow {
    date: chrono::NaiveDate,
    description: String,
    amount: Decimal,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    category_color: Option<String>,
    category_parent_id: Option<Uuid>,
}

/// Charges that come back at a steady pace for about the same amount, most
/// expensive per month first.
#[server]
pub async fn get_recurring_charges() -> Result<Vec<RecurringCharge>, ServerFnError> {
    let household_id = current_household_id().await?;
    let today = chrono::Local::now().date_naive();
    let since = today - chrono::Duration::days(LOOKBACK_DAYS);

    // Booked expenses only; split-off parts and ignored categories (e.g.
    // transfers, outlays) would only add noise.
    let rows: Vec<ChargeRow> = sqlx::query_as(
        r#"
        SELECT t.date, t.description, -t.amount AS amount,
               c.id AS category_id, c.name AS category_name, c.color AS category_color,
               c.parent_id AS category_parent_id
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.amount < 0
          AND t.is_pending = false
          AND t.split_of IS NULL
          AND COALESCE(c.ignored, false) = false
          AND COALESCE(p.ignored, false) = false
        "#,
    )
    .bind(household_id)
    .bind(since)
    .fetch_all(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let charges = rows
        .into_iter()
        .map(|r| Charge {
            date: r.date,
            description: r.description,
            amount: r.amount,
            category: r.category_id.map(|id| Category {
                id,
                name: r.category_name.unwrap_or_default(),
                color: r.category_color.unwrap_or_default(),
                parent_id: r.category_parent_id,
                ignored: false,
            }),
        })
        .collect();

    Ok(detect_recurring(charges, today))
}
