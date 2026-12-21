use api::models::Category;
use dioxus::prelude::*;
use uuid::Uuid;

use crate::use_lang;

/// A `<select>` of the household's categories, grouped under their parent.
///
/// - `parents_selectable = false` (default): only subcategories can be picked,
///   shown in one `<optgroup>` per parent, like the classify card.
/// - `parents_selectable = true`: a parent can be picked too (it then covers
///   all its subcategories); subcategories follow it, indented.
#[component]
pub fn CategorySelect(
    categories: Vec<Category>,
    value: Option<Uuid>,
    on_change: EventHandler<Option<Uuid>>,
    #[props(default)] parents_selectable: bool,
    #[props(into, default)] id: Option<String>,
    #[props(into, default = "input-std".to_string())] class: String,
    /// Label for the empty option; defaults to "Choose category…".
    #[props(into, default)]
    empty_label: Option<String>,
) -> Element {
    let l = use_lang();
    let empty_label =
        empty_label.unwrap_or_else(|| l.t("Choose category…", "Välj kategori…").to_string());
    let parents: Vec<&Category> = categories
        .iter()
        .filter(|c| c.parent_id.is_none())
        .collect();
    let subs_of = |pid: Uuid| -> Vec<Category> {
        categories
            .iter()
            .filter(|c| c.parent_id == Some(pid))
            .cloned()
            .collect()
    };

    rsx! {
        select {
            id,
            class,
            "aria-label": l.t("Category", "Kategori"),
            onchange: move |e| on_change.call(Uuid::parse_str(&e.value()).ok()),
            option { value: "", selected: value.is_none(), "{empty_label}" }
            for p in parents {
                {
                    let subs = subs_of(p.id);
                    if parents_selectable {
                        rsx! {
                            option { key: "{p.id}", value: "{p.id}", selected: value == Some(p.id), "{p.name}" }
                            for s in subs {
                                option { key: "{s.id}", value: "{s.id}", selected: value == Some(s.id),
                                    "\u{a0}\u{a0}\u{a0}{s.name}"
                                }
                            }
                        }
                    } else if subs.is_empty() {
                        rsx! {}
                    } else {
                        rsx! {
                            optgroup { key: "{p.id}", label: "{p.name}",
                                for s in subs {
                                    option { key: "{s.id}", value: "{s.id}", selected: value == Some(s.id), "{s.name}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
