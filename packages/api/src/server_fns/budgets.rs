//! Per-category budgets ("envelopes") for the current budget period.
//!
//! A household sets one standing amount per top-level category. Spending in a
//! category's subcategories counts toward its parent's envelope. The period is
//! the household's configured salary period, or the calendar month.

use crate::models::{BudgetAmount, BudgetKind, BudgetOverview, BudgetPeriodConfig};
use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id, crate::db::pool, crate::models::Envelope,
    std::collections::HashMap, uuid::Uuid,
};

/// How many earlier periods the suggested budget averages over.
pub const SUGGESTION_PERIODS: i32 = 3;

/// Inclusive `[start, end]` of the period `offset` steps from the one containing
/// `today`: the configured salary period, or calendar months when unset.
pub fn budget_period(
    config: Option<&BudgetPeriodConfig>,
    today: NaiveDate,
    offset: i32,
) -> (NaiveDate, NaiveDate) {
    if let Some(cfg) = config {
        return crate::period::period_containing(cfg, today, offset);
    }
    let months = today.year() * 12 + today.month0() as i32 + offset;
    let (y, m0) = (months.div_euclid(12), months.rem_euclid(12) as u32);
    let start = NaiveDate::from_ymd_opt(y, m0 + 1, 1).expect("valid month start");
    let next = if m0 == 11 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(y, m0 + 2, 1)
    }
    .expect("valid month start");
    (start, next - Duration::days(1))
}

/// Round a suggested budget up to a friendly number: the next whole 100.
pub fn friendly_round_up(amount: Decimal) -> Decimal {
    if amount <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    let hundred = Decimal::ONE_HUNDRED;
    (amount / hundred).ceil() * hundred
}

/// Turn the total spent over `periods_with_data` earlier periods into a
/// suggested per-period budget.
pub fn suggest(total_spent: Decimal, periods_with_data: i32) -> Decimal {
    if periods_with_data <= 0 || total_spent <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    friendly_round_up(total_spent / Decimal::from(periods_with_data))
}

/// Guess a category's section from its net flow: money that mostly comes in
/// is income, everything else starts out as variable spending.
pub fn infer_kind(net_out: Decimal) -> BudgetKind {
    if net_out < Decimal::ZERO {
        BudgetKind::Income
    } else {
        BudgetKind::Variable
    }
}

/// The actual outcome ("utfall") for a section from its net money out:
/// money received for income, money out otherwise. Never negative.
pub fn outcome(kind: BudgetKind, net_out: Decimal) -> Decimal {
    let value = if kind == BudgetKind::Income {
        -net_out
    } else {
        net_out
    };
    value.max(Decimal::ZERO)
}

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

/// Net spending (purchases minus refunds) per top-level category in a date range.
#[cfg(feature = "server")]
async fn spending_by_top_category(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<HashMap<Uuid, Decimal>, ServerFnError> {
    let rows: Vec<(Uuid, Decimal)> = sqlx::query_as(
        r#"
        SELECT COALESCE(c.parent_id, c.id) AS top_id, -SUM(t.amount) AS net
        FROM transactions t
        JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1
          AND t.date BETWEEN $2 AND $3
          AND t.is_pending = false
          AND c.ignored = false
          AND COALESCE(p.ignored, false) = false
        GROUP BY 1
        "#,
    )
    .bind(household_id)
    .bind(start)
    .bind(end)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows.into_iter().collect())
}

