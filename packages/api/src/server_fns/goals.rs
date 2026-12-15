//! Savings goals: create, edit, delete, and list them with their progress.

use crate::models::{GoalInput, SavingsGoal};
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::models::{Category, Group},
    chrono::NaiveDate,
    rust_decimal::Decimal,
};

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct GoalRow {
    id: Uuid,
    name: String,
    target_amount: Decimal,
    target_date: Option<NaiveDate>,
    start_date: NaiveDate,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    category_color: Option<String>,
    category_parent_id: Option<Uuid>,
    category_ignored: Option<bool>,
    group_id: Option<Uuid>,
    group_name: Option<String>,
    group_description: Option<String>,
    saved: Decimal,
}

#[cfg(feature = "server")]
impl From<GoalRow> for SavingsGoal {
    fn from(r: GoalRow) -> Self {
        SavingsGoal {
            id: r.id,
            name: r.name,
            target_amount: r.target_amount,
            target_date: r.target_date,
            start_date: r.start_date,
            category: r.category_id.map(|id| Category {
                id,
                name: r.category_name.unwrap_or_default(),
                color: r.category_color.unwrap_or_default(),
                parent_id: r.category_parent_id,
                ignored: r.category_ignored.unwrap_or(false),
            }),
            group: r.group_id.map(|id| Group {
                id,
                name: r.group_name.unwrap_or_default(),
                description: r.group_description.unwrap_or_default(),
            }),
            saved: r.saved,
        }
    }
}

/// Check a goal before saving: a name, a positive target, at most one link,
/// and the link must belong to the household.
#[cfg(feature = "server")]
async fn validate(household_id: Uuid, input: &GoalInput) -> Result<(), ServerFnError> {
    if input.name.trim().is_empty() {
        return Err(ServerFnError::new("Give the goal a name."));
    }
    if input.target_amount <= Decimal::ZERO {
        return Err(ServerFnError::new("The target must be more than 0."));
    }
    if input.category_id.is_some() && input.group_id.is_some() {
        return Err(ServerFnError::new(
            "Link the goal to a category or a project, not both.",
        ));
    }
    if let Some(id) = input.category_id {
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND household_id = $2)",
        )
        .bind(id)
        .bind(household_id)
        .fetch_one(pool())
        .await
        .map_err(db_err)?;
        if !owned {
            return Err(ServerFnError::new("unknown category"));
        }
    }
    if let Some(id) = input.group_id {
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM groups WHERE id = $1 AND household_id = $2)",
        )
        .bind(id)
        .bind(household_id)
        .fetch_one(pool())
        .await
        .map_err(db_err)?;
        if !owned {
            return Err(ServerFnError::new("unknown project"));
        }
    }
    Ok(())
}

/// The household's savings goals with how much has been saved, those with
/// the nearest target date first.
#[server]
pub async fn list_goals() -> Result<Vec<SavingsGoal>, ServerFnError> {
    let household_id = current_household_id().await?;
    let rows: Vec<GoalRow> = sqlx::query_as(crate::goals::LIST_GOALS_SQL)
        .bind(household_id)
        .fetch_all(pool())
        .await
        .map_err(db_err)?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Create a savings goal.
#[server]
pub async fn create_goal(input: GoalInput) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    validate(household_id, &input).await?;
    sqlx::query(
        "INSERT INTO savings_goals \
         (household_id, name, target_amount, target_date, category_id, group_id, start_date) \
         VALUES ($1, $2, $3, $4, $5, $6, COALESCE($7, CURRENT_DATE))",
    )
    .bind(household_id)
    .bind(input.name.trim())
    .bind(input.target_amount.round_dp(2))
    .bind(input.target_date)
    .bind(input.category_id)
    .bind(input.group_id)
    .bind(input.start_date)
    .execute(pool())
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Change one of the household's savings goals.
#[server]
pub async fn update_goal(id: Uuid, input: GoalInput) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    validate(household_id, &input).await?;
    let result = sqlx::query(
        "UPDATE savings_goals SET name = $1, target_amount = $2, target_date = $3, \
             category_id = $4, group_id = $5, start_date = COALESCE($6, start_date) \
         WHERE id = $7 AND household_id = $8",
    )
    .bind(input.name.trim())
    .bind(input.target_amount.round_dp(2))
    .bind(input.target_date)
    .bind(input.category_id)
    .bind(input.group_id)
    .bind(input.start_date)
    .bind(id)
    .bind(household_id)
    .execute(pool())
    .await
    .map_err(db_err)?;
    if result.rows_affected() == 0 {
        return Err(ServerFnError::new("Goal not found"));
    }
    Ok(())
}

/// Delete one of the household's savings goals (its transactions stay).
#[server]
pub async fn delete_goal(id: Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    sqlx::query("DELETE FROM savings_goals WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(())
}
