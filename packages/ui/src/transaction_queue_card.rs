use api::models::{Category, Transaction};
use dioxus::prelude::*;

use crate::format::{contrast_text, fmt_tx_amount, hover_filter};
use crate::use_lang;

/// A prominent card that presents a single transaction for classification.
///
/// Only subcategories (those with `parent_id.is_some()`) are shown as
/// selectable buttons; top-level categories appear as non-clickable group
/// headers. Parents that have no subcategories are omitted.
///
/// When `suggested_category` is provided (a subcategory), it is shown as a
/// prominent quick-action button above the regular picker.
#[component]
pub fn TransactionQueueCard(
    transaction: Transaction,
    categories: Vec<Category>,
    suggested_category: Option<Category>,
    on_classify: EventHandler<(Transaction, Category)>,
    /// Opens "Split purchase" for the card's transaction.
    #[props(default)]
    on_split: Option<EventHandler<Transaction>>,
) -> Element {
    let l = use_lang();
    let amount = transaction.amount;
    let amount_color = if amount >= rust_decimal::Decimal::ZERO {
        "var(--income)"
    } else {
        "var(--expense)"
    };
    let amount_str = fmt_tx_amount(amount, &transaction.currency);

    let date_str = crate::fmt_date_lang(transaction.date, l);

    // A suggestion only makes sense when it points at an assignable
    // subcategory; top-level categories are just headers in this card.
    let suggestion = suggested_category.filter(|c| c.parent_id.is_some());

    // Separate into top-level and subcategories.
    let parents: Vec<&Category> = categories
        .iter()
        .filter(|c| c.parent_id.is_none())
        .collect();
    let has_any_subcats = categories.iter().any(|c| c.parent_id.is_some());

    rsx! {
        div {
            class: "queue-card",

            p { class: "queue-card__meta",
                "{date_str} · {crate::format::source_label(l, &transaction.source)}"
                if let Some(name) = transaction.paid_by_name.as_deref().and_then(|n| n.split_whitespace().next()) {
                    " · {name}"
                }
                if !transaction.shared {
                    " · "
                    {l.t("personal", "privat")}
                }
            }
            p { class: "queue-card__desc", "{transaction.description}" }
            p { class: "queue-card__amount", style: "color: {amount_color};", "{amount_str}" }
            if let (Some(split), None) = (on_split, transaction.split_of) {
                button {
                    class: "btn-ghost btn-ghost--sm queue-card__split",
                    onclick: {
                        let tx = transaction.clone();
                        move |_| split.call(tx.clone())
                    },
                    crate::Icon { name: "list" }
                    {l.t("Split purchase", "Dela upp köp")}
                }
            }

            p { class: "queue-card__pick-label", {l.t("Suggested", "Förslag")} }
            div {
                class: "queue-card__suggested",
                match suggestion {
                    Some(cat) => rsx! {
                        CategoryButton {
                            key: "{cat.id}",
                            category: cat,
                            transaction: transaction.clone(),
                            on_classify,
                        }
                    },
                    None => rsx! {
                        p { class: "queue-card__no-suggestion",
                            {l.t(
                                "No suggestion — first time seeing this description.",
                                "Inget förslag — första gången den här beskrivningen dyker upp.",
                            )}
                        }
                    },
                }
            }

            if !has_any_subcats {
                p { class: "queue-card__no-cats",
                    {l.t(
                        "Add a few categories to start sorting.",
                        "Lägg till några kategorier för att börja sortera.",
                    )}
                }
            } else {
                p { class: "queue-card__pick-label", {l.t("Assign category", "Välj kategori")} }
                div {
                    class: "queue-card__groups",
                    for parent in parents.iter() {
                        {
                            let parent_id = parent.id;
                            let subcats: Vec<&Category> = categories
                                .iter()
                                .filter(|c| c.parent_id == Some(parent_id))
                                .collect();
                            if subcats.is_empty() {
                                rsx! {}
                            } else {
                                rsx! {
                                    div {
                                        p { class: "queue-card__group-label", "{parent.name}" }
                                        div {
                                            class: "queue-card__subcats",
                                            for sub in subcats.iter() {
                                                CategoryButton {
                                                    key: "{sub.id}",
                                                    category: (*sub).clone(),
                                                    transaction: transaction.clone(),
                                                    on_classify,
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

/// A single subcategory button with adaptive text color and hover effect.
#[component]
fn CategoryButton(
    category: Category,
    transaction: Transaction,
    on_classify: EventHandler<(Transaction, Category)>,
) -> Element {
    let mut hovered = use_signal(|| false);
    let text_color = contrast_text(&category.color);
    let filter = if hovered() {
        hover_filter(&category.color)
    } else {
        "none"
    };
    rsx! {
        button {
            class: "cat-btn",
            style: "background: {category.color}; color: {text_color}; filter: {filter};",
            onmouseenter: move |_| hovered.set(true),
            onmouseleave: move |_| hovered.set(false),
            onclick: {
                let tx = transaction.clone();
                let cat = category.clone();
                move |_| on_classify.call((tx.clone(), cat.clone()))
            },
            "{category.name}"
        }
    }
}
