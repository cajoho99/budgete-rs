use dioxus::prelude::*;

use crate::{use_lang, Icon};

/// Sidebar navigation, styled after Moonlit and MoonTeach.
///
/// HTML shape:
/// ```text
/// aside.sidebar               ← desktop: sticky left rail; mobile: top bar
///   div.sidebar__top          ← brand + mobile menu toggle
///   nav.sidebar__nav          ← {render_links} (nav groups); collapsible on mobile
///   div.sidebar__footer       ← theme toggle + log out
/// ```
///
/// On mobile, `.sidebar--open` reveals the nav and footer below the top bar.
#[component]
pub fn Navbar(
    #[props(into)] render_links: Callback<(), Element>,
    dark_mode: bool,
    on_toggle: EventHandler<()>,
    on_toggle_lang: EventHandler<()>,
    /// URL of the app logo shown next to the brand name.
    #[props(into)]
    logo: String,
) -> Element {
    let mut nav_open = use_signal(|| false);
    let l = use_lang();
    let (theme_icon, theme_label) = if dark_mode {
        ("sun", l.t("Light mode", "Ljust läge"))
    } else {
        ("moon", l.t("Dark mode", "Mörkt läge"))
    };
    // Label names the language you switch *to*, in that language.
    let lang_label = if l.is_sv() { "English" } else { "Svenska" };
    rsx! {
        aside { class: if nav_open() { "sidebar sidebar--open" } else { "sidebar" },
            div { class: "sidebar__top",
                span { class: "sidebar__brand",
                    img { class: "sidebar__logo", src: "{logo}", alt: "" }
                    span { "Budget" }
                }
                button {
                    class: "sidebar__menu",
                    "aria-expanded": "{nav_open()}",
                    onclick: move |_| nav_open.toggle(),
                    Icon { name: if nav_open() { "x" } else { "menu" } }
                    {l.t("Menu", "Meny")}
                }
            }
            nav {
                class: "sidebar__nav",
                "aria-label": l.t("Main", "Huvudmeny"),
                // Any tap on a link closes the mobile menu.
                onclick: move |_| nav_open.set(false),
                {render_links.call(())}
            }
            div { class: "sidebar__footer",
                button { class: "nav-link", onclick: move |_| on_toggle.call(()),
                    Icon { name: theme_icon }
                    span { "{theme_label}" }
                }
                button { class: "nav-link", onclick: move |_| on_toggle_lang.call(()),
                    Icon { name: "globe" }
                    span { "{lang_label}" }
                }
                a { class: "nav-link", href: "/api/auth/logout",
                    Icon { name: "logout" }
                    span { {l.t("Log out", "Logga ut")} }
                }
            }
        }
    }
}

/// A labelled group of sidebar links.
#[component]
pub fn NavGroup(#[props(into)] label: String, children: Element) -> Element {
    rsx! {
        div { class: "nav-group",
            p { class: "nav-group__label", "{label}" }
            {children}
        }
    }
}
