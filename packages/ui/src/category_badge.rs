use api::models::Category;
use dioxus::prelude::*;

use crate::format::{contrast_text, hover_filter};
use crate::use_lang;

/// A small colored pill showing a category name.
#[component]
pub fn CategoryBadge(category: Category) -> Element {
    let mut hovered = use_signal(|| false);
    let text_color = contrast_text(&category.color);
    let filter = if hovered() {
        hover_filter(&category.color)
    } else {
        "none"
    };
    rsx! {
        span {
            class: "badge",
            style: "background-color: {category.color}; color: {text_color}; filter: {filter};",
            onmouseenter: move |_| hovered.set(true),
            onmouseleave: move |_| hovered.set(false),
            "{category.name}"
        }
    }
}

/// A faint grey badge for unprocessed transactions.
#[component]
pub fn UnprocessedBadge() -> Element {
    let l = use_lang();
    rsx! {
        span { class: "badge badge--unprocessed", {l.t("Unprocessed", "Okategoriserad")} }
    }
}
