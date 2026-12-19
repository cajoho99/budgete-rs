//! Rules: "always sort purchases that contain <text> as <category>".

use api::models::{Category, CategoryRule};
use api::{apply_rules_to_unsorted, create_rule, delete_rule, list_categories, list_rules};
use dioxus::prelude::*;
use ui::{use_lang, CategoryBadge, CategorySelect, Icon, PageHeader, Panel, Tone};
use uuid::Uuid;

#[component]
pub fn Rules() -> Element {
    let l = use_lang();
    let mut rules_res = use_resource(list_rules);
    let categories_res = use_resource(list_categories);

    let mut pattern = use_signal(String::new);
    let mut category: Signal<Option<Uuid>> = use_signal(|| None);
    let mut recipient: Signal<Option<Uuid>> = use_signal(|| None);
    let mut editing = use_signal(|| false);
    let mut form_error: Signal<Option<String>> = use_signal(|| None);
    let mut applying = use_signal(|| false);
    let mut applied: Signal<Option<String>> = use_signal(|| None);

    let categories: Vec<Category> = categories_res().and_then(|r| r.ok()).unwrap_or_default();

    let on_create = move |_| async move {
        form_error.set(None);
        let text = pattern().trim().to_string();
        let Some(cat) = category() else {
            form_error.set(Some(
                l.t("Choose a category.", "Välj en kategori.").to_string(),
            ));
            return;
        };
        if text.is_empty() {
            form_error.set(Some(
                l.t("Write some text to match.", "Skriv någon text att matcha.")
                    .to_string(),
            ));
            return;
        }
        match create_rule(text, cat, recipient()).await {
            Ok(_) => {
                pattern.set(String::new());
                category.set(None);
                recipient.set(None);
                editing.set(false);
                rules_res.restart();
            }
            Err(e) => form_error.set(Some(e.to_string())),
        }
    };

    let on_apply = move |_| async move {
        applying.set(true);
        applied.set(Some(match apply_rules_to_unsorted().await {
            Ok(0) => l
                .t(
                    "No unsorted purchases matched a rule.",
                    "Inga osorterade köp matchade en regel.",
                )
                .to_string(),
            Ok(1) => l.t("1 purchase sorted.", "1 köp sorterat.").to_string(),
            Ok(n) => l.s(
                format!("{n} purchases sorted."),
                format!("{n} köp sorterade."),
            ),
            Err(e) => e.to_string(),
        }));
        applying.set(false);
    };

    rsx! {
        div { class: "view rules-view",
            PageHeader {
                eyebrow: l.t("Sort automatically", "Sortera automatiskt"),
                title: l.t("Rules", "Regler"),
                subtitle: l.t(
                    "When a purchase's description contains the text, it is sorted into the category straight away. The longest matching text wins.",
                    "När ett köps beskrivning innehåller texten sorteras det direkt i kategorin. Den längsta texten som matchar vinner.",
                ),
                button { class: "btn-ghost", disabled: applying(), onclick: on_apply,
                    Icon { name: "tag" }
                    {l.t("Apply to unsorted now", "Använd på osorterade nu")}
                }
            }
            if let Some(msg) = applied() {
                p { class: "rule-saved", role: "status", "{msg}" }
            }

            div { class: "rules-layout",
                Panel { title: if editing() { l.t("Edit rule", "Ändra regel") } else { l.t("New rule", "Ny regel") }, icon: "plus", tone: Tone::Green,
                    div { class: "form-field",
                        label { class: "form-label", r#for: "rule-pattern",
                            {l.t("When the description contains", "När beskrivningen innehåller")}
                        }
                        input {
                            id: "rule-pattern",
                            r#type: "text",
                            class: "input-std input-std--full",
                            placeholder: l.t("e.g. netflix", "t.ex. netflix"),
                            value: pattern(),
                            readonly: editing(),
                            oninput: move |e| pattern.set(e.value()),
                        }
                    }
                    div { class: "form-field",
                        label { class: "form-label", r#for: "rule-category", {l.t("sort it as", "sortera som")} }
                        CategorySelect {
                            id: "rule-category",
                            class: "input-std input-std--full",
                            categories: categories.clone(),
                            value: category(),
                            on_change: move |v| category.set(v),
                        }
                    }
                    ui::RecipientSelect {
                        id: "rule-recipient",
                        value: recipient(),
                        on_change: move |value| recipient.set(value),
                    }
                    if let Some(err) = form_error() {
                        p { class: "form-error", "{err}" }
                    }
                    div { class: "btn-actions",
                        button { class: "btn-primary", onclick: on_create,
                            {if editing() { l.t("Save rule", "Spara regel") } else { l.t("Create rule", "Skapa regel") }}
                        }
                        if editing() {
                            button { class: "btn-ghost", onclick: move |_| {
                                pattern.set(String::new());
                                category.set(None);
                                recipient.set(None);
                                editing.set(false);
                                form_error.set(None);
                            }, {l.t("Cancel", "Avbryt")} }
                        }
                    }
                    p { class: "field-hint",
                        {l.t(
                            "Tip: after sorting a purchase on the Sort page you can create a rule with one click.",
                            "Tips: när ni sorterat ett köp på sidan Sortera kan ni skapa en regel med ett klick.",
                        )}
                    }
                }

                Panel { title: l.t("Your rules", "Era regler"), icon: "list", tone: Tone::Ice,
                    match rules_res() {
                        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                        Some(Err(e)) => rsx! { p { class: "text-error", "{e}" } },
                        Some(Ok(rules)) if rules.is_empty() => rsx! {
                            p { class: "empty-state",
                                {l.t(
                                    "No rules yet. Create one here or from the Sort page.",
                                    "Inga regler än. Skapa en här eller från sidan Sortera.",
                                )}
                            }
                        },
                        Some(Ok(rules)) => rsx! {
                            ul { class: "rules-list",
                                for rule in rules {
                                    RuleRow {
                                        key: "{rule.id}",
                                        rule,
                                        on_edit: move |rule: CategoryRule| {
                                            pattern.set(rule.pattern);
                                            category.set(Some(rule.category.id));
                                            recipient.set(rule.for_user);
                                            form_error.set(None);
                                            editing.set(true);
                                        },
                                        on_deleted: move |_| rules_res.restart(),
                                    }
                                }
                            }
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn RuleRow(
    rule: CategoryRule,
    on_edit: EventHandler<CategoryRule>,
    on_deleted: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let id = rule.id;
    let recipient = ui::member_name(&ui::use_members(), rule.for_user)
        .unwrap_or_else(|| l.t("Shared", "Gemensam").to_string());
    rsx! {
        li { class: "rules-list__row",
            span { class: "rules-list__pattern", "\u{201c}{rule.pattern}\u{201d}" }
            span { class: "rules-list__arrow", "aria-hidden": "true", "→" }
            CategoryBadge { category: rule.category.clone() }
            span { class: "rules-list__recipient", "{recipient}" }
            button {
                class: "btn-text",
                onclick: move |_| on_edit.call(rule.clone()),
                {l.t("Edit", "Ändra")}
            }
            button {
                class: "btn-danger btn-danger--xs rules-list__delete",
                title: l.t("Delete rule", "Ta bort regel"),
                onclick: move |_| async move {
                    if delete_rule(id).await.is_ok() {
                        on_deleted.call(());
                    }
                },
                {l.t("Delete", "Ta bort")}
            }
        }
    }
}
