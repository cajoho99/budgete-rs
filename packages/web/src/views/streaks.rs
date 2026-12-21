//! "Days without spending on X" goals.

use api::models::SpendingStreak;
use api::{create_spending_streak, delete_spending_streak, list_categories, list_spending_streaks};
use dioxus::prelude::*;
use ui::{fmt_date_lang, use_lang, CategorySelect, Lang, Panel, Tone};
use uuid::Uuid;

use crate::Route;

pub(crate) fn streak_title(l: Lang, s: &SpendingStreak) -> String {
    match &s.category {
        Some(c) => l.s(
            format!("No spending on {}", c.name),
            format!("Inga köp i {}", c.name),
        ),
        None => l.t("No-spend days", "Spendfria dagar").to_string(),
    }
}

pub(crate) fn streak_pct(s: &SpendingStreak) -> f64 {
    if s.target_days <= 0 {
        return 0.0;
    }
    (s.current_days as f64 / s.target_days as f64 * 100.0).clamp(0.0, 100.0)
}

fn days_text(l: Lang, days: i32) -> String {
    l.s(
        format!("{} {}", days, if days == 1 { "day" } else { "days" }),
        format!("{} {}", days, if days == 1 { "dag" } else { "dagar" }),
    )
}

/// The full no-spend section on the Goals page: goal cards plus the form.
#[component]
pub fn StreakGoals() -> Element {
    let l = use_lang();
    let mut streaks_res = use_resource(list_spending_streaks);
    let categories_res = use_resource(list_categories);
    let categories: Vec<_> = categories_res()
        .and_then(|r| r.ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|c| !c.ignored)
        .collect();

    let mut category: Signal<Option<Uuid>> = use_signal(|| None);
    let mut target = use_signal(|| "7".to_string());
    let mut saving = use_signal(|| false);
    let mut error: Signal<Option<String>> = use_signal(|| None);

    let save = move |_| {
        let raw = target().trim().to_string();
        let Ok(days) = raw.parse::<i32>() else {
            error.set(Some(
                l.t("Write a number of days.", "Skriv ett antal dagar.")
                    .to_string(),
            ));
            return;
        };
        if days <= 0 {
            error.set(Some(
                l.t(
                    "The target must be at least 1 day.",
                    "Målet måste vara minst 1 dag.",
                )
                .to_string(),
            ));
            return;
        }
        let cat = category();
        error.set(None);
        spawn(async move {
            saving.set(true);
            match create_spending_streak(cat, days).await {
                Ok(()) => {
                    category.set(None);
                    target.set("7".to_string());
                    streaks_res.restart();
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    rsx! {
        section { class: "streaks-section",
            h2 { class: "budget-section-title",
                {l.t("No-spend streaks", "Spendfria sviter")}
            }
            div { class: "streaks-layout",
                div { class: "streaks-list",
                    match streaks_res() {
                        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                        Some(Err(e)) => rsx! { p { class: "text-error", "{e}" } },
                        Some(Ok(streaks)) if streaks.is_empty() => rsx! {
                            div { class: "streaks-empty",
                                p {
                                    {l.t(
                                        "Set a goal like “7 days without buying food out”. The streak counts from today and resets when you spend in that category.",
                                        "Sätt ett mål som ”7 dagar utan att köpa mat ute”. Sviten räknas från i dag och börjar om när ni köper något i kategorin.",
                                    )}
                                }
                            }
                        },
                        Some(Ok(streaks)) => rsx! {
                            for s in streaks {
                                {
                                    let id = s.id;
                                    let reached = s.current_days >= s.target_days;
                                    let pct = streak_pct(&s);
                                    let title = streak_title(l, &s);
                                    rsx! {
                                        article { key: "{s.id}", class: if reached { "streak-card streak-card--reached" } else { "streak-card" },
                                            div { class: "streak-card__head",
                                                h3 { class: "streak-card__title", "{title}" }
                                                button {
                                                    class: "btn-danger btn-danger--xs",
                                                    onclick: move |_| async move {
                                                        if delete_spending_streak(id).await.is_ok() {
                                                            streaks_res.restart();
                                                        }
                                                    },
                                                    {l.t("Delete", "Ta bort")}
                                                }
                                            }
                                            p { class: "streak-card__count",
                                                strong { {days_text(l, s.current_days)} }
                                                {l.s(
                                                    format!(" of {} days", s.target_days),
                                                    format!(" av {} dagar", s.target_days),
                                                )}
                                            }
                                            div { class: "budget-meter budget-meter--sm",
                                                role: "progressbar",
                                                "aria-valuenow": "{pct:.0}",
                                                "aria-valuemin": "0",
                                                "aria-valuemax": "100",
                                                div { class: "budget-meter__fill", style: "width: {pct:.1}%;" }
                                            }
                                            ul { class: "streak-card__facts",
                                                if reached {
                                                    li { class: "streak-card__done",
                                                        {l.t("Goal reached – well done!", "Målet nått – bra jobbat!")}
                                                    }
                                                } else {
                                                    li {
                                                        {l.s(
                                                            format!("{} to go", days_text(l, (s.target_days - s.current_days).max(0))),
                                                            format!("{} kvar", days_text(l, (s.target_days - s.current_days).max(0))),
                                                        )}
                                                    }
                                                }
                                                li {
                                                    {l.s(
                                                        format!("Best: {}", days_text(l, s.best_days)),
                                                        format!("Bästa: {}", days_text(l, s.best_days)),
                                                    )}
                                                }
                                                if let Some(d) = s.last_spend_date {
                                                    li {
                                                        {l.s(
                                                            format!("Last purchase {}", fmt_date_lang(Some(d), l)),
                                                            format!("Senast köpt {}", fmt_date_lang(Some(d), l)),
                                                        )}
                                                    }
                                                } else {
                                                    li {
                                                        {l.t("No purchases since the start", "Inga köp sedan starten")}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        },
                    }
                }

                Panel {
                    title: l.t("New streak goal", "Nytt streckmål"),
                    icon: "plus",
                    tone: Tone::Butter,
                    class: "streak-form",
                    p { class: "insights-hint",
                        {l.t(
                            "Counts consecutive days with no purchase. Leave the category empty to count any spending.",
                            "Räknar dagar i följd utan köp. Lämna kategorin tom för att räkna alla köp.",
                        )}
                    }
                    div { class: "form-field",
                        label { class: "form-label", {l.t("Category", "Kategori")} }
                        CategorySelect {
                            categories: categories.clone(),
                            value: category(),
                            parents_selectable: true,
                            empty_label: l.t("Any spending", "Alla köp").to_string(),
                            on_change: move |v| category.set(v),
                        }
                    }
                    div { class: "form-field",
                        label { class: "form-label", r#for: "streak-days",
                            {l.t("Days in a row", "Dagar i rad")}
                        }
                        input {
                            id: "streak-days",
                            class: "input-std",
                            r#type: "number",
                            min: "1",
                            value: target(),
                            oninput: move |e| target.set(e.value()),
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
                                {l.t("Add goal", "Lägg till mål")}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Compact streak summary for the Budget home page; hidden until a streak goal exists.
#[component]
pub fn StreaksSummary() -> Element {
    let l = use_lang();
    let streaks = use_resource(list_spending_streaks);
    let Some(Ok(streaks)) = streaks() else {
        return rsx! {};
    };
    if streaks.is_empty() {
        return rsx! {};
    }
    rsx! {
        Panel {
            title: l.t("No-spend streaks", "Spendfria sviter"),
            icon: "calendar",
            tone: Tone::Green,
            class: "streaks-summary",
            actions: rsx! {
                Link { to: Route::Goals {}, class: "btn-text", {l.t("See all", "Se alla")} }
            },
            ul { class: "streaks-summary__list",
                for s in streaks {
                    {
                        let pct = streak_pct(&s);
                        let reached = s.current_days >= s.target_days;
                        let title = streak_title(l, &s);
                        rsx! {
                            li { key: "{s.id}",
                                div { class: "streaks-summary__row",
                                    span { class: "streaks-summary__name", "{title}" }
                                    span { class: if reached { "streaks-summary__amount streak-card__done" } else { "streaks-summary__amount" },
                                        {l.s(
                                            format!("{}/{} days", s.current_days, s.target_days),
                                            format!("{}/{} dagar", s.current_days, s.target_days),
                                        )}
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
