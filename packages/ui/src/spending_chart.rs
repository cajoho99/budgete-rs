use api::SpendingOverTime;
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;

use crate::{fmt_amount, use_lang};

/// An interactive series of income and expense bars, or net bars around zero.
#[component]
pub fn SpendingChart(
    periods: Vec<SpendingOverTime>,
    daily: bool,
    #[props(default)] net: bool,
) -> Element {
    let l = use_lang();
    let mut selected = use_signal(|| None::<NaiveDate>);
    let max = periods
        .iter()
        .map(|p| {
            if net {
                (p.income - p.expenses).abs()
            } else {
                p.income.max(p.expenses)
            }
        })
        .max()
        .unwrap_or_default()
        .max(Decimal::ONE);
    let selected_date = selected();
    let active = periods
        .iter()
        .find(|p| Some(p.period_start) == selected_date)
        .or_else(|| {
            periods
                .iter()
                .rfind(|p| !p.expenses.is_zero() || !p.income.is_zero())
        });

    let percent = |value: Decimal| ((value.abs() / max) * Decimal::ONE_HUNDRED).round_dp(2);
    let highest = fmt_amount(max);
    let lowest = fmt_amount(if net { -max } else { Decimal::ZERO });

    rsx! {
        figure { class: "spending-chart",
            if let Some(p) = active {
                figcaption {
                    class: "spending-chart__values",
                    "aria-live": "polite",
                    strong { "{p.period_start}" }
                    if net {
                        span {
                            {l.t("Net cash flow", "Nettoflöde")}
                            " {fmt_amount(p.income - p.expenses)}"
                        }
                    } else {
                        span { class: "spending-chart__key spending-chart__key--expense",
                            {l.t("Spending", "Utgifter")}
                            " {fmt_amount(p.expenses)}"
                        }
                        span { class: "spending-chart__key spending-chart__key--income",
                            {l.t("Income", "Inkomster")}
                            " {fmt_amount(p.income)}"
                        }
                    }
                }
            }
            div { class: "spending-chart__layout",
                div { class: "spending-chart__axis", "aria-hidden": "true",
                    span { "{highest}" }
                    if net {
                        span { "0" }
                    }
                    span { "{lowest}" }
                }
                div { class: "spending-chart__scroll",
                    div {
                        class: if net { "spending-chart__plot spending-chart__plot--net" } else { "spending-chart__plot" },
                        for (index, p) in periods.iter().enumerate() {
                            {
                                let date = p.period_start;
                                let short = if daily {
                                    date.day().to_string()
                                } else {
                                    l.month_name(date.month()).chars().take(3).collect()
                                };
                                let delta = p.income - p.expenses;
                                let label = if net {
                                    l.s(
                                        format!("{date}, net cash flow {}", fmt_amount(delta)),
                                        format!("{date}, nettoflöde {}", fmt_amount(delta)),
                                    )
                                } else {
                                    l.s(
                                        format!("{date}, spending {}, income {}", fmt_amount(p.expenses), fmt_amount(p.income)),
                                        format!("{date}, utgifter {}, inkomster {}", fmt_amount(p.expenses), fmt_amount(p.income)),
                                    )
                                };
                                rsx! {
                                    button {
                                        key: "{date}",
                                        class: "spending-chart__period",
                                        r#type: "button",
                                        "aria-pressed": active.is_some_and(|p| p.period_start == date),
                                        "aria-label": "{label}",
                                        title: "{label}",
                                        onclick: move |_| selected.set(Some(date)),
                                        span { class: "spending-chart__bars", "aria-hidden": "true",
                                            if net {
                                                span { class: "spending-chart__positive",
                                                    if delta > Decimal::ZERO {
                                                        i { class: "spending-chart__income", height: "{percent(delta)}%" }
                                                    }
                                                }
                                                span { class: "spending-chart__negative",
                                                    if delta < Decimal::ZERO {
                                                        i { class: "spending-chart__expense", height: "{percent(delta)}%" }
                                                    }
                                                }
                                            } else {
                                                i { class: "spending-chart__expense", height: "{percent(p.expenses)}%" }
                                                i { class: "spending-chart__income", height: "{percent(p.income)}%" }
                                            }
                                        }
                                        span { class: "spending-chart__label", "aria-hidden": "true",
                                            if !daily || index == 0 || index + 1 == periods.len() || date.day() % 5 == 0 {
                                                "{short}"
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
