//! The Overview page (home): starts with what's left to spend on variable
//! categories, then upcoming payments, insights, calendar and goals in a
//! stable vertical column of cards.

use std::collections::HashSet;

use api::get_budget_overview;
use api::models::{BudgetKind, BudgetOverview};
use api::set_overview_categories;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_kr, use_lang, Icon, PageHeader, Panel, Tone};
use uuid::Uuid;

use crate::Route;

#[component]
pub fn Overview() -> Element {
    let l = use_lang();
    let mut overview = use_server_future(move || get_budget_overview(0))?;
    let on_saved = move |_| overview.restart();

    match overview() {
        None => rsx! {
            div { class: "view overview-view",
                PageHeader {
                    title: l.t("Overview", "Översikt"),
                    subtitle: l.t("Loading…", "Laddar…"),
                }
            }
        },
        Some(Err(e)) => rsx! {
            div { class: "view overview-view",
                PageHeader { title: l.t("Overview", "Översikt") }
                p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
            }
        },
        Some(Ok(overview)) => rsx! { OverviewContent { overview, on_saved } },
    }
}

#[component]
fn OverviewContent(overview: BudgetOverview, on_saved: EventHandler<()>) -> Element {
    let l = use_lang();
    let period = super::budget::period_label(l, overview.period_start, overview.period_end);
    let has_budget = overview.envelopes.iter().any(|e| e.budget.is_some());
    let insights = overview.insights.clone();

    rsx! {
        div { class: "view overview-view",
            PageHeader {
                eyebrow: period,
                title: l.t("Overview", "Översikt"),
                subtitle: l.t(
                    "Start with what you have left to spend on everyday costs, then what's coming up.",
                    "Börja med hur mycket ni har kvar till rörliga kostnader, sedan vad som är på gång.",
                ),
                Link { to: Route::Budget {}, class: "btn-ghost btn-ghost--sm",
                    Icon { name: "wallet" }
                    {l.t("Open budget", "Öppna budgeten")}
                }
            }

            if has_budget {
                super::budget::BudgetHero { overview: overview.clone() }
                SpendableCategories { overview: overview.clone(), on_saved }
            }

            if overview.unsorted_count > 0 {
                super::budget::UnsortedNudge { count: overview.unsorted_count }
            }
            if overview.outlay_balance.abs() >= Decimal::ONE {
                super::budget::OutlayCard { balance: overview.outlay_balance }
            }

            div { class: "overview-masonry",
                super::checkup::CheckupNudge {}
                super::upcoming::UpcomingPaymentsPanel {}
                super::budget::BudgetOverviewPanel { envelopes: overview.envelopes.clone() }
                super::insights::WaysToSavePanel { overview: overview.clone() }
                super::calendar::PurchaseCalendar {
                    period_start: insights.period_start,
                    period_end: insights.period_end,
                    today: overview.today,
                    days: insights.calendar.clone(),
                }
                super::insights::RepeatedSpendsPanel {
                    repeated: insights.repeated_spends.clone(),
                    lookback_start: insights.lookback_start,
                    lookback_periods: insights.lookback_periods,
                }
                if !insights.common_spends.is_empty() {
                    details { class: "home-more",
                        summary { class: "home-more__summary",
                            span { class: "home-more__title",
                                Icon { name: "tag" }
                                {l.t("More: common places", "Mer: vanligaste ställen")}
                            }
                            span { class: "home-more__hint",
                                {l.t(
                                    "Where the most money went this period",
                                    "Där mest pengar gick den här perioden",
                                )}
                            }
                            span { class: "home-more__chevron", Icon { name: "chevron-right" } }
                        }
                        div { class: "home-more__body",
                            super::insights::CommonSpendsPanel { spends: insights.common_spends.clone() }
                        }
                    }
                }
                super::goals::GoalsSummary {}
                super::streaks::StreaksSummary {}
            }
        }
    }
}

fn signed_kr(d: Decimal) -> String {
    if d < Decimal::ZERO {
        format!("\u{2212}{}", fmt_kr(d.abs()))
    } else {
        fmt_kr(d)
    }
}

