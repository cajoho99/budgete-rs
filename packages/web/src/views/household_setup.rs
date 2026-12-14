use api::{create_household, join_household};
use dioxus::prelude::*;
use ui::{use_lang, Tile, Tone};

use super::login::{BrandMark, LangSwitch};

#[component]
pub fn HouseholdSetup() -> Element {
    let mut create_name = use_signal(String::new);
    let mut join_code = use_signal(String::new);
    let mut error = use_signal(|| Option::<String>::None);
    let mut loading = use_signal(|| false);
    let nav = use_navigator();
    let l = use_lang();

    let on_create = move |_| {
        let name = create_name().trim().to_string();
        if name.is_empty() {
            error.set(Some(
                l.t(
                    "Please enter a household name.",
                    "Ange ett namn på hushållet.",
                )
                .into(),
            ));
            return;
        }
        loading.set(true);
        error.set(None);
        spawn(async move {
            match create_household(name).await {
                Ok(()) => {
                    nav.push("/");
                }
                Err(e) => {
                    error.set(Some(e.to_string()));
                    loading.set(false);
                }
            }
        });
    };

    let on_join = move |_| {
        let code = join_code().trim().to_uppercase();
        if code.is_empty() {
            error.set(Some(
                l.t("Please enter an invite code.", "Ange en inbjudningskod.")
                    .into(),
            ));
            return;
        }
        loading.set(true);
        error.set(None);
        spawn(async move {
            match join_household(code).await {
                Ok(()) => {
                    nav.push("/");
                }
                Err(e) => {
                    error.set(Some(e.to_string()));
                    loading.set(false);
                }
            }
        });
    };

    rsx! {
        div {
            class: "setup-page",
            div {
                class: "setup-container",
                div { class: "setup-brand",
                    BrandMark {}
                    LangSwitch {}
                }
                p { class: "setup-eyebrow", {l.t("Welcome", "Välkommen")} }
                h1 { class: "setup-title", {l.t("Set up your household", "Skapa ditt hushåll")} }
                p { class: "setup-sub",
                    {l.t(
                        "Households let you share budgets with your family or housemates.",
                        "Med ett hushåll delar du budgeten med familjen eller de du bor med.",
                    )}
                }

                if let Some(err) = error() {
                    p { class: "form-error setup-error", "{err}" }
                }

                div { class: "setup-cards",
                    div { class: "setup-card",
                        div { class: "setup-card__head",
                            Tile { icon: "plus", tone: Tone::Green }
                            h2 { class: "setup-card__title",
                                {l.t("Create a new household", "Skapa ett nytt hushåll")}
                            }
                        }
                        p { class: "setup-card__desc",
                            {l.t(
                                "Start fresh — you'll get an invite code to share with others.",
                                "Börja från noll — du får en inbjudningskod att dela med andra.",
                            )}
                        }
                        div { class: "form-field",
                            label { class: "form-label", {l.t("Household name", "Hushållets namn")} }
                            input {
                                class: "input-std input-std--full input-std--mb",
                                r#type: "text",
                                placeholder: l.t("e.g. The Smiths", "t.ex. Familjen Andersson"),
                                value: create_name(),
                                oninput: move |e| create_name.set(e.value()),
                                disabled: loading(),
                            }
                        }
                        button {
                            class: "btn-primary btn-primary--full",
                            onclick: on_create,
                            disabled: loading(),
                            if loading() {
                                {l.t("Creating…", "Skapar…")}
                            } else {
                                {l.t("Create household", "Skapa hushåll")}
                            }
                        }
                    }

                    div { class: "setup-divider",
                        span { {l.t("or", "eller")} }
                    }

                    div { class: "setup-card",
                        div { class: "setup-card__head",
                            Tile { icon: "users", tone: Tone::Pink }
                            h2 { class: "setup-card__title",
                                {l.t("Join an existing household", "Gå med i ett befintligt hushåll")}
                            }
                        }
                        p { class: "setup-card__desc",
                            {l.t(
                                "Enter the invite code shared with you.",
                                "Ange inbjudningskoden du har fått.",
                            )}
                        }
                        div { class: "form-field",
                            label { class: "form-label", {l.t("Invite code", "Inbjudningskod")} }
                            input {
                                class: "input-std input-std--full input-std--mb",
                                r#type: "text",
                                placeholder: l.t("e.g. A3F2-8BD1", "t.ex. A3F2-8BD1"),
                                value: join_code(),
                                oninput: move |e| join_code.set(e.value()),
                                disabled: loading(),
                            }
                        }
                        button {
                            class: "btn-primary btn-primary--full",
                            onclick: on_join,
                            disabled: loading(),
                            if loading() {
                                {l.t("Joining…", "Går med…")}
                            } else {
                                {l.t("Join household", "Gå med")}
                            }
                        }
                    }
                }
            }
        }
    }
}
