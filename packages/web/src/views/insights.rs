//! Home-page spending insights: ways to save, category deep dive, common
//! places, repeated spending and the purchase calendar.

use api::models::{
    BudgetKind, BudgetOverview, CategoryInsight, MerchantSpend, RecurringCharge, RepeatedSpend,
    SavingsGoal,
};
use api::{get_recurring_charges, list_goals};
use chrono::NaiveDate;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::budget::monthly_needed;
use ui::{fmt_kr, use_lang, Icon, Lang, Panel, Tone};

use crate::views::calendar::PurchaseCalendar;
use crate::Route;

fn percent(part: Decimal, whole: Decimal) -> f64 {
    if whole <= Decimal::ZERO {
        return 0.0;
    }
    (part / whole * Decimal::ONE_HUNDRED)
        .round_dp(1)
        .to_string()
        .parse()
        .unwrap_or(0.0)
}

fn category_label(l: Lang, cat: &CategoryInsight) -> String {
    if cat.category_id.is_some() {
        cat.name.clone()
    } else {
        l.t("Unsorted", "Osorterat").to_string()
    }
}

fn category_key(cat: &CategoryInsight) -> String {
    cat.category_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "unsorted".to_string())
}

// ---------------------------------------------------------------------------
// Section wrapper
// ---------------------------------------------------------------------------

