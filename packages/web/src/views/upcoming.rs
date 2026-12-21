//! Upcoming payments on the home page: recurring charges predicted from
//! history, plus payments added manually by the household.

use api::models::{Cadence, Category, PlannedPayment, RecurringCharge};
use api::{
    create_planned_payment, delete_planned_payment, get_recurring_charges, list_categories,
    list_planned_payments,
};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_kr, use_lang, CategorySelect, Icon, Lang, Panel, Tone};

use super::budget::parse_amount;
use super::recurring::cadence_label;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
enum UpcomingSource {
    /// Predicted from past charges at this cadence.
    History(Cadence),
    /// Added by hand; holds the id needed to remove it.
    Manual(Uuid),
}

#[derive(Debug, Clone)]
struct UpcomingItem {
    name: String,
    amount: Decimal,
    date: NaiveDate,
    category: Option<Category>,
    source: UpcomingSource,
}

fn build_upcoming(planned: &[PlannedPayment], recurring: &[RecurringCharge]) -> Vec<UpcomingItem> {
    let mut items: Vec<UpcomingItem> = Vec::new();
    for p in planned {
        items.push(UpcomingItem {
            name: p.description.clone(),
            amount: p.amount,
            date: p.due_date,
            category: p.category.clone(),
            source: UpcomingSource::Manual(p.id),
        });
    }
    for c in recurring.iter().filter(|c| c.active) {
        items.push(UpcomingItem {
            name: c.name.clone(),
            amount: c.last_amount,
            date: c.next_expected,
            category: c.category.clone(),
            source: UpcomingSource::History(c.cadence),
        });
    }
    items.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.name.cmp(&b.name)));
    items
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn short_date(l: Lang, date: NaiveDate) -> String {
    let month: String = l.month_name(date.month()).chars().take(3).collect();
    let month = if l == Lang::En {
        capitalize(&month)
    } else {
        month
    };
    format!("{} {month}", date.day())
}

