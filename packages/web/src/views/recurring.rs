//! Recurring charges: subscriptions and other bills that come back at a
//! steady pace, found automatically from the purchases.

use api::get_recurring_charges;
use api::models::{Cadence, RecurringCharge};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_date_lang, fmt_kr, use_lang, CategoryBadge, Lang, PageHeader, Panel, Tone};

pub(crate) fn cadence_label(l: Lang, c: Cadence) -> &'static str {
    match c {
        Cadence::Weekly => l.t("Every week", "Varje vecka"),
        Cadence::Monthly => l.t("Every month", "Varje månad"),
        Cadence::Quarterly => l.t("Every quarter", "Varje kvartal"),
        Cadence::Yearly => l.t("Every year", "Varje år"),
    }
}

#[component]
pub fn Recurring() -> Element {
    let l = use_lang();
    let charges = use_resource(get_recurring_charges);

    let body = match charges() {
        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
        Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
        Some(Ok(all)) => {
            let (active, stopped): (Vec<RecurringCharge>, Vec<RecurringCharge>) =
                all.into_iter().partition(|c| c.active);
            let monthly: Decimal = active.iter().map(|c| c.monthly_cost).sum();
            let yearly = monthly * Decimal::from(12);
            let increases = active
                .iter()
                .filter(|c| c.price_change.is_some_and(|p| p > Decimal::ZERO))
                .count();
            rsx! {
                section { class: "budget-hero recurring-hero",
                    div { class: "budget-hero__text",
                        p { class: "budget-hero__label", {l.t("Recurring costs", "Återkommande kostnader")} }
                        p { class: "budget-hero__amount", "{fmt_kr(monthly)}" }
                        p { class: "budget-hero__scope", {l.t("a month, on average", "i månaden, i snitt")} }
                        ul { class: "budget-hero__facts",
                            li { {l.s(format!("{} a year", fmt_kr(yearly)), format!("{} om året", fmt_kr(yearly)))} }
                            li {
                                {l.s(
                                    format!("{} active", active.len()),
                                    format!("{} aktiva", active.len()),
                                )}
                            }
                            if increases > 0 {
                                li { class: "recurring-hero__warn",
                                    {l.s(
                                        format!("{increases} went up in price"),
                                        format!("{increases} har blivit dyrare"),
                                    )}
                                }
                            }
                        }
                    }
                }

                Panel { title: l.t("Active", "Aktiva"), icon: "calendar", tone: Tone::Ice,
                    if active.is_empty() {
                        p { class: "empty-state",
                            {l.t(
                                "Nothing found yet. Charges show up here once they've come back a few times for about the same amount.",
                                "Inget hittat än. Dragningar dyker upp här när de kommit tillbaka några gånger med ungefär samma belopp.",
                            )}
                        }
                    } else {
                        ul { class: "recurring-list",
                            for c in active {
                                RecurringRow { key: "{c.name}{c.last_date}", charge: c }
                            }
                        }
                    }
                }

                if !stopped.is_empty() {
                    details { class: "recurring-stopped",
                        summary {
                            {l.s(
                                format!("Possibly stopped ({})", stopped.len()),
                                format!("Kanske avslutade ({})", stopped.len()),
                            )}
                        }
                        p { class: "field-hint",
                            {l.t(
                                "These used to come back regularly but are well past their next expected date.",
                                "De här brukade komma regelbundet men är långt efter nästa väntade datum.",
                            )}
                        }
                        ul { class: "recurring-list",
                            for c in stopped {
                                RecurringRow { key: "{c.name}{c.last_date}", charge: c }
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "view recurring-view",
            PageHeader {
                eyebrow: l.t("Found in your purchases", "Hittat bland era köp"),
                title: l.t("Recurring", "Återkommande"),
                subtitle: l.t(
                    "Subscriptions and bills that come back at a steady pace. Spot the ones you no longer use, and price increases.",
                    "Prenumerationer och räkningar som kommer regelbundet. Hitta dem ni inte längre använder, och prishöjningar.",
                ),
            }
            {body}
        }
    }
}

#[component]
fn RecurringRow(charge: RecurringCharge) -> Element {
    let l = use_lang();
    let c = charge;
    let next = fmt_date_lang(Some(c.next_expected), l);
    let last = fmt_date_lang(Some(c.last_date), l);
    rsx! {
        li { class: "recurring-list__row",
            div { class: "recurring-list__main",
                p { class: "recurring-list__name", "{c.name}" }
                p { class: "recurring-list__meta",
                    span { "{cadence_label(l, c.cadence)}" }
                    " · "
                    if c.active {
                        span { {l.s(format!("next around {next}"), format!("nästa runt {next}"))} }
                    } else {
                        span { {l.s(format!("last {last}"), format!("senast {last}"))} }
                    }
                    if let Some(cat) = c.category.clone() {
                        " · "
                        CategoryBadge { category: cat }
                    }
                }
            }
            div { class: "recurring-list__amounts",
                p { class: "recurring-list__amount", "{fmt_kr(c.last_amount)}" }
                if c.cadence != Cadence::Monthly {
                    p { class: "recurring-list__monthly",
                        {l.s(
                            format!("≈ {} / month", fmt_kr(c.monthly_cost)),
                            format!("≈ {} / mån", fmt_kr(c.monthly_cost)),
                        )}
                    }
                }
                if let Some(change) = c.price_change {
                    span {
                        class: if change > Decimal::ZERO { "price-badge price-badge--up" } else { "price-badge price-badge--down" },
                        if change > Decimal::ZERO {
                            {l.s(format!("+{} more", fmt_kr(change)), format!("+{} dyrare", fmt_kr(change)))}
                        } else {
                            {l.s(format!("{} cheaper", fmt_kr(change.abs())), format!("{} billigare", fmt_kr(change.abs())))}
                        }
                    }
                }
            }
        }
    }
}
