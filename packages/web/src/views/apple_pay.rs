//! "Apple Pay on your phone": personal keys and setup steps for the iOS
//! Shortcuts Wallet automation that posts purchases as they happen.

use api::{create_wallet_token, list_wallet_tokens, revoke_wallet_token};
use dioxus::prelude::*;
use ui::{use_lang, Icon, Panel, Tone};

const ENDPOINT_PATH: &str = "/api/wallet/transactions";

#[component]
pub fn ApplePayPanel() -> Element {
    let l = use_lang();
    let mut tokens = use_resource(list_wallet_tokens);
    let mut owner = use_signal(|| None);
    let me = ui::use_members().iter().find(|m| m.is_me).map(|m| m.id);
    let chosen_owner = owner().or(me);
    let mut name = use_signal(|| "iPhone".to_string());
    let mut new_token = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut copied = use_signal(|| None::<&'static str>);
    // The address the phone should call: whatever this browser uses to reach
    // the app (e.g. the Tailscale name), so it is right by construction.
    let mut endpoint = use_signal(|| ENDPOINT_PATH.to_string());

    use_effect(move || {
        spawn(async move {
            if let Ok(origin) = document::eval("return window.location.origin")
                .join::<String>()
                .await
            {
                endpoint.set(format!("{origin}{ENDPOINT_PATH}"));
            }
        });
    });

    let mut copy = move |what: &'static str, text: String| {
        let js = format!(
            "navigator.clipboard.writeText({}).catch(()=>{{}});",
            serde_json_string(&text)
        );
        let _ = document::eval(&js);
        copied.set(Some(what));
    };

    let on_create = move |_| {
        spawn(async move {
            busy.set(true);
            error.set(None);
            let origin = endpoint().strip_suffix(ENDPOINT_PATH).map(str::to_string);
            match create_wallet_token(name(), origin, chosen_owner).await {
                Ok(t) => {
                    new_token.set(Some(t));
                    copied.set(None);
                    tokens.restart();
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            busy.set(false);
        });
    };

    let header_value = new_token()
        .map(|t| format!("Bearer {t}"))
        .unwrap_or_else(|| l.t("Bearer <your key>", "Bearer <din nyckel>").to_string());

    rsx! {
        Panel {
            title: l.t("Apple Pay on your phone", "Apple Pay i mobilen"),
            icon: "wallet",
            tone: Tone::Ice,
            class: "applepay",
            p { class: "settings-hint",
                {l.t(
                    "Let your iPhone add a purchase the moment you pay with Apple Pay. It shows up under Sort purchases right away, and is confirmed automatically when you upload the bank file at the end of the month. Each of you sets this up on your own phone.",
                    "Låt din iPhone lägga till ett köp direkt när du betalar med Apple Pay. Det dyker upp under Sortera köp direkt, och bekräftas automatiskt när ni laddar upp bankfilen i slutet av månaden. Var och en ställer in det på sin egen telefon.",
                )}
            }

            // ── Step 1: a personal key ──────────────────────────────────
            h3 { class: "applepay__step", span { "1" } {l.t("Create your personal key", "Skapa din personliga nyckel")} }
            ui::AccountOwner {
                id: "apple-pay-owner",
                owner: chosen_owner,
                disabled: busy(),
                on_change: move |value| owner.set(value),
            }
            div { class: "applepay__create",
                input {
                    class: "input-std",
                    value: name(),
                    "aria-label": l.t("Name of the phone", "Telefonens namn"),
                    oninput: move |e| name.set(e.value()),
                }
                button { class: "btn-primary", disabled: busy(), onclick: on_create,
                    Icon { name: "key" }
                    {l.t("Create key", "Skapa nyckel")}
                }
            }
            if let Some(err) = error() {
                p { class: "form-error", "{err}" }
            }
            if let Some(token) = new_token() {
                div { class: "applepay__secret",
                    p {
                        strong { {l.t("Your key", "Din nyckel")} }
                        " – "
                        {l.t(
                            "copy it now, it is only shown once.",
                            "kopiera den nu, den visas bara en gång.",
                        )}
                    }
                    div { class: "applepay__copyrow",
                        code { "{token}" }
                        button {
                            class: "btn-ghost btn-ghost--sm",
                            onclick: move |_| copy("token", token.clone()),
                            if copied() == Some("token") { {l.t("Copied!", "Kopierad!")} } else { {l.t("Copy", "Kopiera")} }
                        }
                    }
                }
            }

            match tokens() {
                Some(Ok(list)) if !list.is_empty() => rsx! {
                    ul { class: "applepay__tokens",
                        for t in list {
                            li { key: "{t.id}",
                                Icon { name: "key" }
                                span { class: "applepay__token-name",
                                    "{t.name}"
                                    small {
                                        match t.last_used_at {
                                            Some(at) => l.s(
                                                format!("Last used {}", at.date_naive()),
                                                format!("Senast använd {}", at.date_naive()),
                                            ),
                                            None => l.t("Not used yet", "Inte använd än").to_string(),
                                        }
                                    }
                                }
                                ui::AccountOwner {
                                    id: format!("apple-pay-owner-{}", t.id),
                                    owner: Some(t.paid_by),
                                    disabled: busy(),
                                    on_change: move |value| async move {
                                        if let Some(payer) = value {
                                            busy.set(true);
                                            error.set(None);
                                            match api::set_wallet_token_payer(t.id, payer).await {
                                                Ok(()) => tokens.restart(),
                                                Err(e) => error.set(Some(e.to_string())),
                                            }
                                            busy.set(false);
                                        }
                                    },
                                }
                                button {
                                    class: "btn-danger btn-danger--xs",
                                    onclick: move |_| {
                                        let id = t.id;
                                        spawn(async move {
                                            let _ = revoke_wallet_token(id).await;
                                            tokens.restart();
                                        });
                                    },
                                    {l.t("Remove", "Ta bort")}
                                }
                            }
                        }
                    }
                },
                _ => rsx! {},
            }

            // ── Step 2: the automation ──────────────────────────────────
            h3 { class: "applepay__step", span { "2" } {l.t("Make the automation in Shortcuts", "Gör automationen i Genvägar")} }
            ol { class: "applepay__guide",
                li {
                    {l.t(
                        "Open the Shortcuts app, go to Automation and tap + (New Automation).",
                        "Öppna appen Genvägar, gå till Automation och tryck på + (Ny automation).",
                    )}
                }
                li {
                    {l.t(
                        "Choose Transaction (called Wallet in newer iOS), pick your cards, and choose Run Immediately.",
                        "Välj Transaktion (heter Wallet i nyare iOS), välj dina kort och välj Kör direkt.",
                    )}
                }
                li {
                    {l.t(
                        "Add the action Get Contents of URL and fill it in like this:",
                        "Lägg till åtgärden Hämta innehållet i URL (Get Contents of URL) och fyll i så här:",
                    )}
                    dl { class: "applepay__fields",
                        dt { "URL" }
                        dd { class: "applepay__copyrow",
                            code { "{endpoint}" }
                            button {
                                class: "btn-ghost btn-ghost--sm",
                                onclick: move |_| copy("url", endpoint()),
                                if copied() == Some("url") { {l.t("Copied!", "Kopierad!")} } else { {l.t("Copy", "Kopiera")} }
                            }
                        }
                        dt { {l.t("Method", "Metod")} }
                        dd { code { "POST" } }
                        dt { {l.t("Headers", "Rubriker")} }
                        dd { class: "applepay__copyrow",
                            code { "Authorization: {header_value}" }
                            if new_token().is_some() {
                                button {
                                    class: "btn-ghost btn-ghost--sm",
                                    onclick: move |_| copy("header", header_value.clone()),
                                    if copied() == Some("header") { {l.t("Copied!", "Kopierad!")} } else { {l.t("Copy", "Kopiera")} }
                                }
                            }
                        }
                        dt { {l.t("Request body", "Begärans innehåll")} }
                        dd {
                            {l.t("JSON with three fields:", "JSON med tre fält:")}
                            ul {
                                li { code { "merchant" } " → " {l.t("Shortcut Input › Merchant", "Genvägsindata › Handlare")} }
                                li { code { "amount" } " → " {l.t("Shortcut Input › Amount", "Genvägsindata › Belopp")} }
                                li { code { "card" } " → " {l.t("Shortcut Input › Card", "Genvägsindata › Kort")} }
                            }
                        }
                    }
                }
                li {
                    strong { {l.t("Optional – sort right away: ", "Valfritt – sortera direkt: ")} }
                    {l.t(
                        "add Show Alert with the text “Sort now?” (keep Show Cancel Button on), then Get Dictionary Value with the key url, then Open URLs. After paying you get a question: OK takes you straight to that purchase in Sort purchases, Cancel lets you sort it later.",
                        "lägg till Visa varning med texten ”Sortera nu?” (låt Visa Avbryt-knapp vara på), sedan Hämta ordboksvärde med nyckeln url och sist Öppna URL:er. Efter betalningen får du en fråga: OK tar dig direkt till köpet under Sortera köp, Avbryt låter dig sortera det senare.",
                    )}
                }
                li {
                    {l.t(
                        "Or, if you just want a confirmation: Get Dictionary Value with the key message, then Show Notification.",
                        "Eller, om du bara vill ha en bekräftelse: Hämta ordboksvärde med nyckeln message och sedan Visa notis.",
                    )}
                }
            }

            // ── Tailscale ───────────────────────────────────────────────
            div { class: "applepay__note",
                Icon { name: "globe" }
                p {
                    strong { "Tailscale: " }
                    {l.t(
                        "The phone has to reach the app when you pay. In the Tailscale app, turn on VPN On Demand so it connects by itself. If a purchase doesn't get through, nothing is lost: it is picked up from the bank file at the end of the month.",
                        "Telefonen måste nå appen när du betalar. Slå på VPN On Demand i Tailscale-appen så ansluter den av sig själv. Om ett köp inte kommer fram går inget förlorat: det fångas upp från bankfilen i slutet av månaden.",
                    )}
                }
            }
        }
    }
}

/// Quote a string as a JavaScript string literal.
fn serde_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '<' => out.push_str("\\u003c"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
