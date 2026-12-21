//! Per-category budgets ("envelopes") for the current budget period.
//!
//! A household sets one standing amount per top-level category. Spending in a
//! category's subcategories counts toward its parent's envelope. The period is
//! the household's configured salary period, or the calendar month.

use crate::models::{BudgetAmount, BudgetKind, BudgetOverview, BudgetPeriodConfig, PeriodUnit};
use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_household_id,
    crate::db::pool,
    crate::insights::{build_insights, SpendItem},
    crate::models::{Envelope, SubcategoryEnvelope},
    std::collections::HashMap,
    uuid::Uuid,
};

/// How many budget periods (including the current one) are scanned when
/// looking for repeated spending on the home page.
#[cfg(feature = "server")]
const INSIGHT_LOOKBACK_PERIODS: i32 = 12;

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

/// A month used for day-based budget period scaling.
const DAYS_PER_MONTH: i32 = 30;

/// How many months the configured budget period represents. Budgets are stored
/// per month and scaled to the current period with this multiplier.
pub fn budget_period_months(config: Option<&BudgetPeriodConfig>) -> Decimal {
    match config {
        None => Decimal::ONE,
        Some(cfg) => match cfg.unit {
            PeriodUnit::Month => Decimal::from(cfg.count.max(1)),
            PeriodUnit::Day => Decimal::from(cfg.count.max(0)) / Decimal::from(DAYS_PER_MONTH),
        },
    }
}

/// Convert a stored monthly budget to the amount for the configured period.
pub fn period_budget(monthly: Decimal, config: Option<&BudgetPeriodConfig>) -> Decimal {
    (monthly * budget_period_months(config)).round_dp(2)
}

/// Turn the total spent over `periods_with_data` earlier periods into a
/// suggested monthly budget, rounded up to the next whole 100.
pub fn suggest(
    total_spent: Decimal,
    periods_with_data: i32,
    config: Option<&BudgetPeriodConfig>,
) -> Decimal {
    if periods_with_data <= 0 || total_spent <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    let per_period = total_spent / Decimal::from(periods_with_data);
    let monthly = per_period / budget_period_months(config);
    friendly_round_up(monthly)
}

/// Longest rollover history counted, in periods (ten years of months).
pub const MAX_ROLLOVER_PERIODS: i32 = 120;

/// The whole periods before the current one that started on or after
/// `since`, as `(count, start of the earliest)`. `None` when there are none
/// (rollover was switched on this period).
pub fn rollover_periods(
    config: Option<&BudgetPeriodConfig>,
    today: NaiveDate,
    since: NaiveDate,
) -> Option<(u32, NaiveDate)> {
    let mut found = None;
    for k in 1..=MAX_ROLLOVER_PERIODS {
        let (start, _) = budget_period(config, today, -k);
        if start < since {
            break;
        }
        found = Some((k as u32, start));
    }
    found
}