/// The whole spending-patterns part of the home page. Renders nothing on a
/// fresh household with no purchases in any recent period.
#[component]
pub fn SpendingInsightsSection(overview: BudgetOverview) -> Element {
    let insights = overview.insights.clone();
    if insights.purchase_count == 0 && insights.repeated_spends.is_empty() {
        return rsx! {};
    }
    rsx! {
        WaysToSavePanel { overview: overview.clone() }
        div { class: "insights-grid",
            CategoryInsightsPanel { insights: insights.clone() }
            CommonSpendsPanel { spends: insights.common_spends.clone() }
        }
        div { class: "insights-split",
            RepeatedSpendsPanel {
                repeated: insights.repeated_spends.clone(),
                lookback_start: insights.lookback_start,
                lookback_periods: insights.lookback_periods,
            }
            PurchaseCalendar {
                period_start: insights.period_start,
                period_end: insights.period_end,
                today: overview.today,
                days: insights.calendar.clone(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Ways to save
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TipLink {
    Goals,
    Recurring,
    Trends,
}

impl TipLink {
    fn route(self) -> Route {
        match self {
            TipLink::Goals => Route::Goals {},
            TipLink::Recurring => Route::Recurring {},
            TipLink::Trends => Route::Analytics {},
        }
    }

    fn label(self, l: Lang) -> &'static str {
        match self {
            TipLink::Goals => l.t("Savings goals", "Sparmål"),
            TipLink::Recurring => l.t("Recurring", "Återkommande"),
            TipLink::Trends => l.t("See trends", "Se trender"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Tip {
    icon: &'static str,
    tone: Tone,
    title: String,
    body: String,
    link: Option<TipLink>,
}

#[component]
fn WaysToSavePanel(overview: BudgetOverview) -> Element {
    let l = use_lang();
    let goals = use_resource(list_goals);
    let recurring = use_resource(get_recurring_charges);
    let goals = goals().and_then(|r| r.ok()).unwrap_or_default();
    let recurring = recurring().and_then(|r| r.ok()).unwrap_or_default();
    let tips = build_tips(l, &overview, &goals, &recurring, overview.today);
    if tips.is_empty() {
        return rsx! {};
    }
    rsx! {
        Panel {
            title: l.t("Ways to save", "Sätt att spara"),
            icon: "bulb",
            tone: Tone::Butter,
            class: "tips-panel",
            p { class: "insights-hint",
                {l.t(
                    "Based on this period's spending, your recent patterns and your savings goals.",
                    "Utifrån periodens köp, era senaste mönster och era sparmål.",
                )}
            }
            div { class: "tips-grid",
                for tip in tips {
                    article { key: "{tip.title}", class: "tip-card",
                        span { class: "tile {tip.tone.class()}", Icon { name: "{tip.icon}" } }
                        div { class: "tip-card__text",
                            h3 { "{tip.title}" }
                            p { "{tip.body}" }
                            if let Some(link) = tip.link {
                                Link { to: link.route(), class: "btn-text tip-card__link", {link.label(l)} }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn build_tips(
    l: Lang,
    overview: &BudgetOverview,
    goals: &[SavingsGoal],
    recurring: &[RecurringCharge],
    today: NaiveDate,
) -> Vec<Tip> {
    let insights = &overview.insights;
    let mut tips = Vec::new();

    // 1. An envelope that is already over budget.
    let mut over_budget: Vec<&api::models::Envelope> = overview
        .envelopes
        .iter()
        .filter(|e| {
            e.kind.is_spending()
                && e.budget.is_some()
                && e.spent > e.available()
                && e.spent > Decimal::ZERO
        })
        .collect();
    over_budget.sort_by_key(|e| std::cmp::Reverse(e.spent - e.available()));
    if let Some(e) = over_budget.first() {
        let over = e.spent - e.available();
        tips.push(Tip {
            icon: "trending-down",
            tone: Tone::Pink,
            title: l.s(
                format!("{} is over budget", e.name),
                format!("{} är över budget", e.name),
            ),
            body: l.s(
                format!(
                    "{} over this period. Trimming that much next period gets it back in line.",
                    fmt_kr(over)
                ),
                format!(
                    "{} över den här perioden. Drar ni in lika mycket nästa period är ni i fas igen.",
                    fmt_kr(over)
                ),
            ),
            link: None,
        });
    }

    // 2. Savings goals: how much they need vs what this period puts aside.
    let goal_need: Decimal = goals
        .iter()
        .filter_map(|g| {
            let remaining = g.target_amount - g.saved;
            if remaining <= Decimal::ZERO {
                None
            } else {
                monthly_needed(remaining, today, g.target_date)
            }
        })
        .sum();
    let savings_actual: Decimal = overview
        .envelopes
        .iter()
        .filter(|e| e.kind == BudgetKind::Savings)
        .map(|e| e.spent)
        .sum();
    if goal_need > Decimal::ZERO {
        if savings_actual < goal_need {
            let gap = goal_need - savings_actual;
            tips.push(Tip {
                icon: "heart",
                tone: Tone::Butter,
                title: l.t("Your goals need a boost", "Målen behöver en extra knuff").to_string(),
                body: l.s(
                    format!(
                        "Your savings goals need about {} a month. This period you put aside {}. Finding {} more a month closes the gap.",
                        fmt_kr(goal_need),
                        fmt_kr(savings_actual),
                        fmt_kr(gap)
                    ),
                    format!(
                        "Sparmålen behöver ungefär {} i månaden. Den här perioden lade ni undan {}. Hittar ni {} mer i månaden täcks gapet.",
                        fmt_kr(goal_need),
                        fmt_kr(savings_actual),
                        fmt_kr(gap)
                    ),
                ),
                link: Some(TipLink::Goals),
            });
        } else {
            tips.push(Tip {
                icon: "heart",
                tone: Tone::Green,
                title: l
                    .t("You're on track for your goals", "Ni ligger i fas för målen")
                    .to_string(),
                body: l.s(
                    format!(
                        "Putting aside {} this period covers the {} a month your goals need.",
                        fmt_kr(savings_actual),
                        fmt_kr(goal_need)
                    ),
                    format!(
                        "Att lägga undan {} den här perioden täcker de {} i månaden som målen behöver.",
                        fmt_kr(savings_actual),
                        fmt_kr(goal_need)
                    ),
                ),
                link: Some(TipLink::Goals),
            });
        }
    }

    // 3. The category that grew the most, else the biggest category.
    let biggest_increase = insights
        .categories
        .iter()
        .filter(|c| c.previous_spent > Decimal::ZERO && c.spent > c.previous_spent)
        .max_by(|a, b| (a.spent - a.previous_spent).cmp(&(b.spent - b.previous_spent)));
    if let Some(cat) = biggest_increase {
        let delta = cat.spent - cat.previous_spent;
        let pct = percent(delta, cat.previous_spent);
        tips.push(Tip {
            icon: "trending-up",
            tone: Tone::Pink,
            title: l.s(
                format!("{} is up {:.0}%", category_label(l, cat), pct),
                format!("{} har ökat {:.0}%", category_label(l, cat), pct),
            ),
            body: l.s(
                format!(
                    "{} more than the previous period ({} now). Worth a look before it becomes a habit.",
                    fmt_kr(delta),
                    fmt_kr(cat.spent)
                ),
                format!(
                    "{} mer än förra perioden ({} nu). Värt en titt innan det blir en vana.",
                    fmt_kr(delta),
                    fmt_kr(cat.spent)
                ),
            ),
            link: Some(TipLink::Trends),
        });
    } else if let Some(cat) = insights
        .categories
        .first()
        .filter(|c| c.spent > Decimal::ZERO)
    {
        let pct = percent(cat.spent, insights.total_spent);
        let trim = (cat.spent / Decimal::from(10)).round();
        tips.push(Tip {
            icon: "pie",
            tone: Tone::Ice,
            title: l.s(
                format!("{} is your biggest category", category_label(l, cat)),
                format!("{} är er största kategori", category_label(l, cat)),
            ),
            body: l.s(
                format!(
                    "{} this period, {}% of spending. Trimming 10% frees about {}.",
                    fmt_kr(cat.spent),
                    pct,
                    fmt_kr(trim)
                ),
                format!(
                    "{} den här perioden, {}% av köpen. 10% mindre frigör ungefär {}.",
                    fmt_kr(cat.spent),
                    pct,
                    fmt_kr(trim)
                ),
            ),
            link: Some(TipLink::Trends),
        });
    }

    // 4. The most frequent repeated place.
    if let Some(rep) = insights.repeated_spends.first() {
        tips.push(Tip {
            icon: "repeat",
            tone: Tone::Lilac,
            title: l.s(
                format!("Cut back at {}", rep.name),
                format!("Dra ner på {}", rep.name),
            ),
            body: l.s(
                format!(
                    "{} purchases over the last {} periods, {} in total ({} each). Every skipped purchase saves about that much.",
                    rep.purchases,
                    insights.lookback_periods,
                    fmt_kr(rep.total),
                    fmt_kr(rep.average)
                ),
                format!(
                    "{} köp de senaste {} perioderna, {} totalt ({} styck). Varje hoppat köp sparar ungefär lika mycket.",
                    rep.purchases,
                    insights.lookback_periods,
                    fmt_kr(rep.total),
                    fmt_kr(rep.average)
                ),
            ),
            link: Some(TipLink::Trends),
        });
    }

    // 5. Recurring charges and price increases.
    let active: Vec<&RecurringCharge> = recurring.iter().filter(|c| c.active).collect();
    if !active.is_empty() {
        let monthly: Decimal = active.iter().map(|c| c.monthly_cost).sum();
        let increases = active
            .iter()
            .filter(|c| c.price_change.is_some_and(|p| p > Decimal::ZERO))
            .count();
        tips.push(Tip {
            icon: "calendar",
            tone: Tone::Lilac,
            title: l.s(
                format!("Recurring charges: {} a month", fmt_kr(monthly)),
                format!("Återkommande kostnader: {} i månaden", fmt_kr(monthly)),
            ),
            body: if increases > 0 {
                l.s(
                    format!(
                        "{} active charges, {} went up in price. Cancel anything you no longer use.",
                        active.len(),
                        increases
                    ),
                    format!(
                        "{} aktiva dragningar, {} har blivit dyrare. Säg upp sådant ni inte längre använder.",
                        active.len(),
                        increases
                    ),
                )
            } else {
                l.s(
                    format!(
                        "{} active charges. Cancel anything you no longer use.",
                        active.len()
                    ),
                    format!(
                        "{} aktiva dragningar. Säg upp sådant ni inte längre använder.",
                        active.len()
                    ),
                )
            },
            link: Some(TipLink::Recurring),
        });
    }

    tips.truncate(5);
    tips
}

// ---------------------------------------------------------------------------
// Category deep dive
// ---------------------------------------------------------------------------

#[component]
fn CategoryInsightsPanel(insights: api::models::SpendingInsights) -> Element {
    let l = use_lang();
    rsx! {
        Panel {
            title: l.t("Where the money went", "Vart pengarna gick"),
            icon: "pie",
            tone: Tone::Pink,
            class: "insights-categories",
            if insights.categories.is_empty() {
                p { class: "empty-state",
                    {l.t("No purchases in this period.", "Inga köp den här perioden.")}
                }
            } else {
                p { class: "insights-hint",
                    {l.s(
                        format!(
                            "{} across {} purchases this period, split by category.",
                            fmt_kr(insights.total_spent),
                            insights.purchase_count
                        ),
                        format!(
                            "{} fördelat på {} köp den här perioden, per kategori.",
                            fmt_kr(insights.total_spent),
                            insights.purchase_count
                        ),
                    )}
                }
                div { class: "cat-insight-list",
                    for cat in insights.categories.iter() {
                        {
                            let label = category_label(l, cat);
                            let pct = percent(cat.spent, insights.total_spent);
                            let key = category_key(cat);
                            let delta = cat.spent - cat.previous_spent;
                            let trend = (cat.previous_spent > Decimal::ZERO).then(|| {
                                let change = percent(delta.abs(), cat.previous_spent);
                                if delta > Decimal::ZERO {
                                    (format!("↑ {change:.0}%"), l.t("vs previous period", "mot förra perioden"), true)
                                } else if delta < Decimal::ZERO {
                                    (format!("↓ {change:.0}%"), l.t("vs previous period", "mot förra perioden"), false)
                                } else {
                                    ("=".to_string(), l.t("same as previous period", "samma som förra perioden"), true)
                                }
                            });
                            rsx! {
                                div { key: "{key}", class: "cat-insight",
                                    div { class: "cat-insight__row",
                                        span { class: "cat-insight__name",
                                            span { class: "envelope__dot", style: "background: {cat.color};" }
                                            "{label}"
                                        }
                                        span { class: "cat-insight__count",
                                            {l.s(
                                                format!("{} purchases", cat.purchases),
                                                format!("{} köp", cat.purchases),
                                            )}
                                        }
                                        span { class: "cat-insight__amount", "{fmt_kr(cat.spent)}" }
                                        span { class: "cat-insight__pct", "{pct:.1}%" }
                                    }
                                    div { class: "cat-insight__track",
                                        div {
                                            class: "cat-insight__fill",
                                            style: "width: {pct:.1}%; background: {cat.color};",
                                        }
                                    }
                                    if let Some((change, note, good)) = trend {
                                        span {
                                            class: if good { "cat-insight__trend" } else { "cat-insight__trend cat-insight__trend--up" },
                                            "{change} {note}"
                                        }
                                    }
                                    if !cat.subcategories.is_empty() {
                                        div { class: "cat-insight__subs",
                                            for sub in cat.subcategories.iter() {
                                                {
                                                    let sub_pct = percent(sub.spent, insights.total_spent);
                                                    rsx! {
                                                        div { key: "{sub.category_id}", class: "cat-insight__sub",
                                                            span { class: "cat-insight__sub-name",
                                                                span { class: "envelope__dot", style: "background: {sub.color};" }
                                                                "{sub.name}"
                                                            }
                                                            span { class: "cat-insight__count",
                                                                {l.s(format!("{} purchases", sub.purchases), format!("{} köp", sub.purchases))}
                                                            }
                                                            span { class: "cat-insight__amount", "{fmt_kr(sub.spent)}" }
                                                            span { class: "cat-insight__pct", "{sub_pct:.1}%" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Common places
// ---------------------------------------------------------------------------

#[component]
fn CommonSpendsPanel(spends: Vec<MerchantSpend>) -> Element {
    let l = use_lang();
    rsx! {
        Panel {
            title: l.t("Common places", "Vanligaste ställena"),
            icon: "tag",
            tone: Tone::Ice,
            class: "insights-common",
            if spends.is_empty() {
                p { class: "empty-state",
                    {l.t("No purchases in this period.", "Inga köp den här perioden.")}
                }
            } else {
                p { class: "insights-hint",
                    {l.t(
                        "Where the most money went this period, grouped by description.",
                        "Där mest pengar gick den här perioden, grupperat per beskrivning.",
                    )}
                }
                ul { class: "common-list",
                    for m in spends.iter() {
                        {
                            let key = format!("{}|{}", m.name, m.last_date);
                            rsx! {
                                li { key: "{key}", class: "common-list__row",
                                    div { class: "common-list__main",
                                        p { class: "common-list__name", "{m.name}" }
                                        p { class: "common-list__meta",
                                            if let Some(name) = m.category_name.as_ref() {
                                                if let Some(color) = m.category_color.as_ref() {
                                                    span { class: "envelope__dot", style: "background: {color};" }
                                                }
                                                "{name}"
                                                " · "
                                            }
                                            {l.s(
                                                format!("{} purchases · avg {}", m.purchases, fmt_kr(m.average)),
                                                format!("{} köp · snitt {}", m.purchases, fmt_kr(m.average)),
                                            )}
                                        }
                                    }
                                    span { class: "common-list__total", "{fmt_kr(m.total)}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Repeated spending
// ---------------------------------------------------------------------------

#[component]
fn RepeatedSpendsPanel(
    repeated: Vec<RepeatedSpend>,
    lookback_start: NaiveDate,
    lookback_periods: i32,
) -> Element {
    let l = use_lang();
    rsx! {
        Panel {
            title: l.t("Repeated spending", "Återkommande köp"),
            icon: "repeat",
            tone: Tone::Lilac,
            class: "insights-repeated",
            actions: rsx! {
                Link { to: Route::Recurring {}, class: "btn-text",
                    {l.t("Subscriptions", "Prenumerationer")}
                }
            },
            if repeated.is_empty() {
                p { class: "empty-state",
                    {l.t(
                        "Nothing repeats yet. Places you visit more than once show up here.",
                        "Inget upprepas än. Ställen ni besöker mer än en gång dyker upp här.",
                    )}
                }
            } else {
                p { class: "insights-hint",
                    {l.s(
                        format!(
                            "Grouped by description over the last {} budget periods (since {}).",
                            lookback_periods, lookback_start
                        ),
                        format!(
                            "Grupperat per beskrivning över de senaste {} budgetperioderna (sedan {}).",
                            lookback_periods, lookback_start
                        ),
                    )}
                }
                ul { class: "repeat-list",
                    for r in repeated.iter() {
                        {
                            let key = format!("{}|{}", r.name, r.last_date);
                            rsx! {
                                li { key: "{key}", class: "repeat-list__row",
                                    div { class: "repeat-list__main",
                                        p { class: "repeat-list__name", "{r.name}" }
                                        p { class: "repeat-list__meta",
                                            if let Some(name) = r.category_name.as_ref() {
                                                if let Some(color) = r.category_color.as_ref() {
                                                    span { class: "envelope__dot", style: "background: {color};" }
                                                }
                                                "{name}"
                                                " · "
                                            }
                                            {l.s(
                                                format!("{} purchases · avg {}", r.purchases, fmt_kr(r.average)),
                                                format!("{} köp · snitt {}", r.purchases, fmt_kr(r.average)),
                                            )}
                                        }
                                    }
                                    div { class: "repeat-list__amounts",
                                        p { class: "repeat-list__total", "{fmt_kr(r.total)}" }
                                        p { class: "repeat-list__per",
                                            {l.s(
                                                format!("≈ {} per period", fmt_kr(r.per_period)),
                                                format!("≈ {} per period", fmt_kr(r.per_period)),
                                            )}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn percent_handles_zero_and_rounds() {
        assert_eq!(percent(d("200"), d("1000")), 20.0);
        assert_eq!(percent(d("1"), d("0")), 0.0);
        assert_eq!(percent(d("1"), d("3")), 33.3);
    }
}
