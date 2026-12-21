//! Savings goals: what the household is saving up for, with progress from
//! the money sorted into a category or tagged with a project.

use api::models::{Category, GoalInput, Group, SavingsGoal};
use api::{create_goal, delete_goal, list_categories, list_goals, list_groups, update_goal};
use chrono::{Local, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::budget::{monthly_needed, used_fraction};
use ui::{fmt_date_lang, fmt_kr, use_lang, CategorySelect, Icon, PageHeader, Panel, Tone};
use uuid::Uuid;

use super::budget::parse_amount;
use crate::Route;

/// What a goal's progress is read from.
#[derive(Clone, Copy, PartialEq)]
enum LinkKind {
    None,
    Category,
    Project,
}

/// Progress as a whole percentage for the meter (0–100).
fn progress_pct(saved: Decimal, target: Decimal) -> f64 {
    (used_fraction(saved.max(Decimal::ZERO), target) * 100.0).clamp(0.0, 100.0)
}

#[component]
pub fn Goals() -> Element {
    let l = use_lang();
    let mut goals_res = use_resource(list_goals);
    let categories_res = use_resource(list_categories);
    let groups_res = use_resource(list_groups);

    // Form: `editing` is the goal being changed, `None` while creating.
    let mut editing: Signal<Option<Uuid>> = use_signal(|| None);
    let mut name = use_signal(String::new);
    let mut target = use_signal(String::new);
    let mut target_date = use_signal(String::new);
    let mut start_date = use_signal(String::new);
    let mut link = use_signal(|| LinkKind::None);
    let mut category: Signal<Option<Uuid>> = use_signal(|| None);
    let mut group: Signal<Option<Uuid>> = use_signal(|| None);
    let mut error: Signal<Option<String>> = use_signal(|| None);
    let mut saving = use_signal(|| false);

    let mut reset_form = move || {
        editing.set(None);
        name.set(String::new());
        target.set(String::new());
        target_date.set(String::new());
        start_date.set(String::new());
        link.set(LinkKind::None);
        category.set(None);
        group.set(None);
        error.set(None);
    };

    let mut start_edit = move |g: SavingsGoal| {
        editing.set(Some(g.id));
        name.set(g.name.clone());
        target.set(g.target_amount.round().normalize().to_string());
        target_date.set(g.target_date.map(|d| d.to_string()).unwrap_or_default());
        start_date.set(g.start_date.to_string());
        let (kind, cat, grp) = match (&g.category, &g.group) {
            (Some(c), _) => (LinkKind::Category, Some(c.id), None),
            (_, Some(p)) => (LinkKind::Project, None, Some(p.id)),
            _ => (LinkKind::None, None, None),
        };
        link.set(kind);
        category.set(cat);
        group.set(grp);
        error.set(None);
    };

    let save = move |_| async move {
        error.set(None);
        let parse_date = |s: String| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok();
        let amount = parse_amount(&target()).filter(|a| *a > Decimal::ZERO);
        let Some(amount) = amount else {
            error.set(Some(
                l.t(
                    "Write a target amount above 0.",
                    "Skriv ett målbelopp över 0.",
                )
                .to_string(),
            ));
            return;
        };
        let input = GoalInput {
            name: name().trim().to_string(),
            target_amount: amount,
            target_date: parse_date(target_date()),
            category_id: category().filter(|_| link() == LinkKind::Category),
            group_id: group().filter(|_| link() == LinkKind::Project),
            start_date: parse_date(start_date()),
        };
        if input.name.is_empty() {
            error.set(Some(
                l.t("Give the goal a name.", "Ge målet ett namn.")
                    .to_string(),
            ));
            return;
        }
        saving.set(true);
        let result = match editing() {
            Some(id) => update_goal(id, input).await,
            None => create_goal(input).await,
        };
        saving.set(false);
        match result {
            Ok(()) => {
                reset_form();
                goals_res.restart();
            }
            Err(e) => error.set(Some(e.to_string())),
        }
    };

    let categories: Vec<Category> = categories_res().and_then(|r| r.ok()).unwrap_or_default();
    let groups: Vec<Group> = groups_res().and_then(|r| r.ok()).unwrap_or_default();
    let today = Local::now().date_naive();

    rsx! {
        div { class: "view goals-view",
            PageHeader {
                eyebrow: l.t("Save up for something", "Spara till något"),
                title: l.t("Savings goals", "Sparmål"),
                subtitle: l.t(
                    "Set a target and see how close you are. Progress comes from the money you sort into the goal's category or tag with its project.",
                    "Sätt ett mål och se hur nära ni är. Framstegen kommer från pengarna ni sorterar i målets kategori eller taggar med dess projekt.",
                ),
            }

            div { class: "goals-layout",
                div { class: "goals-list",
                    match goals_res() {
                        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                        Some(Err(e)) => rsx! { p { class: "text-error", "{e}" } },
                        Some(Ok(goals)) if goals.is_empty() => rsx! {
                            div { class: "projects-empty",
                                span { class: "tile tone-butter", Icon { name: "heart" } }
                                p {
                                    {l.t(
                                        "No goals yet. A trip, a new sofa, a buffer for rainy days – add your first one.",
                                        "Inga mål än. En resa, en ny soffa, en buffert för oförutsedda utgifter – lägg till ert första.",
                                    )}
                                }
                            }
                        },
                        Some(Ok(goals)) => rsx! {
                            for g in goals {
                                GoalCard {
                                    key: "{g.id}",
                                    goal: g.clone(),
                                    today,
                                    on_edit: move |_| start_edit(g.clone()),
                                    on_deleted: move |_| {
                                        reset_form();
                                        goals_res.restart();
                                    },
                                }
                            }
                        },
                    }
                }

                Panel {
                    title: if editing().is_some() { l.t("Change goal", "Ändra mål") } else { l.t("New goal", "Nytt mål") },
                    icon: if editing().is_some() { "pencil" } else { "plus" },
                    tone: Tone::Butter,
                    class: "goal-form",
                    div { class: "form-field",
                        label { class: "form-label", r#for: "goal-name", {l.t("What are you saving for?", "Vad sparar ni till?")} }
                        input {
                            id: "goal-name",
                            class: "input-std input-std--full",
                            r#type: "text",
                            placeholder: l.t("e.g. Italy trip", "t.ex. Italienresa"),
                            value: name(),
                            oninput: move |e| name.set(e.value()),
                        }
                    }
                    div { class: "form-row",
                        div { class: "form-field",
                            label { class: "form-label", r#for: "goal-target", {l.t("Target", "Mål")} }
                            input {
                                id: "goal-target",
                                class: "input-std",
                                r#type: "text",
                                inputmode: "numeric",
                                placeholder: "kr",
                                value: target(),
                                oninput: move |e| target.set(e.value()),
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", r#for: "goal-date", {l.t("By (optional)", "Till (valfritt)")} }
                            input {
                                id: "goal-date",
                                class: "input-std",
                                r#type: "date",
                                value: target_date(),
                                oninput: move |e| target_date.set(e.value()),
                            }
                        }
                    }
                    div { class: "form-field",
                        span { class: "form-label", {l.t("Count money from", "Räkna pengar från")} }
                        div { class: "goal-form__link", role: "radiogroup",
                            for (kind, label) in [
                                (LinkKind::Category, l.t("A category", "En kategori")),
                                (LinkKind::Project, l.t("A project", "Ett projekt")),
                                (LinkKind::None, l.t("Nothing yet", "Inget än")),
                            ] {
                                label { class: "checkbox-row checkbox-row--sm",
                                    input {
                                        r#type: "radio",
                                        name: "goal-link",
                                        checked: link() == kind,
                                        oninput: move |_| link.set(kind),
                                    }
                                    span { "{label}" }
                                }
                            }
                        }
                        match link() {
                            LinkKind::Category => rsx! {
                                CategorySelect {
                                    class: "input-std input-std--full",
                                    categories: categories.clone(),
                                    value: category(),
                                    parents_selectable: true,
                                    on_change: move |v| category.set(v),
                                }
                                p { class: "field-hint",
                                    {l.t(
                                        "Categorize the outgoing transfer (negative) here or in a subcategory to increase progress. Categorize money moved back (positive) here to reduce progress.",
                                        "Sortera den utgående överföringen (negativ) här eller i en underkategori för att öka sparandet. Sortera pengar som förs tillbaka (positiva) här för att minska sparandet.",
                                    )}
                                }
                            },
                            LinkKind::Project => rsx! {
                                select {
                                    class: "input-std input-std--full",
                                    "aria-label": l.t("Project", "Projekt"),
                                    onchange: move |e| group.set(Uuid::parse_str(&e.value()).ok()),
                                    option { value: "", selected: group().is_none(), {l.t("Choose project…", "Välj projekt…")} }
                                    for p in groups.iter() {
                                        option { key: "{p.id}", value: "{p.id}", selected: group() == Some(p.id), "{p.name}" }
                                    }
                                }
                                p { class: "field-hint",
                                    {l.t(
                                        "Tag the money you put aside with this project. ",
                                        "Tagga pengarna ni lägger undan med det här projektet. ",
                                    )}
                                    Link { to: Route::Projects {}, {l.t("Manage projects", "Hantera projekt")} }
                                }
                            },
                            LinkKind::None => rsx! {
                                p { class: "field-hint",
                                    {l.t(
                                        "Without a category or project the goal can't track progress yet.",
                                        "Utan kategori eller projekt kan målet inte följa framstegen än.",
                                    )}
                                }
                            },
                        }
                    }
                    if link() != LinkKind::None {
                        div { class: "form-field",
                            label { class: "form-label", r#for: "goal-start", {l.t("Count from (optional)", "Räkna från (valfritt)")} }
                            input {
                                id: "goal-start",
                                class: "input-std",
                                r#type: "date",
                                value: start_date(),
                                oninput: move |e| start_date.set(e.value()),
                            }
                            p { class: "field-hint", {l.t("Empty means from today.", "Tomt betyder från i dag.")} }
                        }
                    }
                    if let Some(err) = error() {
                        p { class: "form-error", "{err}" }
                    }
                    div { class: "btn-actions",
                        button { class: "btn-primary", disabled: saving(), onclick: save,
                            if editing().is_some() { {l.t("Save", "Spara")} } else { {l.t("Add goal", "Lägg till mål")} }
                        }
                        if editing().is_some() {
                            button { class: "btn-ghost", onclick: move |_| reset_form(), {l.t("Cancel", "Avbryt")} }
                        }
                    }
                }
            }
            super::streaks::StreakGoals {}
        }
    }
}

#[component]
fn GoalCard(
    goal: SavingsGoal,
    today: NaiveDate,
    on_edit: EventHandler<()>,
    on_deleted: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let g = goal;
    let id = g.id;
    let remaining = g.target_amount - g.saved;
    let reached = remaining <= Decimal::ZERO;
    let pct = progress_pct(g.saved, g.target_amount);
    let per_month = monthly_needed(remaining, today, g.target_date).filter(|_| !reached);
    let source = match (&g.category, &g.group) {
        (Some(c), _) => Some(l.s(
            format!("Category: {}", c.name),
            format!("Kategori: {}", c.name),
        )),
        (_, Some(p)) => Some(l.s(
            format!("Project: {}", p.name),
            format!("Projekt: {}", p.name),
        )),
        _ => None,
    };

    rsx! {
        article { class: if reached { "goal-card goal-card--reached" } else { "goal-card" },
            header { class: "goal-card__head",
                h2 { class: "goal-card__name", "{g.name}" }
                div { class: "goal-card__actions",
                    button {
                        class: "btn-ghost btn-ghost--xs",
                        onclick: move |_| on_edit.call(()),
                        {l.t("Edit", "Redigera")}
                    }
                    button {
                        class: "btn-danger btn-danger--xs",
                        onclick: move |_| async move {
                            if delete_goal(id).await.is_ok() {
                                on_deleted.call(());
                            }
                        },
                        {l.t("Delete", "Ta bort")}
                    }
                }
            }
            p { class: "goal-card__amounts",
                strong { "{fmt_kr(g.saved.max(Decimal::ZERO))}" }
                {l.s(format!(" of {}", fmt_kr(g.target_amount)), format!(" av {}", fmt_kr(g.target_amount)))}
            }
            div {
                class: "budget-meter",
                role: "progressbar",
                "aria-valuenow": "{pct:.0}",
                "aria-valuemin": "0",
                "aria-valuemax": "100",
                div { class: "budget-meter__fill", style: "width: {pct:.1}%;" }
            }
            ul { class: "goal-card__facts",
                if reached {
                    li { class: "goal-card__done", {l.t("Reached – well done!", "Klart – bra jobbat!")} }
                } else {
                    li { {l.s(format!("{} to go", fmt_kr(remaining)), format!("{} kvar", fmt_kr(remaining)))} }
                }
                if let Some(d) = g.target_date {
                    li { {l.s(format!("by {}", fmt_date_lang(Some(d), l)), format!("till {}", fmt_date_lang(Some(d), l)))} }
                }
                if let Some(m) = per_month {
                    li { class: "goal-card__per-month",
                        {l.s(format!("{} / month to reach it", fmt_kr(m)), format!("{} / mån för att nå det", fmt_kr(m)))}
                    }
                }
                if let Some(s) = source {
                    li { class: "goal-card__source", "{s}" }
                } else {
                    li { class: "goal-card__source",
                        {l.t("Not linked – edit to track progress", "Inte kopplat – redigera för att följa framstegen")}
                    }
                }
            }
        }
    }
}

/// A small "Savings goals" panel for the Budget page; renders nothing until
/// the household has a goal.
#[component]
pub fn GoalsSummary() -> Element {
    let l = use_lang();
    let goals = use_resource(list_goals);
    let Some(Ok(goals)) = goals() else {
        return rsx! {};
    };
    if goals.is_empty() {
        return rsx! {};
    }
    rsx! {
        Panel {
            title: l.t("Savings goals", "Sparmål"),
            icon: "heart",
            tone: Tone::Butter,
            class: "goals-summary",
            actions: rsx! {
                Link { to: Route::Goals {}, class: "btn-text", {l.t("See all", "Se alla")} }
            },
            ul { class: "goals-summary__list",
                for g in goals {
                    {
                        let pct = progress_pct(g.saved, g.target_amount);
                        rsx! {
                            li { key: "{g.id}",
                                div { class: "goals-summary__row",
                                    span { class: "goals-summary__name", "{g.name}" }
                                    span { class: "goals-summary__amount",
                                        "{fmt_kr(g.saved.max(Decimal::ZERO))} / {fmt_kr(g.target_amount)}"
                                    }
                                }
                                div { class: "budget-meter budget-meter--sm",
                                    div { class: "budget-meter__fill", style: "width: {pct:.1}%;" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
