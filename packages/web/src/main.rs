use api::{get_lang, get_theme};
use dioxus::document::eval;
use dioxus::prelude::*;
use views::{
    Analytics, Budget, Checkup, Classify, Goals, HouseholdSettings, HouseholdSetup, Login,
    Overview, Projects, Recurring, Rules, SortPurchase, Transactions, Upload,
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
        Overview {},
        #[route("/budget")]
        Budget {},
        #[route("/upload")]
        Upload {},
        #[route("/classify")]
        Classify {},
        #[route("/checkup")]
        Checkup {},
        // Opened from the Apple Pay Shortcut: sort this purchase first.
        #[route("/sort/:id")]
        SortPurchase { id: String },
        #[route("/transactions")]
        Transactions {},
        #[route("/projects")]
        Projects {},
        #[route("/analytics")]
        Analytics {},
        #[route("/goals")]
        Goals {},
        #[route("/recurring")]
        Recurring {},
        #[route("/rules")]
        Rules {},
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
        use axum::{
            middleware,
            routing::{get, post},
        };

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

        // Live Apple Pay purchases from the iOS Shortcut (token-authenticated;
        // `/api/*` is public in the auth middleware).
        let router = router
            .route(
                "/api/wallet/transactions",
                post(api::wallet::wallet_transaction_handler),
            )
            .route(
                "/api/widget/summary",
                get(api::wallet::widget_summary_handler),
            );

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

    // Household members for "who paid", available to every page.
    let mut members: ui::MembersContext = use_context_provider(|| Signal::new(Vec::new()));
    let household = use_resource(api::get_household_info);
    use_effect(move || {
        if let Some(Ok(info)) = household() {
            members.set(info.members);
        }
    });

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
                        // Everyday things first, in plain words; the rest under "More".
                        ui::NavGroup { label: l.t("Everyday", "Vardag"),
                            NavItem { to: Route::Overview {}, icon: "dashboard", label: l.t("Overview", "Översikt") }
                            NavItem { to: Route::Budget {}, icon: "wallet", label: l.t("Budget", "Budget") }
                            NavItem { to: Route::Checkup {}, icon: "check", label: l.t("Weekly checkup", "Veckokoll") }
                            NavItem { to: Route::Classify {}, icon: "tag", label: l.t("Sort purchases", "Sortera köp") }
                            NavItem { to: Route::Upload {}, icon: "plus", label: l.t("Add purchases", "Lägg till köp") }
                            NavItem { to: Route::Transactions {}, icon: "list", label: l.t("History", "Historik") }
                        }
                        ui::NavGroup { label: l.t("More", "Mer"),
                            NavItem { to: Route::Analytics {}, icon: "chart", label: l.t("Trends", "Trender") }
                            NavItem { to: Route::Projects {}, icon: "folder", label: l.t("Trips & projects", "Resor & projekt") }
                            NavItem { to: Route::Goals {}, icon: "heart", label: l.t("Savings goals", "Sparmål") }
                            NavItem { to: Route::Recurring {}, icon: "calendar", label: l.t("Recurring", "Återkommande") }
                            NavItem { to: Route::Rules {}, icon: "arrow-right", label: l.t("Rules", "Regler") }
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
