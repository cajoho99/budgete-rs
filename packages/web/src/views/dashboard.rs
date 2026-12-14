use api::{get_dashboard_stats, models::DashboardStats};
use chrono::{Datelike, Local};
use dioxus::prelude::*;
use rust_decimal::{prelude::ToPrimitive, Decimal};
use std::collections::HashSet;
use ui::{fmt_amount, use_lang, Icon, PageHeader, Panel, StatCard, Tile, Tone};

use crate::Route;
use uuid::Uuid;

use super::helpers::{build_groups, CategoryGroup};

#[component]
pub fn Dashboard() -> Element {
    let stats = use_server_future(get_dashboard_stats)?;
    let l = use_lang();

    match stats() {
        None => rsx! { p { class: "view empty-state", {l.t("Loading…", "Laddar…")} } },
        Some(Err(e)) => rsx! { p { class: "view text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
        Some(Ok(s)) => rsx! { DashboardContent { stats: s } },
    }
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

#[component]
fn DashboardContent(stats: DashboardStats) -> Element {
    let l = use_lang();
    let mom = stats.mom_delta_pct.and_then(|d| d.to_f64()).map(|p| {
        let sign = if p >= 0.0 { "+" } else { "" };
        l.s(
            format!("{sign}{p:.1}% vs last month"),
            format!("{sign}{p:.1} % mot förra månaden"),
        )
    });

    let balance = stats.month_income - stats.month_expenses;
    let balance_color = if balance >= Decimal::ZERO {
        "var(--income)"
    } else {
        "var(--expense)"
    };

    let top5: Vec<CategoryGroup> = build_groups(&stats.top_categories)
        .into_iter()
        .take(5)
        .collect();

    let mut expanded: Signal<HashSet<Uuid>> = use_signal(HashSet::new);

    let today = Local::now().date_naive();
    let eyebrow = format!(
        "{} {}",
        capitalize(l.month_name(today.month())),
        today.year()
    );
    let unprocessed = stats.unprocessed_count;

    rsx! {
        div {
            class: "view",
            PageHeader {
                eyebrow,
                title: l.t("This month", "Den här månaden"),
                subtitle: l.t(
                    "Where the money went, and what still needs a category.",
                    "Vart pengarna tog vägen, och vad som fortfarande saknar kategori.",
                ),
                Link { to: Route::Upload {}, class: "btn-primary",
                    Icon { name: "upload" }
                    {l.t("Import transactions", "Importera transaktioner")}
                }
            }

            div {
                class: "dash-stats",

                StatCard {
                    label: l.t("Expenses", "Utgifter").to_string(),
                    value: fmt_amount(stats.month_expenses),
                    sub_label: mom,
                    value_color: "var(--expense)".to_string(),
                    icon: "trending-down",
                    tone: Tone::Pink,
                }
                StatCard {
                    label: l.t("Income", "Inkomster").to_string(),
                    value: fmt_amount(stats.month_income),
                    sub_label: None,
                    value_color: "var(--income)".to_string(),
                    icon: "trending-up",
                    tone: Tone::Green,
                }
                StatCard {
                    label: l.t("Balance", "Saldo").to_string(),
                    value: fmt_amount(balance),
                    sub_label: None,
                    value_color: balance_color.to_string(),
                    icon: "wallet",
                    tone: Tone::Butter,
                }
                StatCard {
                    label: l.t("Unclassified", "Utan kategori").to_string(),
                    value: unprocessed.to_string(),
                    sub_label: Some(l.t("transactions need a category", "transaktioner saknar kategori").to_string()),
                    icon: "inbox",
                    tone: Tone::Ice,
                }
            }

            div { class: "grid-main-side",
            Panel {
                title: l.t("Top categories", "Största kategorierna"),
                icon: "pie",
                tone: Tone::Pink,
                if top5.is_empty() {
                    p { class: "empty-state",
                        {l.t("No categorised spending this month yet.", "Inga kategoriserade utgifter den här månaden än.")}
                    }
                }
                div {
                    class: "cat-tree",
                    for group in top5.iter() {
                        {
                            let gid = group.id;
                            let has_subs = !group.subcategories.is_empty();
                            let row_class = if has_subs {
                                "cat-tree__row cat-tree__row--clickable"
                            } else {
                                "cat-tree__row"
                            };
                            let arrow_class = if expanded().contains(&gid) {
                                "expand-arrow expand-arrow--open"
                            } else {
                                "expand-arrow"
                            };
                            rsx! {
                                div {
                                    key: "{gid}",

                                    // Top-level row
                                    div {
                                        class: "{row_class}",
                                        onclick: move |_| {
                                            if has_subs {
                                                let mut exp = expanded.write();
                                                if exp.contains(&gid) {
                                                    exp.remove(&gid);
                                                } else {
                                                    exp.insert(gid);
                                                }
                                            }
                                        },
                                        span {
                                            class: "cat-tree__name-group",
                                            span {
                                                class: "color-dot color-dot--lg",
                                                style: "background: {group.color};",
                                            }
                                            span { class: "cat-tree__name", "{group.name}" }
                                            if has_subs {
                                                span { class: "{arrow_class}", "▶" }
                                            }
                                        }
                                        span { class: "cat-tree__total", "{fmt_amount(group.expenses)}" }
                                    }

                                    // Subcategory rows (when expanded)
                                    if expanded().contains(&gid) && has_subs {
                                        div {
                                            class: "cat-tree__subs",
                                            for sub in group.subcategories.iter() {
                                                div {
                                                    key: "{sub.category_id}",
                                                    class: "cat-tree__sub-row",
                                                    span {
                                                        class: "cat-tree__sub-name-group",
                                                        span {
                                                            class: "color-dot color-dot--sm",
                                                            style: "background: {sub.category_color};",
                                                        }
                                                        span { class: "cat-tree__sub-label", "{sub.category_name}" }
                                                    }
                                                    span { class: "cat-tree__sub-total", "{fmt_amount(sub.expenses)}" }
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

            Panel {
                title: l.t("Next steps", "Att göra"),
                icon: "arrow-right",
                tone: Tone::Green,
                class: "panel--flush",
                div { class: "dash-links",
                    Link { to: Route::Classify {}, class: "link-row",
                        Tile { icon: "tag", tone: Tone::Ice }
                        span { class: "link-row__text",
                            strong { {l.t("Classify", "Kategorisera")} }
                            small {
                                {l.s(
                                    format!("{unprocessed} waiting for a category"),
                                    format!("{unprocessed} väntar på kategori"),
                                )}
                            }
                        }
                        Icon { name: "chevron-right" }
                    }
                    Link { to: Route::Upload {}, class: "link-row",
                        Tile { icon: "upload", tone: Tone::Butter }
                        span { class: "link-row__text",
                            strong { {l.t("Import", "Importera")} }
                            small { {l.t("Bank CSV or manual entry", "Bankfil (CSV) eller manuellt")} }
                        }
                        Icon { name: "chevron-right" }
                    }
                    Link { to: Route::Analytics {}, class: "link-row",
                        Tile { icon: "chart", tone: Tone::Lilac }
                        span { class: "link-row__text",
                            strong { {l.t("Analytics", "Analys")} }
                            small { {l.t("Trends by month and category", "Trender per månad och kategori")} }
                        }
                        Icon { name: "chevron-right" }
                    }
                    Link { to: Route::Projects {}, class: "link-row",
                        Tile { icon: "folder", tone: Tone::Pink }
                        span { class: "link-row__text",
                            strong { {l.t("Projects", "Projekt")} }
                            small { {l.t("Trips, renovations and events", "Resor, renoveringar och evenemang")} }
                        }
                        Icon { name: "chevron-right" }
                    }
                }
            }
            }
        }
    }
}

/// Uppercase the first letter (Swedish month names are lowercase).
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
