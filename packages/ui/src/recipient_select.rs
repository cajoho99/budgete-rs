use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub fn RecipientSelect(
    id: String,
    value: Option<Uuid>,
    on_change: EventHandler<Option<Uuid>>,
) -> Element {
    let l = crate::use_lang();
    let members = crate::use_members();
    rsx! {
        div { class: "form-field",
            label { class: "form-label", r#for: "{id}", {l.t("For whom?", "För vem?")} }
            select {
                id: "{id}",
                class: "input-std input-std--full",
                onchange: move |e| on_change.call(Uuid::parse_str(&e.value()).ok()),
                option { value: "", selected: value.is_none(), {l.t("Shared", "Gemensam")} }
                for member in members {
                    option { key: "{member.id}", value: "{member.id}", selected: value == Some(member.id), "{member.short_name()}" }
                }
            }
        }
    }
}
