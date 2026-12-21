//! Guided weekly checkup: a short shared ritual for the household.

use api::models::{Cadence, WeeklyCheckup};
use api::{complete_weekly_checkup, get_weekly_checkup};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::budget::{monthly_needed, used_fraction};
use ui::{fmt_date_lang, fmt_kr, use_lang, Icon, Lang, PageHeader, StatCard, Tile, Tone};

use super::recurring::cadence_label;
use super::streaks::{streak_pct, streak_title};
use crate::Route;

const LAST_STEP: usize = 4;

fn percent(part: Decimal, whole: Decimal) -> f64 {
    if whole <= Decimal::ZERO {
        return 0.0;
    }
    (part / whole * Decimal::ONE_HUNDRED)
        .round_dp(1)
        .to_string()
        .parse()
        .unwrap_or(0.0)
}

fn comparison_label(l: Lang, current: Decimal, previous: Decimal) -> String {
    if previous <= Decimal::ZERO {
        if current > Decimal::ZERO {
            return l.t("New this week", "Nytt den här veckan").to_string();
        }
        return l.t("Nothing last week", "Inget förra veckan").to_string();
    }
    let pct = percent((current - previous).abs(), previous);
    if current > previous {
        l.s(
            format!("↑ {pct:.0}% vs week before"),
            format!("↑ {pct:.0}% mot veckan innan"),
        )
    } else if current < previous {
        l.s(
            format!("↓ {pct:.0}% vs week before"),
            format!("↓ {pct:.0}% mot veckan innan"),
        )
    } else {
        l.t("Same as week before", "Samma som veckan innan")
            .to_string()
    }
}

