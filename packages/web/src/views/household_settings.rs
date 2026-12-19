use api::{get_household_info, leave_household, regenerate_invite_code};
use dioxus::prelude::*;
use ui::{use_lang, PageHeader, Panel, Tone};

#[component]
pub fn HouseholdSettings() -> Element {
    let mut info = use_server_future(get_household_info)?;
    let local = use_server_future(api::get_is_local_mode)?;
    let mut members = use_context::<ui::MembersContext>();
    let mut member_name = use_signal(String::new);
    let mut member_error = use_signal(|| None::<String>);
    let mut member_busy = use_signal(|| false);
    let add_member = move |_| async move {
        member_busy.set(true);
        member_error.set(None);
        match api::add_local_household_member(member_name()).await {
            Ok(()) => {
                member_name.set(String::new());
                if let Ok(updated) = get_household_info().await {
                    members.set(updated.members);
                }
                info.restart();
            }
            Err(e) => member_error.set(Some(e.to_string())),
        }
        member_busy.set(false);
    };
    let mut copied = use_signal(|| false);
    let mut regen_loading = use_signal(|| false);
    let mut regen_error = use_signal(|| Option::<String>::None);
    let mut override_code = use_signal(|| Option::<String>::None);
    let mut leave_loading = use_signal(|| false);
    let mut leave_error = use_signal(|| Option::<String>::None);
    let nav = use_navigator();
    let l = use_lang();

    let current_code = move || {
        override_code()
            .clone()
            .or_else(|| info().and_then(|r| r.ok()).map(|h| h.invite_code))
    };

    let on_copy = move |_| {
        if let Some(code) = current_code() {
            let _ = dioxus::document::eval(&format!(
                "navigator.clipboard.writeText('{code}').catch(()=>{{}});"
            ));
            copied.set(true);
        }
    };

    let on_regen = move |_| {
        regen_loading.set(true);
        regen_error.set(None);
        copied.set(false);
        spawn(async move {
            match regenerate_invite_code().await {
                Ok(new_code) => {
                    override_code.set(Some(new_code));
                    regen_loading.set(false);
                }
                Err(e) => {
                    regen_error.set(Some(e.to_string()));
                    regen_loading.set(false);
                }
            }
        });
    };

    let on_leave = move |_| {
        leave_loading.set(true);
        leave_error.set(None);
        spawn(async move {
            match leave_household().await {
                Ok(()) => {
                    nav.push("/household/setup");
                }
                Err(e) => {
                    leave_error.set(Some(e.to_string()));
                    leave_loading.set(false);
                }
            }
        });
    };

    rsx! {
        div {
            class: "view view--narrow",

            match info() {
                None => rsx! {
                    PageHeader { title: l.t("Household", "Hushåll") }
                    p { class: "empty-state", {l.t("Loading…", "Laddar…")} }
                },
                Some(Err(e)) => rsx! {
                    PageHeader { title: l.t("Household", "Hushåll") }
                    p { class: "form-error", "{e}" }
                },
                Some(Ok(household)) => {
                    let member_count = household.members.len();
                    rsx! {
                        PageHeader {
                            eyebrow: l.t("Household", "Hushåll"),
                            title: household.name.clone(),
                            subtitle: l.s(
                                format!(
                                    "{member_count} {} sharing this budget.",
                                    if member_count == 1 { "member" } else { "members" }
                                ),
                                format!(
                                    "{member_count} {} delar den här budgeten.",
                                    if member_count == 1 { "medlem" } else { "medlemmar" }
                                ),
                            ),
                        }

                        Panel {
                            title: l.t("Invite code", "Inbjudningskod"),
                            icon: "key",
                            tone: Tone::Butter,
                            p { class: "settings-hint",
                                {l.t(
                                    "Share this code with people you want to add to your household.",
                                    "Dela koden med dem du vill lägga till i hushållet.",
                                )}
                            }
                            div { class: "invite-code-row",
                                span { class: "invite-code", "{current_code().unwrap_or_default()}" }
                                button {
                                    class: "btn-ghost",
                                    onclick: on_copy,
                                    if copied() {
                                        {l.t("Copied!", "Kopierad!")}
                                    } else {
                                        {l.t("Copy", "Kopiera")}
                                    }
                                }
                            }
                            if let Some(err) = regen_error() {
                                p { class: "form-error", "{err}" }
                            }
                            button {
                                class: "btn-text",
                                onclick: on_regen,
                                disabled: regen_loading(),
                                if regen_loading() {
                                    {l.t("Regenerating…", "Skapar ny kod…")}
                                } else {
                                    {l.t("Regenerate code", "Skapa ny kod")}
                                }
                            }
                        }

                        Panel {
                            title: l.t("Members", "Medlemmar"),
                            icon: "users",
                            tone: Tone::Green,
                            ul { class: "member-list",
                                for member in household.members {
                                    li { class: "member-item",
                                        span { class: "member-avatar",
                                            {member.name.as_deref()
                                                .and_then(|n| n.chars().next())
                                                .map(|c| c.to_uppercase().to_string())
                                                .unwrap_or_else(|| "?".to_string())}
                                        }
                                        div { class: "member-info",
                                            span { class: "member-name",
                                                {member.name.clone().unwrap_or_else(|| l.t("Unknown", "Okänd").to_string())}
                                            }
                                            if let Some(email) = member.email {
                                                span { class: "member-email", "{email}" }
                                            }
                                        }
                                    }
                                }
                            }
                            if matches!(local(), Some(Ok(true))) {
                                div { class: "form-field",
                                    label { class: "form-label", r#for: "local-member-name",
                                        {l.t("Name for purchases and imports", "Namn för köp och importer")}
                                    }
                                    input {
                                        id: "local-member-name",
                                        class: "input-std",
                                        value: member_name(),
                                        maxlength: "80",
                                        oninput: move |e| member_name.set(e.value()),
                                    }
                                }
                                button {
                                    class: "btn-ghost",
                                    disabled: member_busy() || member_name().trim().is_empty(),
                                    onclick: add_member,
                                    {l.t("Add household member", "Lägg till hushållsmedlem")}
                                }
                                if let Some(message) = member_error() {
                                    p { class: "form-error", role: "alert", "{message}" }
                                }
                            }
                        }

                        super::apple_pay::ApplePayPanel {}

                        Panel {
                            title: l.t("Leave household", "Lämna hushållet"),
                            icon: "logout",
                            tone: Tone::Pink,
                            class: "panel--danger",
                            p { class: "settings-hint",
                                {l.t(
                                    "You will be taken to the setup screen to create or join a different household.",
                                    "Du skickas till startsidan för att skapa eller gå med i ett annat hushåll.",
                                )}
                            }
                            if let Some(err) = leave_error() {
                                p { class: "form-error", "{err}" }
                            }
                            button {
                                class: "btn-danger",
                                onclick: on_leave,
                                disabled: leave_loading(),
                                if leave_loading() {
                                    {l.t("Leaving…", "Lämnar…")}
                                } else {
                                    {l.t("Leave household", "Lämna hushållet")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
