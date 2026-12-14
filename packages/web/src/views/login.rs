use api::get_is_local_mode;
use dioxus::prelude::*;
use ui::{use_lang, Icon, Lang};

/// Full-page login screen shown to unauthenticated visitors.
///
/// When `LOCAL_MODE=true` the server never redirects here, but if someone
/// navigates manually we show a "local mode active" banner instead of the
/// OAuth button.
#[component]
pub fn Login() -> Element {
    let local_mode = use_server_future(get_is_local_mode)?;
    let l = use_lang();

    let is_local = matches!(local_mode(), Some(Ok(true)));

    rsx! {
        div {
            class: "login-page",
            div {
                class: "login-box",
                BrandMark {}
                h1 { class: "login-title", "Budget" }

                if is_local {
                    p { class: "login-sub",
                        {l.t(
                            "Local mode is active — no sign-in required.",
                            "Lokalt läge är aktivt — ingen inloggning behövs.",
                        )}
                    }
                    a { href: "/", class: "login-btn", {l.t("Open the app", "Öppna appen")} }
                } else {
                    p { class: "login-sub",
                        {l.t(
                            "Track your spending — sign in to continue.",
                            "Håll koll på utgifterna — logga in för att fortsätta.",
                        )}
                    }
                    a { href: "/api/auth/login", class: "login-btn", {l.t("Sign in", "Logga in")} }
                }

                LangSwitch {}
            }
        }
    }
}

/// The moon brand tile used on full-page screens (login, household setup).
#[component]
pub fn BrandMark() -> Element {
    rsx! {
        img { class: "brand-logo", src: crate::LOGO, alt: "" }
    }
}

/// Small text button switching between English and Swedish, for the
/// full-page screens that have no sidebar.
#[component]
pub fn LangSwitch() -> Element {
    let mut lang = use_context::<Signal<Lang>>();
    // Label names the language you switch *to*, in that language.
    let label = if lang().is_sv() { "English" } else { "Svenska" };
    rsx! {
        button {
            class: "lang-switch",
            onclick: move |_| {
                let next = if lang().is_sv() { Lang::En } else { Lang::Sv };
                lang.set(next);
            },
            Icon { name: "globe" }
            "{label}"
        }
    }
}
