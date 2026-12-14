use dioxus::prelude::*;

use crate::Icon;

/// Page heading in the Moonlit / MoonTeach style: a small eyebrow line, a
/// large Georgia title, an optional subtitle, and actions aligned right.
#[component]
pub fn PageHeader(
    #[props(into)] title: String,
    #[props(into, default)] eyebrow: Option<String>,
    #[props(into, default)] subtitle: Option<String>,
    #[props(default)] children: Element,
) -> Element {
    rsx! {
        header { class: "page-head",
            div { class: "page-head__text",
                if let Some(e) = eyebrow {
                    p { class: "page-head__eyebrow", "{e}" }
                }
                h1 { class: "page-head__title", "{title}" }
                if let Some(s) = subtitle {
                    p { class: "page-head__subtitle", "{s}" }
                }
            }
            div { class: "page-head__actions", {children} }
        }
    }
}

/// Pastel tone for icon tiles and panel accents.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tone {
    #[default]
    Green,
    Pink,
    Butter,
    Ice,
    Lilac,
}

impl Tone {
    pub fn class(self) -> &'static str {
        match self {
            Tone::Green => "tone-green",
            Tone::Pink => "tone-pink",
            Tone::Butter => "tone-butter",
            Tone::Ice => "tone-ice",
            Tone::Lilac => "tone-lilac",
        }
    }
}

/// Small rounded square holding an icon, tinted with a pastel tone.
#[component]
pub fn Tile(#[props(into)] icon: String, #[props(default)] tone: Tone) -> Element {
    rsx! {
        span { class: "tile {tone.class()}", Icon { name: icon } }
    }
}

/// A paper card with a header row (tile + title + optional actions) and body.
#[component]
pub fn Panel(
    #[props(into)] title: String,
    #[props(into, default)] icon: Option<String>,
    #[props(default)] tone: Tone,
    #[props(into, default)] class: String,
    #[props(default = VNode::empty())] actions: Element,
    children: Element,
) -> Element {
    rsx! {
        section { class: "panel {class}",
            div { class: "panel__head",
                div { class: "panel__title",
                    if let Some(i) = icon {
                        Tile { icon: i, tone }
                    }
                    h2 { "{title}" }
                }
                div { class: "panel__actions", {actions} }
            }
            div { class: "panel__body", {children} }
        }
    }
}