/// Money carried into this period: `periods` budgets minus what was spent
/// in them. Positive = saved up, negative = overspent.
pub fn carried_amount(periods: u32, budget: Decimal, spent: Decimal) -> Decimal {
    Decimal::from(periods) * budget - spent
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

#[cfg(feature = "server")]
type CategoryTreeRow = (Uuid, String, String, Option<Uuid>, Option<String>);

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct InsightRow {
    date: NaiveDate,
    description: String,
    amount: Decimal,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    category_color: Option<String>,
    parent_id: Option<Uuid>,
    parent_name: Option<String>,
    parent_color: Option<String>,
    category_budget_kind: Option<String>,
    parent_budget_kind: Option<String>,
}

/// Booked expenses in `[start, end]`, including unsorted purchases, for the
/// home-page spending insights.
#[cfg(feature = "server")]
async fn spending_items(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Vec<SpendItem>, ServerFnError> {
    let rows: Vec<InsightRow> = sqlx::query_as(
        r#"
        SELECT t.date, t.description, -t.amount AS amount,
               c.id AS category_id, c.name AS category_name, c.color AS category_color,
               p.id AS parent_id, p.name AS parent_name, p.color AS parent_color,
               c.budget_kind AS category_budget_kind, p.budget_kind AS parent_budget_kind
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
        ORDER BY t.date, t.id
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
        .map(|r| SpendItem {
            date: r.date,
            description: r.description,
            amount: r.amount,
            category_id: r.category_id,
            category_name: r.category_name,
            category_color: r.category_color,
            parent_id: r.parent_id,
            parent_name: r.parent_name,
            parent_color: r.parent_color,
            category_budget_kind: r.category_budget_kind,
            parent_budget_kind: r.parent_budget_kind,
        })
        .collect())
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
          AND NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.incoming_id = t.id)
          AND NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.outgoing_id = t.id
                          AND (NOT l.is_transfer OR COALESCE(p.budget_kind, c.budget_kind, '') <> 'savings'))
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

/// Sum of the budgets stored for one category between `from` (inclusive) and
/// `to` (exclusive), used when carrying rollover across monthly budgets.
#[cfg(feature = "server")]
async fn budget_sums_between(
    household_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<HashMap<Uuid, Decimal>, ServerFnError> {
    if from >= to {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Decimal)> = sqlx::query_as(
        r#"
        SELECT COALESCE(c.parent_id, c.id) AS top_id, COALESCE(SUM(b.amount), 0)
        FROM budgets b
        JOIN categories c ON c.id = b.category_id
        WHERE b.household_id = $1
          AND b.period_start >= $2
          AND b.period_start < $3
        GROUP BY 1
        "#,
    )
    .bind(household_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows.into_iter().collect())
}

/// Net spending per exact (leaf) category in a date range. Used to break
/// top-level budget rows down into subcategories.
#[cfg(feature = "server")]
async fn spending_by_leaf_category(
    household_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<HashMap<Uuid, Decimal>, ServerFnError> {
    let rows: Vec<(Uuid, Decimal)> = sqlx::query_as(
        r#"
        SELECT c.id, -SUM(t.amount) AS net
        FROM transactions t
        JOIN categories c ON c.id = t.category_id
        LEFT JOIN categories p ON p.id = c.parent_id
        WHERE t.household_id = $1
          AND t.date BETWEEN $2 AND $3
          AND t.is_pending = false
          AND c.ignored = false
          AND COALESCE(p.ignored, false) = false
          AND NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.incoming_id = t.id)
          AND NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.outgoing_id = t.id
                          AND (NOT l.is_transfer OR COALESCE(p.budget_kind, c.budget_kind, '') <> 'savings'))
        GROUP BY c.id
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
pub async fn get_budget_overview(period_offset: i32) -> Result<BudgetOverview, ServerFnError> {
    let household_id = current_household_id().await?;
    build_budget_overview(household_id, period_offset).await
}

/// Shared server-side implementation, also used by the read-only iPhone widget
/// endpoint (which authenticates with a personal API token instead of a session).
#[cfg(feature = "server")]
pub(crate) async fn build_budget_overview(
    household_id: Uuid,
    period_offset: i32,
) -> Result<BudgetOverview, ServerFnError> {
    let db = pool();
    let today = chrono::Local::now().date_naive();
    let config =
        crate::server_fns::budget_period::budget_period_for_household(household_id).await?;
    let (start, end) = budget_period(config.as_ref(), today, period_offset);

    // Spending now, and over the earlier periods used for suggestions.
    let spent_now = spending_by_top_category(household_id, start, end).await?;
    let hist_start = budget_period(config.as_ref(), today, period_offset - SUGGESTION_PERIODS).0;
    let hist_end = start - Duration::days(1);
    let spent_hist = spending_by_top_category(household_id, hist_start, hist_end).await?;
    let leaf_hist = spending_by_leaf_category(household_id, hist_start, hist_end).await?;

    // Only average over earlier periods the household actually has data for.
    let first_date: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT MIN(date) FROM report_transactions WHERE household_id = $1 AND is_pending = false",
    )
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(db_err)?;
    let periods_with_data = (1..=SUGGESTION_PERIODS)
        .filter(|i| {
            let (_, p_end) = budget_period(config.as_ref(), today, period_offset - i);
            first_date.is_some_and(|f| f <= p_end)
        })
        .count() as i32;

    let all_categories: Vec<CategoryTreeRow> = sqlx::query_as(
        "SELECT id, name, color, parent_id, budget_kind FROM categories \
         WHERE household_id = $1 AND ignored = false ORDER BY name",
    )
    .bind(household_id)
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    let mut top_categories: Vec<(Uuid, String, String, Option<String>)> = Vec::new();
    let mut subs_by_parent: HashMap<Uuid, Vec<(Uuid, String, String)>> = HashMap::new();
    for (id, name, color, parent_id, budget_kind) in all_categories {
        match parent_id {
            Some(parent_id) => {
                subs_by_parent
                    .entry(parent_id)
                    .or_default()
                    .push((id, name, color));
            }
            None => top_categories.push((id, name, color, budget_kind)),
        }
    }
    let leaf_now = spending_by_leaf_category(household_id, start, end).await?;

    // category → (amount, rollover since) for the selected period only.
    let budgets: HashMap<Uuid, (Decimal, Option<NaiveDate>)> =
        sqlx::query_as::<_, (Uuid, Decimal, bool, Option<NaiveDate>)>(
            "SELECT category_id, amount, rollover, rollover_since FROM budgets \
             WHERE household_id = $1 AND period_start = $2",
        )
        .bind(household_id)
        .bind(start)
        .fetch_all(db)
        .await
        .map_err(db_err)?
        .into_iter()
        .map(|(id, amount, rollover, since)| (id, (amount, since.filter(|_| rollover))))
        .collect();

    // Spending and earlier monthly budgets since each rollover started.
    let mut spent_since: HashMap<NaiveDate, HashMap<Uuid, Decimal>> = HashMap::new();
    let mut budget_since: HashMap<NaiveDate, HashMap<Uuid, Decimal>> = HashMap::new();
    let mut since_dates: Vec<NaiveDate> = budgets
        .values()
        .filter_map(|(_, since)| *since)
        .filter(|since| *since < start)
        .collect();
    since_dates.sort_unstable();
    since_dates.dedup();
    for since in since_dates {
        let spent =
            spending_by_top_category(household_id, since, start - Duration::days(1)).await?;
        spent_since.insert(since, spent);
        let sums = budget_sums_between(household_id, since, start).await?;
        budget_since.insert(since, sums);
    }

    let mut envelopes: Vec<Envelope> = top_categories
        .into_iter()
        .map(|(id, name, color, stored_kind)| {
            let net_now = spent_now.get(&id).copied().unwrap_or_default();
            let net_hist = spent_hist.get(&id).copied().unwrap_or_default();
            let chosen = stored_kind.as_deref().and_then(BudgetKind::parse);
            let kind = chosen.unwrap_or_else(|| infer_kind(net_now + net_hist));
            let own_monthly_budget = budgets.get(&id).map(|(amount, _)| *amount);
            let rollover_since = budgets.get(&id).and_then(|(_, since)| *since);
            let rollover = kind.is_spending() && rollover_since.is_some();
            let carried = match (rollover, rollover_since) {
                (true, Some(since)) if since < start => {
                    let net_spent = spent_since
                        .get(&since)
                        .and_then(|m| m.get(&id))
                        .copied()
                        .unwrap_or_default();
                    let prior_budget = budget_since
                        .get(&since)
                        .and_then(|m| m.get(&id))
                        .copied()
                        .unwrap_or_default();
                    prior_budget - outcome(kind, net_spent)
                }
                _ => Decimal::ZERO,
            };
            let sub_rows = subs_by_parent.remove(&id).unwrap_or_default();
            // Parents with subcategories no longer carry a budget of their own;
            // their total is always the sum of their subcategory budgets.
            let parent_has_subs = !sub_rows.is_empty();
            let stored_own_monthly_budget = own_monthly_budget;
            let mut monthly_budget = if parent_has_subs {
                None
            } else {
                own_monthly_budget
            };
            let mut subcategories: Vec<SubcategoryEnvelope> = sub_rows
                .into_iter()
                .map(|(sub_id, sub_name, sub_color)| {
                    let net = leaf_now.get(&sub_id).copied().unwrap_or_default();
                    let net_hist_sub = leaf_hist.get(&sub_id).copied().unwrap_or_default();
                    let sub_monthly = budgets.get(&sub_id).map(|(amount, _)| *amount);
                    if let Some(amount) = sub_monthly {
                        monthly_budget = Some(monthly_budget.unwrap_or_default() + amount);
                    }
                    SubcategoryEnvelope {
                        category_id: sub_id,
                        name: sub_name,
                        color: sub_color,
                        spent: outcome(kind, net),
                        budget: sub_monthly.map(|amount| period_budget(amount, config.as_ref())),
                        monthly_budget: sub_monthly,
                        suggested: suggest(
                            outcome(kind, net_hist_sub),
                            periods_with_data,
                            config.as_ref(),
                        ),
                    }
                })
                .collect();
            let budget = monthly_budget.map(|amount| period_budget(amount, config.as_ref()));
            subcategories.retain(|sub| {
                sub.spent > Decimal::ZERO || sub.budget.is_some() || sub.suggested > Decimal::ZERO
            });
            subcategories.sort_by(|a, b| {
                b.budget
                    .unwrap_or_default()
                    .cmp(&a.budget.unwrap_or_default())
                    .then_with(|| b.spent.cmp(&a.spent))
                    .then_with(|| a.name.cmp(&b.name))
            });
            Envelope {
                category_id: id,
                name,
                color,
                kind,
                kind_chosen: chosen.is_some(),
                budget,
                monthly_budget,
                own_monthly_budget: if parent_has_subs {
                    None
                } else {
                    stored_own_monthly_budget
                },
                spent: outcome(kind, net_now),
                suggested: suggest(outcome(kind, net_hist), periods_with_data, config.as_ref()),
                rollover,
                carried,
                subcategories,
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
        FROM report_transactions t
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
        FROM report_transactions
        WHERE household_id = $1 AND category_id IS NULL AND is_pending = false AND (split_total IS NULL OR amount <> 0)
        "#,
    )
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(db_err)?;

    let outlay_balance: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount), 0) FROM outlay_transactions WHERE household_id = $1",
    )
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(db_err)?;

    // Patterns use the configured budget period (not calendar months) and look
    // back over several such periods to find repeated spending.
    let (prev_start, prev_end) = budget_period(config.as_ref(), today, period_offset - 1);
    let lookback_start = budget_period(
        config.as_ref(),
        today,
        period_offset - (INSIGHT_LOOKBACK_PERIODS - 1),
    )
    .0;
    let items = spending_items(household_id, lookback_start, end).await?;
    let insights = build_insights(
        &items,
        start,
        end,
        prev_start,
        prev_end,
        lookback_start,
        INSIGHT_LOOKBACK_PERIODS,
    );
    let overview_category_ids: Option<Vec<Uuid>> =
        sqlx::query_scalar("SELECT category_ids FROM overview_settings WHERE household_id = $1")
            .bind(household_id)
            .fetch_optional(db)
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
        insights,
        overview_category_ids,
    })
}

