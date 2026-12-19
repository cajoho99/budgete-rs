use api::SpendingOverTime;
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;

use crate::{fmt_amount, use_lang};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum SpendingSeries {
    #[default]
    CashFlow,
    Expenses,
    Income,
    Net,
}

/// An interactive series of income and expense bars, or net bars around zero.
#[component]
pub fn SpendingChart(
    periods: Vec<SpendingOverTime>,
    daily: bool,
    #[props(default)] series: SpendingSeries,
    #[props(default)] salary_periods: bool,
) -> Element {
    let l = use_lang();
    let mut selected = use_signal(|| None::<NaiveDate>);
    let net = series == SpendingSeries::Net;
    let show_expense = matches!(series, SpendingSeries::Expenses | SpendingSeries::CashFlow);
    let show_income = matches!(series, SpendingSeries::Income | SpendingSeries::CashFlow);
    let scale_value = |p: &SpendingOverTime| match series {
        SpendingSeries::CashFlow => p.income.max(p.expenses),
        SpendingSeries::Expenses => p.expenses,
        SpendingSeries::Income => p.income,
        SpendingSeries::Net => (p.income - p.expenses).abs(),
    };
    let max = periods
        .iter()
        .map(scale_value)
        .max()
        .unwrap_or_default()
        .max(Decimal::ONE);
    let selected_date = selected();
    let active = periods
        .iter()
        .find(|p| Some(p.period_start) == selected_date)
        .or_else(|| periods.iter().rfind(|p| !scale_value(p).is_zero()))
        .or_else(|| periods.last());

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
                    }
                    if show_expense {
                        span { class: "spending-chart__key spending-chart__key--expense",
                            {l.t("Spending", "Utgifter")}
                            " {fmt_amount(p.expenses)}"
                        }
                    }
                    if show_income {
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
                        class: "spending-chart__plot",
                        class: if net { "spending-chart__plot--net" },
                        class: if salary_periods { "spending-chart__plot--salary" },
                        for (index, p) in periods.iter().enumerate() {
                            {
                                let date = p.period_start;
                                let short = if daily {
                                    date.day().to_string()
                                } else if salary_periods {
                                    date.format("%d/%m").to_string()
                                } else {
                                    l.month_name(date.month()).chars().take(3).collect()
                                };
                                let delta = p.income - p.expenses;
                                let label = match series {
                                    SpendingSeries::Net => l.s(
                                        format!("{date}, net cash flow {}", fmt_amount(delta)),
                                        format!("{date}, nettoflöde {}", fmt_amount(delta)),
                                    ),
                                    SpendingSeries::Expenses => l.s(
                                        format!("{date}, spending {}", fmt_amount(p.expenses)),
                                        format!("{date}, utgifter {}", fmt_amount(p.expenses)),
                                    ),
                                    SpendingSeries::Income => l.s(
                                        format!("{date}, income {}", fmt_amount(p.income)),
                                        format!("{date}, inkomster {}", fmt_amount(p.income)),
                                    ),
                                    SpendingSeries::CashFlow => l.s(
                                        format!("{date}, spending {}, income {}", fmt_amount(p.expenses), fmt_amount(p.income)),
                                        format!("{date}, utgifter {}, inkomster {}", fmt_amount(p.expenses), fmt_amount(p.income)),
                                    ),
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
                                            }
                                            if show_expense {
                                                i { class: "spending-chart__expense", height: "{percent(p.expenses)}%" }
                                            }
                                            if show_income {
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
