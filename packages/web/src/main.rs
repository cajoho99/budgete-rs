use api::{get_lang, get_theme};
use dioxus::document::eval;
use dioxus::prelude::*;
use views::{
    Analytics, Classify, Dashboard, HouseholdSettings, HouseholdSetup, Login, Projects,
    Transactions, Upload,
};

mod views;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    // Login and household setup live outside the app shell — no navbar, no layout.
    #[route("/login")]
    Login {},
    #[route("/household/setup")]
    HouseholdSetup {},

    #[layout(AppLayout)]
        #[route("/")]
        Dashboard {},
        #[route("/upload")]
        Upload {},
        #[route("/classify")]
        Classify {},
        #[route("/transactions")]
        Transactions {},
        #[route("/projects")]
        Projects {},
        #[route("/analytics")]
        Analytics {},
        #[route("/household")]
        HouseholdSettings {},
}

const FAVICON: Asset = asset!("/assets/favicon.ico");
const FAVICON_SVG: Asset = asset!("/assets/favicon.svg");
const APPLE_TOUCH_ICON: Asset = asset!("/assets/apple-touch-icon.png");
/// App logo (same artwork as the favicon) for the sidebar and full-page screens.
pub(crate) const LOGO: Asset = asset!("/assets/favicon.svg");
const MAIN_CSS: Asset = asset!("/assets/main.css");

/// Inline script injected into <head> before any CSS renders.
/// Reads the `theme` cookie synchronously and sets `data-theme` on <html>,
/// preventing a flash of light mode before the Dioxus effect fires.
const THEME_INIT_SCRIPT: &str = r#"{const m=document.cookie.match(/(?:^|;)\s*theme=([^;]+)/);if(m&&m[1]==="dark")document.documentElement.setAttribute("data-theme","dark");}"#;

fn main() {
    // On the server, use dioxus::server::serve so that the DB pool is
    // initialised inside the dioxus-managed tokio runtime.  The closure is
    // re-called on every hot-patch, which is fine because init_pool() is
    // idempotent (OnceLock).
    #[cfg(feature = "server")]
    dioxus::server::serve(|| async {
        // Validate all environment variables first.  Panics immediately with a
        // clear message if any required variable is absent or a URL is invalid.
        api::config::load();

        api::db::init_pool()
            .await
            .expect("failed to initialise DB pool");

        use api::auth::{handlers, middleware::require_auth};
        use axum::{middleware, routing::get};

        // In local mode: ensure the built-in user and household rows exist, skip OAuth routes.
        let router = if api::config::config().local_mode {
            api::auth::ensure_local_user()
                .await
                .expect("failed to ensure local user");

            api::auth::ensure_local_household()
                .await
                .expect("failed to ensure local household");

            dioxus::server::router(App).route("/api/auth/logout", get(handlers::logout_handler))
        } else {
            dioxus::server::router(App)
                .route("/api/auth/login", get(handlers::login_handler))
                .route("/api/auth/callback", get(handlers::callback_handler))
                .route("/api/auth/logout", get(handlers::logout_handler))
        };

        let router = router.layer(middleware::from_fn(require_auth));

        Ok(router)
    });

    // On the client (wasm32) the server block above is compiled out.
    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let theme_res = use_server_future(get_theme)?;
    let initial_dark = theme_res()
        .and_then(|r| r.ok())
        .map(|s| s == "dark")
        .unwrap_or(false);

    let dark_mode = use_signal(|| initial_dark);
    use_context_provider(|| dark_mode);

    let lang_res = use_server_future(get_lang)?;
    let initial_lang = lang_res()
        .and_then(|r| r.ok())
        .map(|s| ui::Lang::from_code(&s))
        .unwrap_or_default();
    let lang = use_signal(|| initial_lang);
    use_context_provider(|| lang);

    use_effect(move || {
        let code = lang().code();
        eval(&format!(
            "document.documentElement.setAttribute('lang','{code}');\
             document.cookie='lang={code};Path=/;Max-Age=31536000;SameSite=Lax';"
        ));
    });

    use_effect(move || {
        let theme = if dark_mode() { "dark" } else { "light" };
        eval(&format!(
            "document.documentElement.setAttribute('data-theme','{theme}');\
             document.cookie='theme={theme};Path=/;Max-Age=31536000;SameSite=Lax';"
        ));
    });

    rsx! {
        document::Title { "Budgets" }
        document::Meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
        document::Link { rel: "icon", r#type: "image/svg+xml", href: FAVICON_SVG }
        document::Link { rel: "icon", r#type: "image/x-icon", sizes: "16x16 32x32 48x48", href: FAVICON }
        document::Link { rel: "apple-touch-icon", sizes: "180x180", href: APPLE_TOUCH_ICON }
        document::Meta { name: "theme-color", content: "#3b4731" }
        // Installable web app (Add to Home Screen on iOS, install on Android/desktop).
        document::Link { rel: "manifest", href: "/manifest.webmanifest" }
        document::Meta { name: "apple-mobile-web-app-capable", content: "yes" }
        document::Meta { name: "mobile-web-app-capable", content: "yes" }
        document::Meta { name: "apple-mobile-web-app-title", content: "Budget" }
        document::Meta { name: "apple-mobile-web-app-status-bar-style", content: "black-translucent" }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Script { {THEME_INIT_SCRIPT} }
        Router::<Route> {}
    }
}

#[component]
fn AppLayout() -> Element {
    let mut dark_mode = use_context::<Signal<bool>>();
    let mut lang = use_context::<Signal<ui::Lang>>();
    let l = lang();

    rsx! {
        div { class: "app-shell",
            ui::Navbar {
                logo: LOGO.to_string(),
                dark_mode: dark_mode(),
                on_toggle: move |_| *dark_mode.write() = !dark_mode(),
                on_toggle_lang: move |_| {
                    let next = if lang().is_sv() { ui::Lang::En } else { ui::Lang::Sv };
                    lang.set(next);
                },
                render_links: move |_| {
                    rsx! {
                        ui::NavGroup { label: l.t("Overview", "Översikt"),
                            NavItem { to: Route::Dashboard {}, icon: "dashboard", label: l.t("Dashboard", "Hem") }
                            NavItem { to: Route::Analytics {}, icon: "chart", label: l.t("Analytics", "Analys") }
                        }
                        ui::NavGroup { label: l.t("Money", "Pengar"),
                            NavItem { to: Route::Upload {}, icon: "upload", label: l.t("Upload", "Importera") }
                            NavItem { to: Route::Classify {}, icon: "tag", label: l.t("Classify", "Kategorisera") }
                            NavItem { to: Route::Transactions {}, icon: "list", label: l.t("Transactions", "Transaktioner") }
                            NavItem { to: Route::Projects {}, icon: "folder", label: l.t("Projects", "Projekt") }
                        }
                        ui::NavGroup { label: l.t("Settings", "Inställningar"),
                            NavItem { to: Route::HouseholdSettings {}, icon: "house", label: l.t("Household", "Hushåll") }
                        }
                    }
                },
            }
            main { class: "app-main", Outlet::<Route> {} }
        }
    }
}

/// A sidebar link with an icon; highlighted when its route is active.
#[component]
fn NavItem(to: Route, icon: &'static str, label: &'static str) -> Element {
    rsx! {
        Link { to, active_class: "nav-active", class: "nav-link",
            ui::Icon { name: icon }
            span { "{label}" }
        }
    }
}
