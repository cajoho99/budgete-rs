use dioxus::prelude::*;

use crate::{Tile, Tone};

/// A single summary card showing a label, a primary value, and an optional sub-label.
/// `value_color` defaults to `var(--text-primary)` if not provided. An optional
/// `icon` renders a pastel tile in the card's top-right corner.
#[component]
pub fn StatCard(
    label: String,
    value: String,
    sub_label: Option<String>,
    #[props(default = "var(--text-primary)".to_string())] value_color: String,
    #[props(into, default)] icon: Option<String>,
    #[props(default)] tone: Tone,
) -> Element {
    rsx! {
        div {
            class: "stat-card",
            div { class: "stat-card__top",
                p { class: "stat-card__label", "{label}" }
                if let Some(i) = icon {
                    Tile { icon: i, tone }
                }
            }
            p { class: "stat-card__value", style: "color: {value_color};", "{value}" }
            if let Some(sub) = sub_label {
                p { class: "stat-card__sub", "{sub}" }
            }
        }
    }
}
