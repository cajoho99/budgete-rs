use crate::models::BudgetPeriodConfig;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool, crate::models::PeriodUnit};

/// Raw `households` period columns: (unit, count, anchor, respect_red_days).
#[cfg(feature = "server")]
type BudgetPeriodRow = (Option<String>, Option<i32>, Option<chrono::NaiveDate>, bool);

#[cfg(feature = "server")]
fn unit_to_str(unit: PeriodUnit) -> &'static str {
    match unit {
        PeriodUnit::Day => "day",
        PeriodUnit::Month => "month",
    }
}

#[cfg(feature = "server")]
fn unit_from_str(s: &str) -> Result<PeriodUnit, ServerFnError> {
    match s {
        "day" => Ok(PeriodUnit::Day),
        "month" => Ok(PeriodUnit::Month),
        other => Err(ServerFnError::new(format!("invalid period_unit: {other}"))),
    }
}

/// The current household's stored budget period, or `None` if never configured.
#[server]
pub async fn get_budget_period() -> Result<Option<BudgetPeriodConfig>, ServerFnError> {
    let household_id = current_household_id().await?;
    budget_period_for_household(household_id).await
}

/// Stored budget period for an explicit household. Used by token-authenticated
/// server routes (such as the iPhone widget) that have no user session.
#[cfg(feature = "server")]
pub(crate) async fn budget_period_for_household(
    household_id: uuid::Uuid,
) -> Result<Option<BudgetPeriodConfig>, ServerFnError> {
    let db = pool();

    let row: Option<BudgetPeriodRow> = sqlx::query_as(
        "SELECT period_unit, period_count, period_anchor, period_respect_red_days \
             FROM households WHERE id = $1",
    )
    .bind(household_id)
    .fetch_optional(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    match row {
        Some((Some(unit), Some(count), Some(anchor), respect_red_days)) => {
            Ok(Some(BudgetPeriodConfig {
                unit: unit_from_str(&unit)?,
                count,
                anchor,
                respect_red_days,
            }))
        }
        _ => Ok(None),
    }
}

/// Store (replace) the current household's budget period.
#[server]
pub async fn set_budget_period(config: BudgetPeriodConfig) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();

    sqlx::query(
        "UPDATE households SET \
             period_unit = $1, period_count = $2, period_anchor = $3, period_respect_red_days = $4 \
         WHERE id = $5",
    )
    .bind(unit_to_str(config.unit))
    .bind(config.count)
    .bind(config.anchor)
    .bind(config.respect_red_days)
    .bind(household_id)
    .execute(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(())
}
