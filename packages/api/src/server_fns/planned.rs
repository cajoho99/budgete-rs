//! Manually planned upcoming payments.

use crate::models::PlannedPayment;
use chrono::NaiveDate;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool, crate::models::Category};

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct PlannedRow {
    id: Uuid,
    description: String,
    amount: Decimal,
    due_date: NaiveDate,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    category_color: Option<String>,
    category_parent_id: Option<Uuid>,
}

/// Planned payments of the current household, earliest due date first.
#[server]
pub async fn list_planned_payments() -> Result<Vec<PlannedPayment>, ServerFnError> {
    let household_id = current_household_id().await?;
    let rows: Vec<PlannedRow> = sqlx::query_as(
        r#"
        SELECT p.id, p.description, p.amount, p.due_date,
               c.id AS category_id, c.name AS category_name, c.color AS category_color,
               c.parent_id AS category_parent_id
        FROM planned_payments p
        LEFT JOIN categories c ON c.id = p.category_id
        WHERE p.household_id = $1
        ORDER BY p.due_date, p.created_at
        "#,
    )
    .bind(household_id)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows
        .into_iter()
        .map(|r| PlannedPayment {
            id: r.id,
            description: r.description,
            amount: r.amount,
            due_date: r.due_date,
            category: r.category_id.map(|id| Category {
                id,
                name: r.category_name.unwrap_or_default(),
                color: r.category_color.unwrap_or_default(),
                parent_id: r.category_parent_id,
                ignored: false,
            }),
        })
        .collect())
}

/// Add a manual upcoming payment.
#[server]
pub async fn create_planned_payment(
    description: String,
    amount: Decimal,
    due_date: NaiveDate,
    category_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let description = description.trim();
    if description.is_empty() {
        return Err(ServerFnError::new("Give the payment a name."));
    }
    if amount <= Decimal::ZERO {
        return Err(ServerFnError::new("The amount must be more than 0."));
    }
    if let Some(category_id) = category_id {
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND household_id = $2)",
        )
        .bind(category_id)
        .bind(household_id)
        .fetch_one(pool())
        .await
        .map_err(db_err)?;
        if !owned {
            return Err(ServerFnError::new("unknown category"));
        }
    }
    sqlx::query(
        "INSERT INTO planned_payments (household_id, description, amount, due_date, category_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(household_id)
    .bind(description)
    .bind(amount.round_dp(2))
    .bind(due_date)
    .bind(category_id)
    .execute(pool())
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Remove a manually planned payment; transactions are untouched.
#[server]
pub async fn delete_planned_payment(id: Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    sqlx::query("DELETE FROM planned_payments WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(())
}