/// The Budget page's data: one envelope per top-level spending category for
/// the current period, plus income and unsorted purchases.
#[server]
pub async fn get_budget_overview() -> Result<BudgetOverview, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    let today = chrono::Local::now().date_naive();
    let config = crate::server_fns::budget_period::get_budget_period().await?;
    let (start, end) = budget_period(config.as_ref(), today, 0);

    // Spending now, and over the earlier periods used for suggestions.
    let spent_now = spending_by_top_category(household_id, start, end).await?;
    let hist_start = budget_period(config.as_ref(), today, -SUGGESTION_PERIODS).0;
    let hist_end = start - Duration::days(1);
    let spent_hist = spending_by_top_category(household_id, hist_start, hist_end).await?;

    // Only average over earlier periods the household actually has data for.
    let first_date: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT MIN(date) FROM transactions WHERE household_id = $1 AND is_pending = false",
    )
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(db_err)?;
    let periods_with_data = (1..=SUGGESTION_PERIODS)
        .filter(|i| {
            let (_, p_end) = budget_period(config.as_ref(), today, -i);
            first_date.is_some_and(|f| f <= p_end)
        })
        .count() as i32;

    let categories: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, color, budget_kind FROM categories \
         WHERE household_id = $1 AND parent_id IS NULL AND ignored = false ORDER BY name",
    )
    .bind(household_id)
    .fetch_all(db)
    .await
    .map_err(db_err)?;

    let budgets: HashMap<Uuid, Decimal> = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT category_id, amount FROM budgets WHERE household_id = $1",
    )
    .bind(household_id)
    .fetch_all(db)
    .await
    .map_err(db_err)?
    .into_iter()
    .collect();

    let mut envelopes: Vec<Envelope> = categories
        .into_iter()
        .map(|(id, name, color, stored_kind)| {
            let net_now = spent_now.get(&id).copied().unwrap_or_default();
            let net_hist = spent_hist.get(&id).copied().unwrap_or_default();
            let chosen = stored_kind.as_deref().and_then(BudgetKind::parse);
            let kind = chosen.unwrap_or_else(|| infer_kind(net_now + net_hist));
            Envelope {
                category_id: id,
                name,
                color,
                kind,
                kind_chosen: chosen.is_some(),
                budget: budgets.get(&id).copied(),
                spent: outcome(kind, net_now),
                suggested: suggest(outcome(kind, net_hist), periods_with_data),
            }
        })
        .filter(|e| e.budget.is_some() || e.spent > Decimal::ZERO || e.suggested > Decimal::ZERO)
        .collect();
    // Budget-sheet order: income, fixed, variable, savings; biggest first within.
    envelopes.sort_by(|a, b| {
        a.kind.cmp(&b.kind).then_with(|| {
            b.budget
                .unwrap_or_default()
                .cmp(&a.budget.unwrap_or_default())
                .then_with(|| b.spent.cmp(&a.spent))
        })
    });

    let income: Decimal = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(t.amount), 0)
        FROM transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1 AND t.date BETWEEN $2 AND $3 AND t.amount > 0
          AND t.is_pending = false
          AND COALESCE(c.ignored, false) = false AND COALESCE(p.ignored, false) = false
        "#,
    )
    .bind(household_id)
    .bind(start)
    .bind(end)
    .fetch_one(db)
    .await
    .map_err(db_err)?;

    let (unsorted_count, unsorted_spent): (i64, Decimal) = sqlx::query_as(
        r#"
        SELECT COUNT(*), COALESCE(-SUM(amount) FILTER (WHERE amount < 0), 0)
        FROM transactions
        WHERE household_id = $1 AND category_id IS NULL AND is_pending = false
        "#,
    )
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(db_err)?;

    let outlay_balance: Decimal = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(t.amount), 0)
        FROM transactions t
        JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1 AND (c.budget_kind = $2 OR p.budget_kind = $2)
        "#,
    )
    .bind(household_id)
    .bind(crate::server_fns::split::OUTLAY_KIND)
    .fetch_one(db)
    .await
    .map_err(db_err)?;

    Ok(BudgetOverview {
        outlay_balance,
        period_start: start,
        period_end: end,
        today,
        envelopes,
        income,
        unsorted_count,
        unsorted_spent,
    })
}

/// Store budgets for the given top-level categories. An amount of zero (or
/// less) removes that category's budget.
#[server]
pub async fn set_budgets(amounts: Vec<BudgetAmount>) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let mut tx = pool().begin().await.map_err(db_err)?;

    for BudgetAmount {
        category_id,
        amount,
        kind,
    } in amounts
    {
        // Only the household's own top-level categories can carry a budget.
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories \
             WHERE id = $1 AND household_id = $2 AND parent_id IS NULL)",
        )
        .bind(category_id)
        .bind(household_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        if !owned {
            return Err(ServerFnError::new("unknown category"));
        }

        sqlx::query("UPDATE categories SET budget_kind = $1 WHERE id = $2")
            .bind(kind.as_str())
            .bind(category_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        if amount <= Decimal::ZERO {
            sqlx::query("DELETE FROM budgets WHERE household_id = $1 AND category_id = $2")
                .bind(household_id)
                .bind(category_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        } else {
            sqlx::query(
                "INSERT INTO budgets (household_id, category_id, amount) VALUES ($1, $2, $3) \
                 ON CONFLICT (household_id, category_id) DO UPDATE SET amount = EXCLUDED.amount",
            )
            .bind(household_id)
            .bind(category_id)
            .bind(amount.round_dp(2))
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
    }

    tx.commit().await.map_err(db_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }
    fn date(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn calendar_month_fallback() {
        let today = date(2026, 12, 14);
        assert_eq!(
            budget_period(None, today, 0),
            (date(2026, 12, 1), date(2026, 12, 31))
        );
        assert_eq!(
            budget_period(None, today, -1),
            (date(2026, 11, 1), date(2026, 11, 30))
        );
        assert_eq!(
            budget_period(None, today, 1),
            (date(2027, 1, 1), date(2027, 1, 31))
        );
        assert_eq!(
            budget_period(None, date(2026, 1, 5), -3),
            (date(2025, 10, 1), date(2025, 10, 31))
        );
    }

    #[test]
    fn kinds_and_outcomes() {
        assert_eq!(infer_kind(d("-32000")), BudgetKind::Income);
        assert_eq!(infer_kind(d("500")), BudgetKind::Variable);
        assert_eq!(infer_kind(d("0")), BudgetKind::Variable);
        assert_eq!(outcome(BudgetKind::Income, d("-32000")), d("32000"));
        assert_eq!(outcome(BudgetKind::Variable, d("1200")), d("1200"));
        assert_eq!(outcome(BudgetKind::Fixed, d("-50")), d("0"));
        assert_eq!(BudgetKind::parse("savings"), Some(BudgetKind::Savings));
        assert_eq!(BudgetKind::parse("nope"), None);
    }

    #[test]
    fn suggestions_round_up_to_hundreds() {
        assert_eq!(friendly_round_up(d("1243.50")), d("1300"));
        assert_eq!(friendly_round_up(d("1200")), d("1200"));
        assert_eq!(friendly_round_up(d("0")), d("0"));
        assert_eq!(suggest(d("2900"), 2), d("1500"));
        assert_eq!(suggest(d("2900"), 0), d("0"));
        assert_eq!(suggest(d("-50"), 3), d("0"));
    }
}
