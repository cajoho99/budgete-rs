//! Expandable category rows in the budget sheet: all purchases for the
//! category this period, grouped by repeated description and sorted by size.

use api::get_category_purchases;
use chrono::NaiveDate;
use dioxus::prelude::*;
use ui::{fmt_date_lang, fmt_kr, use_lang};
use uuid::Uuid;

fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

#[component]
pub fn CategoryPurchasesDetail(
    category_id: Uuid,
    period_start: NaiveDate,
    period_end: NaiveDate,
) -> Element {
    let l = use_lang();
    let purchases = use_resource(move || async move {
        get_category_purchases(category_id, period_start, period_end).await
    });

    match purchases() {
        None => rsx! {
            p { class: "cat-detail__state", {l.t("Loading…", "Laddar…")} }
        },
        Some(Err(e)) => rsx! {
            p { class: "cat-detail__state text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
        },
        Some(Ok(groups)) if groups.is_empty() => rsx! {
            p { class: "cat-detail__state",
                {l.t("No purchases in this category this period.", "Inga köp i den här kategorin den här perioden.")}
            }
        },
        Some(Ok(groups)) => rsx! {
            div { class: "purchase-groups",
                for group in groups {
                    {
                        let key = format!("{}|{}", group.name, group.total);
                        rsx! {
                            div { key: "{key}", class: "purchase-group",
                                div { class: "purchase-group__head",
                                    span { class: "purchase-group__name", "{group.name}" }
                                    span { class: "purchase-group__meta",
                                        {l.s(
                                            format!("{} purchases · avg {}", group.purchases, fmt_kr(group.average)),
                                            format!("{} köp · snitt {}", group.purchases, fmt_kr(group.average)),
                                        )}
                                    }
                                    span { class: "purchase-group__total", "{fmt_kr(group.total)}" }
                                }
                                ul { class: "purchase-group__items",
                                    for (i, item) in group.items.iter().enumerate() {
                                        li { key: "{i}", class: "purchase-item",
                                            span { class: "purchase-item__date",
                                                {fmt_date_lang(Some(item.date), l)}
                                            }
                                            div { class: "purchase-item__main",
                                                span { class: "purchase-item__name", "{item.description}" }
                                                div { class: "purchase-item__flags",
                                                    if let Some(name) = item.paid_by_name.as_deref() {
                                                        span { class: "purchase-flag purchase-flag--payer",
                                                            {l.s(
                                                                format!("Paid by {}", first_name(name)),
                                                                format!("Betald av {}", first_name(name)),
                                                            )}
                                                        }
                                                    }
                                                    if let Some(name) = item.for_user_name.as_deref() {
                                                        span { class: "purchase-flag purchase-flag--personal",
                                                            {l.s(
                                                                format!("For {}", first_name(name)),
                                                                format!("För {}", first_name(name)),
                                                            )}
                                                        }
                                                    } else {
                                                        span { class: "purchase-flag purchase-flag--shared",
                                                            {l.t("Shared", "Gemensam")}
                                                        }
                                                    }
                                                }
                                            }
                                            span { class: "purchase-item__amount", "{fmt_kr(item.amount)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    }
}
