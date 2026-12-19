use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub fn AccountOwner(
    id: String,
    owner: Option<Uuid>,
    on_change: EventHandler<Option<Uuid>>,
    #[props(default)] allow_unknown: bool,
    #[props(default)] disabled: bool,
) -> Element {
    let l = crate::use_lang();
    let members = crate::use_members();
    rsx! {
        div { class: "form-field",
            label { class: "form-label", r#for: "{id}", {l.t("Whose card or account?", "Vems kort eller konto?")} }
            select {
                id: "{id}",
                class: "input-std input-std--full",
                disabled: disabled || members.is_empty(),
                onchange: move |e| on_change.call(Uuid::parse_str(&e.value()).ok()),
                if allow_unknown {
                    option { value: "", selected: owner.is_none(), {l.t("Unknown or mixed", "Okänt eller blandat")} }
                } else if members.is_empty() {
                    option { value: "", {l.t("Loading household members…", "Laddar hushållets medlemmar…")} }
                }
                for member in members.iter() {
                    option { key: "{member.id}", value: "{member.id}", selected: owner == Some(member.id), "{member.short_name()}" }
                }
            }
        }
    }
}