/// Store budgets for the given top-level categories in one budget period
/// (month). An amount of zero (or less) removes that category's budget for
/// that period only.
#[server]
pub async fn set_budgets(
    amounts: Vec<BudgetAmount>,
    period_start: NaiveDate,
) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let mut tx = pool().begin().await.map_err(db_err)?;

    for BudgetAmount {
        category_id,
        amount,
        kind,
        rollover,
    } in amounts
    {
        let rollover = rollover && kind.is_spending();
        // Both top-level categories and subcategories can carry a budget.
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories \
             WHERE id = $1 AND household_id = $2)",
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
            sqlx::query(
                "DELETE FROM budgets \
                 WHERE household_id = $1 AND category_id = $2 AND period_start = $3",
            )
            .bind(household_id)
            .bind(category_id)
            .bind(period_start)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        } else {
            // Switching rollover on starts counting from this period (or keeps
            // an earlier start if the category already rolled over); switching
            // it off forgets it.
            sqlx::query(
                "INSERT INTO budgets \
                     (household_id, category_id, period_start, amount, rollover, rollover_since) \
                 VALUES ($1, $2, $3, $4, $5, CASE WHEN $5 THEN $3::date END) \
                 ON CONFLICT (household_id, category_id, period_start) DO UPDATE SET \
                     amount = EXCLUDED.amount, \
                     rollover = EXCLUDED.rollover, \
                     rollover_since = CASE WHEN EXCLUDED.rollover \
                         THEN COALESCE( \
                             (SELECT MIN(b.rollover_since) FROM budgets b \
                              WHERE b.household_id = $1 AND b.category_id = $2 \
                                AND b.rollover AND b.period_start < $3), \
                             budgets.rollover_since, \
                             EXCLUDED.rollover_since) \
                         ELSE NULL END",
            )
            .bind(household_id)
            .bind(category_id)
            .bind(period_start)
            .bind(amount.round_dp(2))
            .bind(rollover)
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
    fn counts_rollover_periods_back_to_since() {
        let today = date(2026, 12, 14);
        // Switched on this month: nothing carried yet.
        assert_eq!(rollover_periods(None, today, date(2026, 12, 1)), None);
        // Switched on in September: Sep, Oct, Nov count.
        assert_eq!(
            rollover_periods(None, today, date(2026, 9, 1)),
            Some((3, date(2026, 9, 1)))
        );
        // A mid-month start only counts the whole periods after it.
        assert_eq!(
            rollover_periods(None, today, date(2026, 9, 15)),
            Some((2, date(2026, 10, 1)))
        );
        // Capped at ten years.
        assert_eq!(
            rollover_periods(None, today, date(1990, 1, 1)).map(|(n, _)| n),
            Some(MAX_ROLLOVER_PERIODS as u32)
        );
    }

    #[test]
    fn carries_underspend_and_overspend() {
        // 3 × 4 000 budgeted, 11 550 spent → 450 saved up.
        assert_eq!(carried_amount(3, d("4000"), d("11550")), d("450"));
        // 2 × 1 000 budgeted, 2 200 spent → 200 overspent.
        assert_eq!(carried_amount(2, d("1000"), d("2200")), d("-200"));
        assert_eq!(carried_amount(0, d("1000"), d("0")), d("0"));
    }

    #[test]
    fn suggestions_round_up_to_hundreds() {
        assert_eq!(friendly_round_up(d("1243.50")), d("1300"));
        assert_eq!(friendly_round_up(d("1200")), d("1200"));
        assert_eq!(friendly_round_up(d("0")), d("0"));
        assert_eq!(suggest(d("2900"), 2, None), d("1500"));
        assert_eq!(suggest(d("2900"), 0, None), d("0"));
        assert_eq!(suggest(d("-50"), 3, None), d("0"));
    }

    #[test]
    fn scales_monthly_budgets_to_the_period() {
        let month = BudgetPeriodConfig {
            unit: PeriodUnit::Month,
            count: 1,
            anchor: date(2026, 1, 25),
            respect_red_days: false,
        };
        let two_weeks = BudgetPeriodConfig {
            unit: PeriodUnit::Day,
            count: 14,
            anchor: date(2026, 1, 1),
            respect_red_days: false,
        };
        let quarter = BudgetPeriodConfig {
            unit: PeriodUnit::Month,
            count: 3,
            anchor: date(2026, 1, 1),
            respect_red_days: false,
        };
        assert_eq!(period_budget(d("3000"), None), d("3000"));
        assert_eq!(period_budget(d("3000"), Some(&month)), d("3000"));
        assert_eq!(period_budget(d("3000"), Some(&quarter)), d("9000"));
        assert_eq!(period_budget(d("3000"), Some(&two_weeks)), d("1400"));
        // Suggestions are stored monthly too: 1450 per 2-week period → 3200/month.
        assert_eq!(suggest(d("2900"), 2, Some(&two_weeks)), d("3200"));
    }
}
