use crate::models::{CategorySpend, SpendingOverTime};
use chrono::NaiveDate;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::db_rows::{CategorySpendRow, OverTimeRow},
};

/// Expense and income totals per category for the current household in the given
/// date range, optionally scoped to a project (group). A category may contain
/// both (e.g. a purchase and a later reimbursement), so each is summed
/// separately and returned as a positive value. Ordered by expense, largest
/// first.
#[server]
pub async fn get_spending_by_category(
    date_from: NaiveDate,
    date_to: NaiveDate,
    group_id: Option<Uuid>,
) -> Result<Vec<CategorySpend>, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();

    let rows: Vec<CategorySpendRow> = sqlx::query_as(
        r#"
        SELECT
            c.id,
            c.name,
            c.color,
            c.parent_id,
            p.name  AS parent_name,
            p.color AS parent_color,
            SUM(CASE WHEN t.amount < 0 THEN -t.amount ELSE 0::numeric END) AS expenses,
            SUM(CASE WHEN t.amount > 0 THEN  t.amount ELSE 0::numeric END) AS income
        FROM report_transactions t
        JOIN categories c ON t.category_id = c.id
        LEFT JOIN categories p ON c.parent_id = p.id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.is_pending = false
          AND c.ignored = false
          AND ($4::uuid IS NULL OR EXISTS (
                SELECT 1 FROM transaction_groups tg
                WHERE tg.transaction_id = t.id AND tg.group_id = $4
              ))
        GROUP BY c.id, c.name, c.color, c.parent_id, p.name, p.color
        ORDER BY expenses DESC, income DESC
        "#,
    )
    .bind(household_id)
    .bind(date_from)
    .bind(date_to)
    .bind(group_id)
    .fetch_all(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|r| CategorySpend {
            category_id: r.id,
            category_name: r.name,
            category_color: r.color,
            parent_id: r.parent_id,
            parent_name: r.parent_name,
            parent_color: r.parent_color,
            expenses: r.expenses,
            income: r.income,
        })
        .collect())
}

/// Shared by the series endpoint and its database tests.
pub const SPENDING_OVER_TIME_SQL: &str = r#"
        SELECT
            DATE_TRUNC($5, t.date::timestamp)::date AS period_start,
            SUM(CASE WHEN t.amount < 0 THEN -t.amount ELSE 0::numeric END) AS expenses,
            SUM(CASE WHEN t.amount > 0 THEN  t.amount ELSE 0::numeric END) AS income
        FROM report_transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false
          AND ($4::uuid IS NULL OR EXISTS (
                SELECT 1 FROM transaction_groups tg
                WHERE tg.transaction_id = t.id AND tg.group_id = $4
              ))
        GROUP BY 1
        ORDER BY 1
        "#;

/// Expenses and income for the current household aggregated by calendar day or month for
/// the given date range, optionally scoped to a project. Both `expenses` and
/// `income` are positive values.
#[server]
pub async fn get_spending_over_time(
    date_from: NaiveDate,
    date_to: NaiveDate,
    group_id: Option<Uuid>,
    daily: bool,
) -> Result<Vec<SpendingOverTime>, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();

    let rows: Vec<OverTimeRow> = sqlx::query_as(SPENDING_OVER_TIME_SQL)
        .bind(household_id)
        .bind(date_from)
        .bind(date_to)
        .bind(group_id)
        .bind(if daily { "day" } else { "month" })
        .fetch_all(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|r| SpendingOverTime {
            period_start: r.period_start,
            expenses: r.expenses,
            income: r.income,
        })
        .collect())
}

/// Net spending per top-level category and "for whom" (shared or a member)
/// in a date range, optionally scoped to a project. Only categories that
/// count in the budget are included.
#[server]
pub async fn get_spending_by_person(
    date_from: NaiveDate,
    date_to: NaiveDate,
    group_id: Option<Uuid>,
) -> Result<Vec<crate::models::PersonSpend>, ServerFnError> {
    let household_id = current_household_id().await?;
    let rows: Vec<(Uuid, String, String, Option<Uuid>, rust_decimal::Decimal)> = sqlx::query_as(
        r#"
        SELECT
            COALESCE(p.id, c.id)       AS top_id,
            COALESCE(p.name, c.name)   AS top_name,
            COALESCE(p.color, c.color) AS top_color,
            t.for_user,
            -SUM(t.amount)             AS spent
        FROM report_transactions t
        JOIN categories c ON t.category_id = c.id
        LEFT JOIN categories p ON c.parent_id = p.id
        WHERE t.household_id = $1
          AND t.date >= $2
          AND t.date <= $3
          AND t.is_pending = false
          AND c.ignored = false
          AND COALESCE(p.ignored, false) = false
          AND ($4::uuid IS NULL OR EXISTS (
                SELECT 1 FROM transaction_groups tg
                WHERE tg.transaction_id = t.id AND tg.group_id = $4
              ))
        GROUP BY 1, 2, 3, 4
        HAVING -SUM(t.amount) > 0
        ORDER BY 2
        "#,
    )
    .bind(household_id)
    .bind(date_from)
    .bind(date_to)
    .bind(group_id)
    .fetch_all(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(
            |(category_id, category_name, category_color, for_user, spent)| {
                crate::models::PersonSpend {
                    category_id,
                    category_name,
                    category_color,
                    for_user,
                    spent,
                }
            },
        )
        .collect())
}