#[component]
pub fn UpcomingPaymentsPanel() -> Element {
    let l = use_lang();
    let mut planned_res = use_resource(list_planned_payments);
    let recurring_res = use_resource(get_recurring_charges);
    let categories_res = use_resource(list_categories);
    let categories: Vec<Category> = categories_res()
        .and_then(|r| r.ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|c| !c.ignored)
        .collect();

    let mut show_form = use_signal(|| false);
    let mut description = use_signal(String::new);
    let mut amount = use_signal(String::new);
    let mut due_date = use_signal(String::new);
    let mut category: Signal<Option<Uuid>> = use_signal(|| None);
    let mut saving = use_signal(|| false);
    let mut error: Signal<Option<String>> = use_signal(|| None);

    let planned = planned_res().and_then(|r| r.ok()).unwrap_or_default();
    let recurring = recurring_res().and_then(|r| r.ok()).unwrap_or_default();
    let items = build_upcoming(&planned, &recurring);
    let total: Decimal = items.iter().map(|i| i.amount).sum();
    let today = chrono::Local::now().date_naive();

    let save = move |_| {
        let name = description().trim().to_string();
        if name.is_empty() {
            error.set(Some(
                l.t("Give the payment a name.", "Ge betalningen ett namn.")
                    .to_string(),
            ));
            return;
        }
        let value = parse_amount(&amount()).unwrap_or_default();
        if value <= Decimal::ZERO {
            error.set(Some(
                l.t("Write an amount above 0.", "Skriv ett belopp över 0.")
                    .to_string(),
            ));
            return;
        }
        let Ok(date) = NaiveDate::parse_from_str(due_date().trim(), "%Y-%m-%d") else {
            error.set(Some(
                l.t("Pick a due date.", "Välj ett förfallodatum.")
                    .to_string(),
            ));
            return;
        };
        let cat = category();
        error.set(None);
        spawn(async move {
            saving.set(true);
            match create_planned_payment(name, value, date, cat).await {
                Ok(()) => {
                    description.set(String::new());
                    amount.set(String::new());
                    due_date.set(String::new());
                    category.set(None);
                    show_form.set(false);
                    planned_res.restart();
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    rsx! {
        Panel {
            title: l.t("Upcoming payments", "Kommande betalningar"),
            icon: "calendar",
            tone: Tone::Butter,
            class: "upcoming-panel",
            actions: rsx! {
                button {
                    class: "btn-ghost btn-ghost--sm",
                    onclick: move |_| show_form.set(!show_form()),
                    Icon { name: if show_form() { "x" } else { "plus" } }
                    if show_form() {
                        {l.t("Cancel", "Avbryt")}
                    } else {
                        {l.t("Add payment", "Lägg till betalning")}
                    }
                }
            },
            p { class: "insights-hint",
                {l.t(
                    "Recurring charges predicted from your history, plus anything you add yourself.",
                    "Återkommande dragningar förutspådda från er historik, plus allt ni lägger till själva.",
                )}
            }

            if show_form() {
                div { class: "upcoming-form",
                    div { class: "form-row",
                        div { class: "form-field upcoming-form__name",
                            label { class: "form-label", r#for: "upcoming-name",
                                {l.t("Payment", "Betalning")}
                            }
                            input {
                                id: "upcoming-name",
                                class: "input-std input-std--full",
                                r#type: "text",
                                placeholder: l.t("e.g. Car insurance", "t.ex. Bilförsäkring"),
                                value: description(),
                                oninput: move |e| description.set(e.value()),
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", r#for: "upcoming-amount",
                                {l.t("Amount", "Belopp")}
                            }
                            input {
                                id: "upcoming-amount",
                                class: "input-std",
                                r#type: "text",
                                inputmode: "numeric",
                                placeholder: "kr",
                                value: amount(),
                                oninput: move |e| amount.set(e.value()),
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", r#for: "upcoming-date",
                                {l.t("Due date", "Förfallodatum")}
                            }
                            input {
                                id: "upcoming-date",
                                class: "input-std",
                                r#type: "date",
                                value: due_date(),
                                oninput: move |e| due_date.set(e.value()),
                            }
                        }
                    }
                    div { class: "form-field",
                        label { class: "form-label", {l.t("Category (optional)", "Kategori (valfritt)")} }
                        CategorySelect {
                            categories: categories.clone(),
                            value: category(),
                            parents_selectable: true,
                            empty_label: l.t("No category", "Ingen kategori").to_string(),
                            on_change: move |v| category.set(v),
                        }
                    }
                    if let Some(err) = error() {
                        p { class: "form-error", "{err}" }
                    }
                    div { class: "btn-actions",
                        button { class: "btn-primary", disabled: saving(), onclick: save,
                            if saving() {
                                {l.t("Saving…", "Sparar…")}
                            } else {
                                {l.t("Add payment", "Lägg till betalning")}
                            }
                        }
                    }
                }
            }

            if items.is_empty() {
                p { class: "empty-state",
                    {l.t(
                        "Nothing upcoming yet. Add a payment yourself, or recurring charges show up here once they are detected.",
                        "Inget kommande än. Lägg till en betalning själv, eller så dyker återkommande dragningar upp här när de upptäckts.",
                    )}
                }
            } else {
                ul { class: "upcoming-list",
                    for item in items.iter() {
                        {
                            let key = format!(
                                "{}-{}-{}",
                                item.name,
                                item.date,
                                match item.source {
                                    UpcomingSource::Manual(id) => id.to_string(),
                                    UpcomingSource::History(_) => "history".to_string(),
                                }
                            );
                            let overdue = item.date < today;
                            let source_label = match item.source {
                                UpcomingSource::History(cadence) => l.s(
                                    format!("From history · {}", cadence_label(l, cadence)),
                                    format!("Från historiken · {}", cadence_label(l, cadence)),
                                ),
                                UpcomingSource::Manual(_) => {
                                    l.t("Added manually", "Tillagt manuellt").to_string()
                                }
                            };
                            let manual_id = match item.source {
                                UpcomingSource::Manual(id) => Some(id),
                                UpcomingSource::History(_) => None,
                            };
                            rsx! {
                                li { key: "{key}", class: if overdue { "upcoming-row upcoming-row--overdue" } else { "upcoming-row" },
                                    span { class: "upcoming-row__date", "{short_date(l, item.date)}" }
                                    div { class: "upcoming-row__main",
                                        p { class: "upcoming-row__name", "{item.name}" }
                                        p { class: "upcoming-row__meta",
                                            "{source_label}"
                                            if let Some(cat) = item.category.as_ref() {
                                                " · "
                                                span { class: "envelope__dot", style: "background: {cat.color};" }
                                                "{cat.name}"
                                            }
                                        }
                                    }
                                    span { class: "upcoming-row__amount", "{fmt_kr(item.amount)}" }
                                    if let Some(id) = manual_id {
                                        button {
                                            class: "upcoming-row__remove",
                                            title: l.t("Remove", "Ta bort"),
                                            "aria-label": l.t("Remove", "Ta bort"),
                                            onclick: move |_| async move {
                                                if delete_planned_payment(id).await.is_ok() {
                                                    planned_res.restart();
                                                }
                                            },
                                            Icon { name: "x" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if items.len() > 1 {
                    div { class: "upcoming-total",
                        span { {l.t("Expected in total", "Förväntat totalt")} }
                        strong { "{fmt_kr(total)}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_manual_and_history_items_by_due_date() {
        let date = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        let planned = vec![PlannedPayment {
            id: Uuid::from_u128(1),
            description: "Car insurance".to_string(),
            amount: "1200".parse().unwrap(),
            due_date: date(7, 1),
            category: None,
        }];
        let recurring = vec![RecurringCharge {
            name: "Netflix".to_string(),
            category: None,
            cadence: Cadence::Monthly,
            typical_amount: "129".parse().unwrap(),
            last_amount: "129".parse().unwrap(),
            last_date: date(6, 3),
            next_expected: date(7, 3),
            monthly_cost: "129".parse().unwrap(),
            occurrences: 6,
            price_change: None,
            active: true,
        }];
        let items = build_upcoming(&planned, &recurring);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Car insurance");
        assert_eq!(items[1].name, "Netflix");
    }
}
