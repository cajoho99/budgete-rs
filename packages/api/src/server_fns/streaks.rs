//! No-spend streak goals ("7 days without buying food out").

use crate::models::SpendingStreak;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id, crate::db::pool, crate::models::Category,
    crate::streaks::streak_stats, chrono::NaiveDate,
};

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct StreakRow {
    id: Uuid,
    category_id: Option<Uuid>,
    target_days: i32,
    start_date: NaiveDate,
    category_name: Option<String>,
    category_color: Option<String>,
    category_parent_id: Option<Uuid>,
}

/// All no-spend goals of the current household, with current and best streaks.
#[server]
pub async fn list_spending_streaks() -> Result<Vec<SpendingStreak>, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    let today = chrono::Local::now().date_naive();

    let rows: Vec<StreakRow> = sqlx::query_as(
        r#"
        SELECT s.id, s.category_id, s.target_days, s.start_date,
               c.name AS category_name, c.color AS category_color,
               c.parent_id AS category_parent_id
        FROM spending_streaks s
        LEFT JOIN categories c ON c.id = s.category_id
        WHERE s.household_id = $1
        ORDER BY s.created_at
        "#,
    )
    .bind(household_id)
    .fetch_all(db)
    .await
    .map_err(db_err)?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let effective_start = row.start_date.min(today);
        let spend_dates: Vec<NaiveDate> = sqlx::query_scalar(
            r#"
            SELECT DISTINCT t.date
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
              AND ($4::uuid IS NULL OR c.id = $4 OR c.parent_id = $4)
            ORDER BY t.date
            "#,
        )
        .bind(household_id)
        .bind(effective_start)
        .bind(today)
        .bind(row.category_id)
        .fetch_all(db)
        .await
        .map_err(db_err)?;

        let stats = streak_stats(&spend_dates, row.start_date, today);
        out.push(SpendingStreak {
            id: row.id,
            category: row.category_id.map(|id| Category {
                id,
                name: row.category_name.unwrap_or_default(),
                color: row.category_color.unwrap_or_default(),
                parent_id: row.category_parent_id,
                ignored: false,
            }),
            target_days: row.target_days,
            start_date: row.start_date,
            current_days: stats.current_days,
            best_days: stats.best_days,
            last_spend_date: stats.last_spend_date,
        });
    }
    Ok(out)
}

/// Start a new no-spend streak goal. `category_id = None` counts any spending.
#[server]
pub async fn create_spending_streak(
    category_id: Option<Uuid>,
    target_days: i32,
) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    if target_days <= 0 {
        return Err(ServerFnError::new("The target must be at least 1 day."));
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
        "INSERT INTO spending_streaks (household_id, category_id, target_days, start_date) \
         VALUES ($1, $2, $3, CURRENT_DATE)",
    )
    .bind(household_id)
    .bind(category_id)
    .bind(target_days)
    .execute(pool())
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Remove a no-spend goal; its purchases stay untouched.
#[server]
pub async fn delete_spending_streak(id: Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    sqlx::query("DELETE FROM spending_streaks WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(())
}