fn default_selected(overview: &BudgetOverview) -> Vec<Uuid> {
    overview
        .envelopes
        .iter()
        .filter(|e| {
            e.kind == BudgetKind::Variable && (e.budget.is_some() || e.spent > Decimal::ZERO)
        })
        .map(|e| e.category_id)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
struct SpendCat {
    id: Uuid,
    name: String,
    color: String,
    parent: Option<String>,
    budget: Option<Decimal>,
    spent: Decimal,
}

impl SpendCat {
    fn remaining(&self) -> Decimal {
        self.budget.unwrap_or_default() - self.spent
    }
}

fn selected_rows(overview: &BudgetOverview, ids: &[Uuid]) -> Vec<SpendCat> {
    let mut rows = Vec::new();
    for id in ids {
        if let Some(e) = overview.envelopes.iter().find(|e| e.category_id == *id) {
            rows.push(SpendCat {
                id: e.category_id,
                name: e.name.clone(),
                color: e.color.clone(),
                parent: None,
                budget: e.budget.map(|_| e.available()),
                spent: e.spent,
            });
        } else if let Some((parent, sub)) = overview.envelopes.iter().find_map(|e| {
            e.subcategories
                .iter()
                .find(|s| s.category_id == *id)
                .map(|s| (e, s))
        }) {
            rows.push(SpendCat {
                id: sub.category_id,
                name: sub.name.clone(),
                color: sub.color.clone(),
                parent: Some(parent.name.clone()),
                budget: sub.budget,
                spent: sub.spent,
            });
        }
    }
    rows
}

#[component]
fn SpendableCategories(overview: BudgetOverview, on_saved: EventHandler<()>) -> Element {
    let l = use_lang();
    let selected_ids: Vec<Uuid> = overview
        .overview_category_ids
        .clone()
        .unwrap_or_else(|| default_selected(&overview));
    let rows = selected_rows(&overview, &selected_ids);

    let mut picker_open = use_signal(|| false);
    let mut draft: Signal<HashSet<Uuid>> = use_signal(|| selected_ids.iter().copied().collect());
    let mut saving = use_signal(|| false);
    let mut error: Signal<Option<String>> = use_signal(|| None);

    let all_spending_ids: Vec<Uuid> = overview
        .envelopes
        .iter()
        .filter(|e| e.kind.is_spending())
        .flat_map(|e| {
            std::iter::once(e.category_id).chain(e.subcategories.iter().map(|s| s.category_id))
        })
        .collect();

    let save_picker = {
        let all_spending_ids = all_spending_ids.clone();
        move |_| {
            let _ = &all_spending_ids;
            let ids: Vec<Uuid> = draft.read().iter().copied().collect();
            saving.set(true);
            error.set(None);
            spawn(async move {
                match set_overview_categories(ids).await {
                    Ok(()) => {
                        picker_open.set(false);
                        on_saved.call(());
                    }
                    Err(e) => error.set(Some(e.to_string())),
                }
                saving.set(false);
            });
        }
    };

    rsx! {
        Panel {
            title: l.t("Left to spend by category", "Kvar att spendera per kategori"),
            icon: "wallet",
            tone: Tone::Green,
            class: "overview-spendable",
            actions: rsx! {
                button {
                    class: "btn-text",
                    onclick: move |_| picker_open.set(!picker_open()),
                    if picker_open() {
                        {l.t("Close", "Stäng")}
                    } else {
                        {l.t("Choose categories", "Välj kategorier")}
                    }
                }
            },

            if picker_open() {
                div { class: "spend-picker",
                    p { class: "insights-hint",
                        {l.t(
                            "Pick the categories you want to see when you're out shopping. You can mix main categories and subcategories.",
                            "Välj kategorierna ni vill se när ni är ute och handlar. Ni kan blanda huvudkategorier och underkategorier.",
                        )}
                    }
                    div { class: "spend-picker__actions",
                        button {
                            class: "btn-text",
                            onclick: move |_| {
                                draft.set(all_spending_ids.iter().copied().collect());
                            },
                            {l.t("Select all", "Välj alla")}
                        }
                        button {
                            class: "btn-text",
                            onclick: move |_| { draft.write().clear(); },
                            {l.t("Clear", "Rensa")}
                        }
                    }
                    div { class: "spend-picker__list",
                        for e in overview.envelopes.iter().filter(|e| e.kind.is_spending()) {
                            {
                                let eid = e.category_id;
                                let checked = draft.read().contains(&eid);
                                rsx! {
                                    label { key: "{eid}", class: "checkbox-row checkbox-row--sm spend-picker__row",
                                        input {
                                            r#type: "checkbox",
                                            checked,
                                            oninput: move |ev| {
                                                if ev.checked() {
                                                    draft.write().insert(eid);
                                                } else {
                                                    draft.write().remove(&eid);
                                                }
                                            },
                                        }
                                        span { class: "envelope__dot", style: "background: {e.color};" }
                                        span { class: "spend-picker__name", "{e.name}" }
                                    }
                                }
                            }
                            for sub in e.subcategories.iter() {
                                {
                                    let sid = sub.category_id;
                                    let checked = draft.read().contains(&sid);
                                    rsx! {
                                        label { key: "{sid}", class: "checkbox-row checkbox-row--sm spend-picker__row spend-picker__row--sub",
                                            input {
                                                r#type: "checkbox",
                                                checked,
                                                oninput: move |ev| {
                                                    if ev.checked() {
                                                        draft.write().insert(sid);
                                                    } else {
                                                        draft.write().remove(&sid);
                                                    }
                                                },
                                            }
                                            span { class: "envelope__dot", style: "background: {sub.color};" }
                                            span { class: "spend-picker__name", "{sub.name}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(err) = error() {
                        p { class: "form-error", "{err}" }
                    }
                    div { class: "btn-actions",
                        button { class: "btn-primary btn-primary--sm", disabled: saving(), onclick: save_picker,
                            if saving() {
                                {l.t("Saving…", "Sparar…")}
                            } else {
                                {l.t("Save categories", "Spara kategorier")}
                            }
                        }
                    }
                }
            }

            if rows.is_empty() {
                p { class: "empty-state",
                    {l.t(
                        "No categories selected yet. Choose the ones you want to keep an eye on.",
                        "Inga kategorier valda än. Välj de ni vill hålla koll på.",
                    )}
                }
            } else {
                div { class: "spend-cats",
                    for row in rows {
                        {
                            let remaining = row.remaining();
                            let over = remaining < Decimal::ZERO;
                            let pct = row
                                .budget
                                .filter(|b| *b > Decimal::ZERO)
                                .map(|b| (row.spent / b * Decimal::ONE_HUNDRED).clamp(Decimal::ZERO, Decimal::ONE_HUNDRED).to_string().parse::<f64>().unwrap_or(0.0))
                                .unwrap_or(0.0);
                            rsx! {
                                article { key: "{row.id}", class: if over { "spend-cat spend-cat--over" } else { "spend-cat" },
                                    div { class: "spend-cat__head",
                                        span { class: "spend-cat__name",
                                            span { class: "envelope__dot", style: "background: {row.color};" }
                                            "{row.name}"
                                            if let Some(parent) = row.parent.as_ref() {
                                                small { "{parent}" }
                                            }
                                        }
                                        span { class: if over { "spend-cat__remaining spend-cat__remaining--over" } else { "spend-cat__remaining" },
                                            "{signed_kr(remaining)}"
                                        }
                                    }
                                    div { class: "budget-meter budget-meter--sm",
                                        div {
                                            class: if over { "budget-meter__fill spend-cat__fill--over" } else { "budget-meter__fill" },
                                            style: "width: {pct:.1}%;",
                                        }
                                    }
                                    p { class: "spend-cat__meta",
                                        if let Some(budget) = row.budget {
                                            {l.s(
                                                format!("{} spent of {}", fmt_kr(row.spent), fmt_kr(budget)),
                                                format!("{} spenderat av {}", fmt_kr(row.spent), fmt_kr(budget)),
                                            )}
                                        } else {
                                            {l.s(
                                                format!("{} spent · no budget set", fmt_kr(row.spent)),
                                                format!("{} spenderat · ingen budget satt", fmt_kr(row.spent)),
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