fn step_meta(l: Lang) -> [(&'static str, &'static str); 5] {
    [
        ("chart", l.t("The week in numbers", "Veckan i siffror")),
        ("tag", l.t("Sort purchases", "Sortera köp")),
        ("calendar", l.t("Coming up", "Kommande")),
        ("heart", l.t("Goals & streaks", "Mål & sviter")),
        ("bulb", l.t("One small step", "Ett litet steg")),
    ]
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

#[component]
pub fn Checkup() -> Element {
    let l = use_lang();
    let mut checkup = use_server_future(get_weekly_checkup)?;
    let on_complete = move |_| checkup.restart();

    match checkup() {
        None => rsx! {
            div { class: "view checkup-view",
                PageHeader {
                    title: l.t("Weekly checkup", "Veckokoll"),
                    subtitle: l.t("Loading…", "Laddar…"),
                }
            }
        },
        Some(Err(e)) => rsx! {
            div { class: "view checkup-view",
                PageHeader {
                    title: l.t("Weekly checkup", "Veckokoll"),
                }
                p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
            }
        },
        Some(Ok(data)) => rsx! {
            CheckupContent { data, on_complete }
        },
    }
}

#[component]
fn CheckupContent(data: WeeklyCheckup, on_complete: EventHandler<()>) -> Element {
    let l = use_lang();
    let mut step = use_signal(|| 0usize);
    let mut done = use_signal(|| false);
    let mut saving = use_signal(|| false);
    let mut error: Signal<Option<String>> = use_signal(|| None);
    let mut note = use_signal(String::new);

    let finish = move |_| {
        let text = note().trim().to_string();
        let value = if text.is_empty() { None } else { Some(text) };
        saving.set(true);
        error.set(None);
        spawn(async move {
            match complete_weekly_checkup(value).await {
                Ok(()) => {
                    done.set(true);
                    on_complete.call(());
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    let eyebrow = l.s(
        format!("{} – {}", data.week_start, data.week_end),
        format!("{} – {}", data.week_start, data.week_end),
    );
    let subtitle = l.t(
        "Five minutes together: see how the week went, clear up purchases and pick one small thing for next week.",
        "Fem minuter tillsammans: se hur veckan gått, rensa upp bland köp och välj en liten sak för nästa vecka.",
    );

    rsx! {
        div { class: "view checkup-view",
            PageHeader {
                eyebrow,
                title: l.t("Weekly checkup", "Veckokoll"),
                subtitle,
                if data.completed_this_week && !done() {
                    span { class: "checkup-badge",
                        Icon { name: "check" }
                        {l.t("Done this week", "Klar den här veckan")}
                    }
                }
            }

            if let Some(last) = data.last_completed_at {
                div { class: "checkup-last",
                    span { class: "checkup-last__label",
                        {l.s(
                            format!("Last checkup: {}", last.format("%Y-%m-%d")),
                            format!("Senaste veckokoll: {}", last.format("%Y-%m-%d")),
                        )}
                    }
                    if let Some(last_note) = data.last_note.as_ref() {
                        span { class: "checkup-last__note", "“{last_note}”" }
                    }
                }
            }

            if done() {
                div { class: "checkup-done",
                    Tile { icon: "check", tone: Tone::Green }
                    h2 { {l.t("All done for this week!", "Klart för den här veckan!")} }
                    p {
                        {l.t(
                            "You've looked at the week together. Small, regular check-ins add up.",
                            "Ni har tittat igenom veckan tillsammans. Små, regelbundna kollar gör stor skillnad.",
                        )}
                    }
                    if !note().trim().is_empty() {
                        p { class: "checkup-done__note",
                            {l.s(
                                format!("This week's note: “{}”", note().trim()),
                                format!("Veckans anteckning: ”{}”", note().trim()),
                            )}
                        }
                    }
                    div { class: "btn-actions checkup-done__actions",
                        Link { to: Route::Overview {}, class: "btn-primary",
                            {l.t("Back to overview", "Tillbaka till översikten")}
                        }
                        button {
                            class: "btn-ghost",
                            onclick: move |_| {
                                done.set(false);
                                step.set(0);
                                note.set(String::new());
                            },
                            {l.t("Do another checkup", "Gör ett till veckokoll")}
                        }
                    }
                }
            } else {
                div { class: "checkup-shell",
                    div { class: "checkup-progress", role: "tablist",
                        for (i, (icon, label)) in step_meta(l).into_iter().enumerate() {
                            button {
                                key: "{i}",
                                class: if step() == i { "checkup-step checkup-step--active" } else if i < step() { "checkup-step checkup-step--done" } else { "checkup-step" },
                                onclick: move |_| step.set(i),
                                span { class: "checkup-step__dot",
                                    if i < step() {
                                        Icon { name: "check" }
                                    } else {
                                        "{i + 1}"
                                    }
                                }
                                span { class: "checkup-step__label",
                                    Icon { name: icon }
                                    "{label}"
                                }
                            }
                        }
                    }

                    div { class: "checkup-body",
                        match step() {
                            0 => rsx! { OverviewStep { data: data.clone() } },
                            1 => rsx! { SortStep { data: data.clone() } },
                            2 => rsx! { UpcomingStep { data: data.clone() } },
                            3 => rsx! { GoalsStep { data: data.clone() } },
                            _ => rsx! { DecisionStep { data: data.clone(), note } },
                        }
                    }

                    if let Some(err) = error() {
                        p { class: "form-error", "{err}" }
                    }

                    div { class: "checkup-footer",
                        if step() > 0 {
                            button {
                                class: "btn-ghost",
                                onclick: move |_| step.set(step().saturating_sub(1)),
                                Icon { name: "chevron-left" }
                                {l.t("Back", "Tillbaka")}
                            }
                        } else {
                            span {}
                        }
                        if step() < LAST_STEP {
                            button {
                                class: "btn-primary",
                                onclick: move |_| step.set(step() + 1),
                                {l.t("Next", "Nästa")}
                                Icon { name: "chevron-right" }
                            }
                        } else {
                            button {
                                class: "btn-primary",
                                disabled: saving(),
                                onclick: finish,
                                Icon { name: "check" }
                                if saving() {
                                    {l.t("Saving…", "Sparar…")}
                                } else {
                                    {l.t("Done – ready for the week", "Klart – redo för veckan")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 1: the week in numbers
// ---------------------------------------------------------------------------

#[component]
fn OverviewStep(data: WeeklyCheckup) -> Element {
    let l = use_lang();
    let spent_sub = comparison_label(l, data.spent, data.previous_spent);
    let income_sub = comparison_label(l, data.income, data.previous_income);
    let purchases_sub = l.s(
        format!("{} week before", data.previous_purchases),
        format!("{} veckan innan", data.previous_purchases),
    );

    rsx! {
        h2 { class: "checkup-title",
            {l.t("How did the week go?", "Hur gick veckan?")}
        }
        p { class: "checkup-lead",
            {l.t(
                "Here is the last seven days compared with the seven days before.",
                "Här är de senaste sju dagarna jämfört med sju dagarna innan.",
            )}
        }
        div { class: "grid-3 checkup-stats",
            StatCard {
                label: l.t("Money out", "Pengar ut").to_string(),
                value: fmt_kr(data.spent),
                sub_label: Some(spent_sub),
                value_color: "var(--expense)".to_string(),
                icon: "trending-down",
                tone: Tone::Pink,
            }
            StatCard {
                label: l.t("Money in", "Pengar in").to_string(),
                value: fmt_kr(data.income),
                sub_label: Some(income_sub),
                value_color: "var(--income)".to_string(),
                icon: "trending-up",
                tone: Tone::Green,
            }
            StatCard {
                label: l.t("Purchases", "Köp").to_string(),
                value: data.purchases.to_string(),
                sub_label: Some(purchases_sub),
                icon: "list",
                tone: Tone::Ice,
            }
        }

        if !data.top_categories.is_empty() {
            div { class: "checkup-card",
                h3 { {l.t("Biggest categories", "Största kategorierna")} }
                div { class: "checkup-cat-list",
                    for cat in data.top_categories.iter() {
                        {
                            let pct = percent(cat.spent, data.spent);
                            let key = format!("{}-{}", cat.name, cat.spent);
                            let label = if cat.category_id.is_some() {
                                cat.name.clone()
                            } else {
                                l.t("Unsorted", "Osorterat").to_string()
                            };
                            rsx! {
                                div { key: "{key}", class: "checkup-cat",
                                    div { class: "checkup-cat__row",
                                        span { class: "checkup-cat__name",
                                            span { class: "envelope__dot", style: "background: {cat.color};" }
                                            "{label}"
                                        }
                                        span { class: "checkup-cat__count",
                                            {l.s(format!("{} purchases", cat.purchases), format!("{} köp", cat.purchases))}
                                        }
                                        span { class: "checkup-cat__amount", "{fmt_kr(cat.spent)}" }
                                        span { class: "checkup-cat__pct", "{pct:.0}%" }
                                    }
                                    div { class: "cat-insight__track",
                                        div {
                                            class: "cat-insight__fill",
                                            style: "width: {pct:.1}%; background: {cat.color};",
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if !data.by_payer.is_empty() {
            div { class: "checkup-card",
                h3 { {l.t("Who paid?", "Vem betalade?")} }
                ul { class: "checkup-payer-list",
                    for payer in data.by_payer.iter() {
                        {
                            let key = format!("{:?}-{}", payer.name, payer.spent);
                            let name = payer.name.clone().unwrap_or_else(|| {
                                l.t("Unknown", "Okänd").to_string()
                            });
                            rsx! {
                                li { key: "{key}", class: "checkup-payer",
                                    span { class: "checkup-payer__name", "{name}" }
                                    span { class: "checkup-payer__meta",
                                        {l.s(format!("{} purchases", payer.purchases), format!("{} köp", payer.purchases))}
                                    }
                                    span { class: "checkup-payer__amount", "{fmt_kr(payer.spent)}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 2: sort purchases
// ---------------------------------------------------------------------------

#[component]
fn SortStep(data: WeeklyCheckup) -> Element {
    let l = use_lang();
    if data.unsorted_count == 0 {
        return rsx! {
            div { class: "checkup-success",
                Tile { icon: "check", tone: Tone::Green }
                h2 { {l.t("All purchases are sorted!", "Alla köp är sorterade!")} }
                p {
                    {l.t(
                        "Nothing is waiting in the sort queue. Nice work.",
                        "Inget väntar i sorteringskön. Bra jobbat.",
                    )}
                }
            }
        };
    }
    rsx! {
        h2 { class: "checkup-title",
            {l.t("Let's sort the purchases", "Vi sorterar köpen")}
        }
        p { class: "checkup-lead",
            {l.s(
                format!(
                    "{} purchases worth {} are waiting to be sorted. Clear them before the week slips away.",
                    data.unsorted_count,
                    fmt_kr(data.unsorted_spent)
                ),
                format!(
                    "{} köp för {} väntar på att sorteras. Rensa dem innan veckan rinner iväg.",
                    data.unsorted_count,
                    fmt_kr(data.unsorted_spent)
                ),
            )}
        }
        div { class: "checkup-card",
            h3 { {l.t("A few of them", "Några av dem")} }
            ul { class: "checkup-tx-list",
                for tx in data.recent_unsorted.iter() {
                    {
                        let key = tx.id.to_string();
                        let date = tx.date.map(|d| fmt_date_lang(Some(d), l)).unwrap_or_default();
                        rsx! {
                            li { key: "{key}", class: "checkup-tx",
                                span { class: "checkup-tx__date", "{date}" }
                                div { class: "checkup-tx__main",
                                    p { class: "checkup-tx__name", "{tx.description}" }
                                    if let Some(name) = tx.paid_by_name.as_ref() {
                                        p { class: "checkup-tx__meta", {l.s(format!("Paid by {name}"), format!("Betald av {name}"))} }
                                    }
                                }
                                span { class: "checkup-tx__amount", "{fmt_kr(tx.amount.abs())}" }
                            }
                        }
                    }
                }
            }
            div { class: "checkup-card__actions",
                Link { to: Route::Classify {}, class: "btn-primary",
                    Icon { name: "tag" }
                    {l.s(
                        format!("Sort {} purchases", data.unsorted_count),
                        format!("Sortera {} köp", data.unsorted_count),
                    )}
                }
            }
            p { class: "insights-hint",
                {l.t(
                    "Come back to the weekly checkup when you're done.",
                    "Kom tillbaka till veckokollen när ni är klara.",
                )}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 3: coming up
// ---------------------------------------------------------------------------

#[component]
fn UpcomingStep(data: WeeklyCheckup) -> Element {
    let l = use_lang();
    if data.upcoming.is_empty() {
        return rsx! {
            div { class: "checkup-success",
                Tile { icon: "check", tone: Tone::Green }
                h2 { {l.t("Nothing extra coming up", "Inget extra på gång")} }
                p {
                    {l.t(
                        "No recurring or planned payments are due in the next two weeks.",
                        "Inga återkommande eller planerade betalningar förfaller de närmaste två veckorna.",
                    )}
                }
            }
        };
    }
    let total: Decimal = data.upcoming.iter().map(|u| u.amount).sum();
    rsx! {
        h2 { class: "checkup-title",
            {l.t("What's coming up?", "Vad är på gång?")}
        }
        p { class: "checkup-lead",
            {l.s(
                format!("About {} expected in the next two weeks.", fmt_kr(total)),
                format!("Ungefär {} väntas de närmaste två veckorna.", fmt_kr(total)),
            )}
        }
        div { class: "checkup-card",
            ul { class: "upcoming-list",
                for item in data.upcoming.iter() {
                    {
                        let key = format!("{}-{}", item.name, item.date);
                        let source_label = if item.from_history {
                            l.s(
                                format!("From history · {}", cadence_label(l, item.cadence.unwrap_or(Cadence::Monthly))),
                                format!("Från historiken · {}", cadence_label(l, item.cadence.unwrap_or(Cadence::Monthly))),
                            )
                        } else {
                            l.t("Added manually", "Tillagt manuellt").to_string()
                        };
                        rsx! {
                            li { key: "{key}", class: "upcoming-row",
                                span { class: "upcoming-row__date", {fmt_date_lang(Some(item.date), l)} }
                                div { class: "upcoming-row__main",
                                    p { class: "upcoming-row__name", "{item.name}" }
                                    p { class: "upcoming-row__meta",
                                        "{source_label}"
                                        if let Some(cat) = item.category_name.as_ref() {
                                            " · "
                                            if let Some(color) = item.category_color.as_ref() {
                                                span { class: "envelope__dot", style: "background: {color};" }
                                            }
                                            "{cat}"
                                        }
                                    }
                                }
                                span { class: "upcoming-row__amount", "{fmt_kr(item.amount)}" }
                            }
                        }
                    }
                }
            }
            div { class: "checkup-card__actions",
                Link { to: Route::Recurring {}, class: "btn-text",
                    {l.t("Review recurring charges", "Granska återkommande kostnader")}
                    Icon { name: "chevron-right" }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 4: goals & streaks
// ---------------------------------------------------------------------------

#[component]
fn GoalsStep(data: WeeklyCheckup) -> Element {
    let l = use_lang();
    let today = chrono::Local::now().date_naive();
    rsx! {
        h2 { class: "checkup-title",
            {l.t("Goals and streaks", "Mål och sviter")}
        }
        p { class: "checkup-lead",
            {l.t(
                "A quick look at what you're saving toward and the habits you're building.",
                "En snabb titt på vad ni sparar till och vanorna ni bygger.",
            )}
        }

        div { class: "checkup-columns",
        div { class: "checkup-card",
            h3 { {l.t("Savings goals", "Sparmål")} }
            if data.goals.is_empty() {
                p { class: "empty-state",
                    {l.t("No savings goals yet.", "Inga sparmål än.")}
                }
            } else {
                ul { class: "checkup-goal-list",
                    for goal in data.goals.iter() {
                        {
                            let remaining = goal.target_amount - goal.saved;
                            let reached = remaining <= Decimal::ZERO;
                            let pct = (used_fraction(goal.saved.max(Decimal::ZERO), goal.target_amount) * 100.0).clamp(0.0, 100.0);
                            let per_month = monthly_needed(remaining, today, goal.target_date).filter(|_| !reached);
                            rsx! {
                                li { key: "{goal.id}", class: "checkup-goal",
                                    div { class: "checkup-goal__row",
                                        span { class: "checkup-goal__name", "{goal.name}" }
                                        span { class: "checkup-goal__amount",
                                            "{fmt_kr(goal.saved.max(Decimal::ZERO))} / {fmt_kr(goal.target_amount)}"
                                        }
                                    }
                                    div { class: "budget-meter budget-meter--sm",
                                        div { class: "budget-meter__fill", style: "width: {pct:.1}%;" }
                                    }
                                    if reached {
                                        span { class: "cat-insight__trend", {l.t("Reached – well done!", "Klart – bra jobbat!")} }
                                    } else if let Some(m) = per_month {
                                        span { class: "checkup-goal__meta",
                                            {l.s(format!("{} / month to reach it", fmt_kr(m)), format!("{} / mån för att nå det", fmt_kr(m)))}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "checkup-card__actions",
                Link { to: Route::Goals {}, class: "btn-text",
                    {l.t("Open savings goals", "Öppna sparmål")}
                    Icon { name: "chevron-right" }
                }
            }
        }

        div { class: "checkup-card",
            h3 { {l.t("No-spend streaks", "Spendfria sviter")} }
            if data.streaks.is_empty() {
                p { class: "empty-state",
                    {l.t(
                        "No streak goals yet. You can add one like “7 days without eating out”.",
                        "Inga streckmål än. Ni kan lägga till ett som ”7 dagar utan att äta ute”.",
                    )}
                }
            } else {
                ul { class: "checkup-goal-list",
                    for s in data.streaks.iter() {
                        {
                            let pct = streak_pct(s);
                            let reached = s.current_days >= s.target_days;
                            let title = streak_title(l, s);
                            rsx! {
                                li { key: "{s.id}", class: "checkup-goal",
                                    div { class: "checkup-goal__row",
                                        span { class: "checkup-goal__name", "{title}" }
                                        span { class: if reached { "cat-insight__trend" } else { "checkup-goal__amount" },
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
            div { class: "checkup-card__actions",
                Link { to: Route::Goals {}, class: "btn-text",
                    {l.t("Manage streak goals", "Hantera streckmål")}
                    Icon { name: "chevron-right" }
                }
            }
        }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 5: one small decision
// ---------------------------------------------------------------------------

#[component]
fn DecisionStep(data: WeeklyCheckup, note: Signal<String>) -> Element {
    let l = use_lang();
    let suggestion = if data.unsorted_count > 0 {
        Some((
            l.t("Clear the sort queue", "Rensa sorteringskön").to_string(),
            l.s(
                format!(
                    "{} purchases are waiting. Sorting them takes a couple of minutes and gives next week's numbers a clean start.",
                    data.unsorted_count
                ),
                format!(
                    "{} köp väntar. Att sortera dem tar ett par minuter och ger nästa veckas siffror en ren start.",
                    data.unsorted_count
                ),
            ),
        ))
    } else if let Some(cat) = data.top_categories.first() {
        let pct = percent(cat.spent, data.spent);
        let trim = (cat.spent / Decimal::from(10)).round();
        let label = if cat.category_id.is_some() {
            cat.name.clone()
        } else {
            l.t("Unsorted", "Osorterat").to_string()
        };
        Some((
            l.s(
                format!("A small pause on {}", label),
                format!("En liten paus för {}", label),
            ),
            l.s(
                format!(
                    "{} was the biggest category this week ({}, {}% of spending). Trimming 10% would free about {}.",
                    label,
                    fmt_kr(cat.spent),
                    pct,
                    fmt_kr(trim)
                ),
                format!(
                    "{} var största kategorin den här veckan ({}, {}% av köpen). 10% mindre skulle frigöra ungefär {}.",
                    label,
                    fmt_kr(cat.spent),
                    pct,
                    fmt_kr(trim)
                ),
            ),
        ))
    } else {
        None
    };

    rsx! {
        h2 { class: "checkup-title",
            {l.t("One small step for next week", "Ett litet steg för nästa vecka")}
        }
        p { class: "checkup-lead",
            {l.t(
                "Pick one thing you both agree on. Small and doable beats big and forgotten.",
                "Välj en sak som ni är överens om. Litet och genomförbart slår stort och bortglömt.",
            )}
        }
        if let Some((title, body)) = suggestion {
            div { class: "checkup-idea",
                Tile { icon: "bulb", tone: Tone::Butter }
                div {
                    h3 { "{title}" }
                    p { "{body}" }
                }
            }
        }
        div { class: "checkup-card",
            label { class: "form-label", r#for: "checkup-note",
                {l.t("Our note for next week (optional)", "Vår anteckning till nästa vecka (valfritt)")}
            }
            textarea {
                id: "checkup-note",
                class: "input-std checkup-note",
                rows: "3",
                placeholder: l.t(
                    "e.g. We'll cook at home three evenings this week",
                    "t.ex. Vi lagar mat hemma tre kvällar den här veckan",
                ),
                value: "{note()}",
                oninput: move |e| note.set(e.value()),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Home-page shortcut
// ---------------------------------------------------------------------------

/// A soft nudge on the Budget home page to start the weekly checkup.
#[component]
pub fn CheckupNudge() -> Element {
    let l = use_lang();
    rsx! {
        Link { to: Route::Checkup {}, class: "checkup-nudge",
            Tile { icon: "check", tone: Tone::Green }
            span { class: "checkup-nudge__text",
                strong { {l.t("Weekly checkup", "Veckokoll")} }
                small {
                    {l.t(
                        "Five minutes together to look at the week and pick one small step.",
                        "Fem minuter tillsammans för att titta på veckan och välja ett litet steg.",
                    )}
                }
            }
            span { class: "budget-nudge__cta",
                {l.t("Start", "Starta")}
                Icon { name: "chevron-right" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_label_handles_new_and_percentages() {
        assert_eq!(
            comparison_label(Lang::En, Decimal::from(100), Decimal::ZERO),
            "New this week"
        );
        assert_eq!(
            comparison_label(Lang::En, Decimal::from(120), Decimal::from(100)),
            "↑ 20% vs week before"
        );
        assert_eq!(
            comparison_label(Lang::En, Decimal::from(80), Decimal::from(100)),
            "↓ 20% vs week before"
        );
    }

    #[test]
    fn percent_handles_zero() {
        assert_eq!(percent(Decimal::from(50), Decimal::from(100)), 50.0);
        assert_eq!(percent(Decimal::from(50), Decimal::ZERO), 0.0);
    }
}
