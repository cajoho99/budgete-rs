//! Purchases in one budget category for the expandable budget sheet.

use crate::models::CategoryPurchaseGroup;
use chrono::NaiveDate;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::insights::{group_purchases, PurchaseItem},
    rust_decimal::Decimal,
};

#[cfg(feature = "server")]
type PurchaseRow = (NaiveDate, String, Decimal, Option<String>, Option<String>);

/// Expenses in `category_id` (including its subcategories) for the period,
/// grouped by repeated description and sorted largest first.
#[server]
pub async fn get_category_purchases(
    category_id: Uuid,
    date_from: NaiveDate,
    date_to: NaiveDate,
) -> Result<Vec<CategoryPurchaseGroup>, ServerFnError> {
    let household_id = current_household_id().await?;
    let rows: Vec<PurchaseRow> = sqlx::query_as(
        r#"
        SELECT t.date, t.description, -t.amount,
               COALESCE(NULLIF(trim(pu.name), ''), pu.email) AS paid_by_name,
               COALESCE(NULLIF(trim(fu.name), ''), fu.email) AS for_user_name
        FROM report_transactions t
        JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        LEFT JOIN users pu ON pu.id = t.paid_by
        LEFT JOIN users fu ON fu.id = t.for_user
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.amount < 0
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false
          AND COALESCE(p.ignored, false) = false
          AND (c.id = $4 OR c.parent_id = $4)
        ORDER BY t.date, t.id
        "#,
    )
    .bind(household_id)
    .bind(date_from)
    .bind(date_to)
    .bind(category_id)
    .fetch_all(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let items: Vec<PurchaseItem> = rows
        .into_iter()
        .map(
            |(date, description, amount, paid_by_name, for_user_name)| PurchaseItem {
                date,
                description,
                amount,
                paid_by_name,
                for_user_name,
            },
        )
        .collect();
    Ok(group_purchases(&items))
}
