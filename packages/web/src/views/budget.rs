//! The Budget page: the app's home. Answers "how are we doing this month?" in
//! plain words, with one envelope per category and a moon mascot whose mood
//! follows the budget.

use std::collections::HashMap;
use std::str::FromStr;

use api::models::{BudgetAmount, BudgetOverview, Category, Envelope};
use api::{get_budget_overview, list_categories, set_budgets};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::budget::{
    budget_mood, envelope_status, per_day, period_days, used_fraction, EnvelopeStatus,
};
use ui::{fmt_kr, use_lang, Icon, Lang, Mood, MoonMood, PageHeader, Panel, Tile, Tone};
use uuid::Uuid;

use crate::Route;

#[component]
pub fn Budget() -> Element {
    let l = use_lang();
    let mut overview = use_server_future(get_budget_overview)?;
    let mut editing = use_signal(|| false);

    let on_saved = move |_| {
        editing.set(false);
        overview.restart();
    };

    match overview() {
        None => rsx! { p { class: "view empty-state", {l.t("Loading…", "Laddar…")} } },
        Some(Err(e)) => rsx! { p { class: "view text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
        Some(Ok(o)) => rsx! { BudgetContent { overview: o, editing, on_saved } },
    }
}

#[component]
fn BudgetContent(
    overview: BudgetOverview,
    editing: Signal<bool>,
    on_saved: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let has_budget = overview.envelopes.iter().any(|e| e.budget.is_some());
    let period = period_label(l, overview.period_start, overview.period_end);

    let subtitle = if has_budget {
        l.t(
            "How much is left this month, and where the money goes.",
            "Hur mycket som finns kvar den här månaden, och vart pengarna går.",
        )
    } else {
        l.t(
            "A simple plan for what you want to spend each month.",
            "En enkel plan för vad ni vill lägga varje månad.",
        )
    };

    rsx! {
        div { class: "view budget-view",
            PageHeader {
                eyebrow: period,
                title: l.t("Our budget", "Vår budget"),
                subtitle,
                if has_budget && !editing() {
                    button {
                        class: "btn-ghost budget-edit-btn",
                        onclick: move |_| editing.set(true),
                        Icon { name: "pencil" }
                        {l.t("Change budget", "Ändra budget")}
                    }
                }
            }

            if editing() {
                BudgetEditor {
                    envelopes: overview.envelopes.clone(),
                    on_saved,
                    on_cancel: move |_| editing.set(false),
                }
            } else if !has_budget {
                BudgetIntro {
                    envelopes: overview.envelopes.clone(),
                    on_saved,
                    on_customize: move |_| editing.set(true),
                }
            } else {
                BudgetHero { overview: overview.clone() }
                if overview.unsorted_count > 0 {
                    UnsortedNudge { count: overview.unsorted_count }
                }
                Envelopes { envelopes: overview.envelopes.clone(), on_add: move |_| editing.set(true) }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Hero: left to spend + the moon
// ---------------------------------------------------------------------------

#[component]
fn BudgetHero(overview: BudgetOverview) -> Element {
    let l = use_lang();
    let budgeted: Vec<&Envelope> = overview
        .envelopes
        .iter()
        .filter(|e| e.budget.is_some())
        .collect();
    let total: Decimal = budgeted.iter().filter_map(|e| e.budget).sum();
    let spent: Decimal = budgeted.iter().map(|e| e.spent).sum();
    let left = total - spent;

    let (days_total, days_left) =
        period_days(overview.period_start, overview.period_end, overview.today);
    let mood = budget_mood(spent, total, days_total, days_left);
    let pct = (used_fraction(spent, total) * 100.0).clamp(0.0, 100.0);
    let next_start = overview
        .period_end
        .succ_opt()
        .unwrap_or(overview.period_end);

    let mood_text = match mood {
        Mood::Happy => l
            .t(
                "Everything looks good! You're right on track.",
                "Det ser jättebra ut! Ni ligger precis i fas.",
            )
            .to_string(),
        Mood::Careful => l
            .t(
                "Money is going a little fast this month. Take it easy for a while.",
                "Pengarna går lite fort den här månaden. Ta det lugnt ett tag.",
            )
            .to_string(),
        Mood::Worried | Mood::Sleepy => l.s(
            format!(
                "The budget is used up for this time. No worries – a new month starts {}.",
                short_date(l, next_start)
            ),
            format!(
                "Budgeten är slut för den här gången. Ingen fara – en ny månad börjar {}.",
                short_date(l, next_start)
            ),
        ),
    };

    let mood_class = match mood {
        Mood::Happy => "budget-hero budget-hero--happy",
        Mood::Careful => "budget-hero budget-hero--careful",
        _ => "budget-hero budget-hero--worried",
    };

    rsx! {
        section { class: "{mood_class}",
            div { class: "budget-hero__moon", MoonMood { mood, size: 112 } }
            div { class: "budget-hero__text",
                p { class: "budget-hero__label",
                    if left >= Decimal::ZERO {
                        {l.t("Left to spend", "Kvar att spendera")}
                    } else {
                        {l.t("Over budget by", "Över budgeten med")}
                    }
                }
                p { class: "budget-hero__amount", "{fmt_kr(left)}" }
                p { class: "budget-hero__mood", "{mood_text}" }

                div {
                    class: "budget-meter",
                    role: "progressbar",
                    "aria-valuenow": "{pct:.0}",
                    "aria-valuemin": "0",
                    "aria-valuemax": "100",
                    div { class: "budget-meter__fill", style: "width: {pct:.1}%;" }
                }

                ul { class: "budget-hero__facts",
                    li {
                        {l.s(
                            format!("{} of {} used", fmt_kr(spent), fmt_kr(total)),
                            format!("{} av {} använt", fmt_kr(spent), fmt_kr(total)),
                        )}
                    }
                    li {
                        {l.s(
                            format!("{days_left} {} left", if days_left == 1 { "day" } else { "days" }),
                            format!("{days_left} {} kvar", if days_left == 1 { "dag" } else { "dagar" }),
                        )}
                    }
                    if left > Decimal::ZERO && days_left > 0 {
                        li {
                            {l.s(
                                format!("about {} a day", fmt_kr(per_day(left, days_left))),
                                format!("ungefär {} per dag", fmt_kr(per_day(left, days_left))),
                            )}
                        }
                    }
                    if overview.income > Decimal::ZERO {
                        li {
                            {l.s(
                                format!("{} came in", fmt_kr(overview.income)),
                                format!("{} har kommit in", fmt_kr(overview.income)),
                            )}
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn UnsortedNudge(count: i64) -> Element {
    let l = use_lang();
    rsx! {
        Link { to: Route::Classify {}, class: "budget-nudge",
            Tile { icon: "tag", tone: Tone::Butter }
            span { class: "budget-nudge__text",
                strong {
                    {l.s(
                        if count == 1 { "1 purchase is waiting to be sorted".to_string() }
                        else { format!("{count} purchases are waiting to be sorted") },
                        if count == 1 { "1 köp väntar på att sorteras".to_string() }
                        else { format!("{count} köp väntar på att sorteras") },
                    )}
                }
                small {
                    {l.t(
                        "Sort them so they count towards the right category.",
                        "Sortera dem så hamnar de i rätt kategori.",
                    )}
                }
            }
            span { class: "budget-nudge__cta",
                {l.t("Sort now", "Sortera nu")}
                Icon { name: "chevron-right" }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Envelopes
// ---------------------------------------------------------------------------

#[component]
fn Envelopes(envelopes: Vec<Envelope>, on_add: EventHandler<()>) -> Element {
    let l = use_lang();
    let budgeted: Vec<Envelope> = envelopes
        .iter()
        .filter(|e| e.budget.is_some())
        .cloned()
        .collect();
    let other: Vec<Envelope> = envelopes
        .iter()
        .filter(|e| e.budget.is_none() && e.spent > Decimal::ZERO)
        .cloned()
        .collect();

    rsx! {
        h2 { class: "budget-section-title", {l.t("Where the money goes", "Vart pengarna går")} }
        div { class: "envelopes",
            for e in budgeted {
                EnvelopeCard { key: "{e.category_id}", envelope: e }
            }
        }

        if !other.is_empty() {
            Panel {
                title: l.t("Not in the budget yet", "Inte med i budgeten än"),
                icon: "plus",
                tone: Tone::Lilac,
                class: "budget-other",
                actions: rsx! {
                    button { class: "btn-ghost btn-ghost--sm", onclick: move |_| on_add.call(()),
                        {l.t("Add to budget", "Lägg till i budgeten")}
                    }
                },
                p { class: "budget-other__hint",
                    {l.t(
                        "Spending here this month that you haven't planned for.",
                        "Det här har ni lagt pengar på den här månaden utan att ha planerat för det.",
                    )}
                }
                ul { class: "budget-other__list",
                    for e in other {
                        li { key: "{e.category_id}",
                            span { class: "envelope__dot", style: "background: {e.color};" }
                            span { class: "budget-other__name", "{e.name}" }
                            span { class: "budget-other__spent", "{fmt_kr(e.spent)}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn EnvelopeCard(envelope: Envelope) -> Element {
    let l = use_lang();
    let budget = envelope.budget.unwrap_or_default();
    let left = budget - envelope.spent;
    let status = envelope_status(envelope.spent, budget);
    let pct = (used_fraction(envelope.spent, budget) * 100.0).clamp(0.0, 100.0);

    let (chip_class, chip_text) = match status {
        EnvelopeStatus::Plenty => ("chip chip--ok", l.t("Plenty left", "Gott om utrymme")),
        EnvelopeStatus::RunningLow => ("chip chip--low", l.t("Running low", "Snart slut")),
        EnvelopeStatus::AllUsed => ("chip chip--done", l.t("All used", "Allt använt")),
        EnvelopeStatus::Over => ("chip chip--over", l.t("Over", "Över")),
    };
    let fill_color = if status == EnvelopeStatus::Over {
        "var(--expense)".to_string()
    } else {
        envelope.color.clone()
    };

    rsx! {
        article { class: "envelope",
            div { class: "envelope__head",
                span { class: "envelope__dot", style: "background: {envelope.color};" }
                h3 { class: "envelope__name", "{envelope.name}" }
                span { class: "{chip_class}", "{chip_text}" }
            }
            p { class: "envelope__left",
                if left >= Decimal::ZERO {
                    {l.s(format!("{} left", fmt_kr(left)), format!("{} kvar", fmt_kr(left)))}
                } else {
                    {l.s(format!("{} over", fmt_kr(left)), format!("{} över", fmt_kr(left)))}
                }
            }
            div { class: "budget-meter budget-meter--sm",
                div { class: "budget-meter__fill", style: "width: {pct:.1}%; background: {fill_color};" }
            }
            p { class: "envelope__of",
                {l.s(
                    format!("{} of {} spent", fmt_kr(envelope.spent), fmt_kr(budget)),
                    format!("{} av {} använt", fmt_kr(envelope.spent), fmt_kr(budget)),
                )}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// First visit: no budget yet
// ---------------------------------------------------------------------------

#[component]
fn BudgetIntro(
    envelopes: Vec<Envelope>,
    on_saved: EventHandler<()>,
    on_customize: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let suggestions: Vec<Envelope> = envelopes
        .into_iter()
        .filter(|e| e.suggested > Decimal::ZERO)
        .collect();
    let total: Decimal = suggestions.iter().map(|e| e.suggested).sum();
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let to_save: Vec<BudgetAmount> = suggestions
        .iter()
        .map(|e| BudgetAmount {
            category_id: e.category_id,
            amount: e.suggested,
        })
        .collect();
    let use_suggestion = move |_| {
        let amounts = to_save.clone();
        spawn(async move {
            saving.set(true);
            match set_budgets(amounts).await {
                Ok(()) => on_saved.call(()),
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    rsx! {
        section { class: "budget-intro",
            MoonMood { mood: Mood::Sleepy, size: 120 }
            h2 { class: "budget-intro__title", {l.t("Hi! Shall we make a budget?", "Hej! Ska vi göra en budget?")} }
            p { class: "budget-intro__lead",
                {l.t(
                    "A budget is just a plan for how much you want to spend on food, fun and everything else each month. The app keeps track and lets you know if something starts running out.",
                    "En budget är bara en plan för hur mycket ni vill lägga på mat, nöjen och allt annat varje månad. Appen håller koll och säger till om något börjar ta slut.",
                )}
            }

            if suggestions.is_empty() {
                p { class: "budget-intro__lead",
                    {l.t(
                        "There are no purchases to learn from yet. Add a few, or type in your own amounts.",
                        "Det finns inga köp att utgå från än. Lägg till några, eller skriv in egna belopp.",
                    )}
                }
                div { class: "budget-intro__actions",
                    Link { to: Route::Upload {}, class: "btn-primary",
                        Icon { name: "plus" }
                        {l.t("Add purchases", "Lägg till köp")}
                    }
                    button { class: "btn-ghost", onclick: move |_| on_customize.call(()),
                        {l.t("Type in amounts", "Skriv in belopp")}
                    }
                }
            } else {
                div { class: "budget-intro__suggestion",
                    p { class: "budget-intro__suggestion-title",
                        {l.t(
                            "We looked at your last few months and made a suggestion:",
                            "Vi har tittat på era senaste månader och gjort ett förslag:",
                        )}
                    }
                    ul {
                        for e in suggestions.iter() {
                            li { key: "{e.category_id}",
                                span { class: "envelope__dot", style: "background: {e.color};" }
                                span { class: "budget-intro__name", "{e.name}" }
                                span { class: "budget-intro__amount",
                                    {l.s(
                                        format!("{} a month", fmt_kr(e.suggested)),
                                        format!("{} i månaden", fmt_kr(e.suggested)),
                                    )}
                                }
                            }
                        }
                        li { class: "budget-intro__total",
                            span { {l.t("In total", "Totalt")} }
                            span { class: "budget-intro__amount", "{fmt_kr(total)}" }
                        }
                    }
                }
                if let Some(err) = error() {
                    p { class: "form-error", "{err}" }
                }
                div { class: "budget-intro__actions",
                    button { class: "btn-primary", disabled: saving(), onclick: use_suggestion,
                        Icon { name: "heart" }
                        {l.t("Use this suggestion", "Använd förslaget")}
                    }
                    button { class: "btn-ghost", onclick: move |_| on_customize.call(()),
                        {l.t("Adjust it first", "Justera först")}
                    }
                }
                p { class: "field-hint", {l.t("You can change it at any time.", "Ni kan ändra den när som helst.")} }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Editor
// ---------------------------------------------------------------------------

#[component]
fn BudgetEditor(
    envelopes: Vec<Envelope>,
    on_saved: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let categories = use_resource(list_categories);
    let mut values: Signal<HashMap<Uuid, String>> = use_signal(|| {
        envelopes
            .iter()
            .filter_map(|e| e.budget.map(|b| (e.category_id, plain_number(b))))
            .collect()
    });
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let by_id: HashMap<Uuid, Envelope> = envelopes
        .iter()
        .map(|e| (e.category_id, e.clone()))
        .collect();

    let Some(Ok(all)) = categories() else {
        return rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } };
    };
    // Every top-level spending category can get a budget.
    let tops: Vec<Category> = all
        .into_iter()
        .filter(|c| c.parent_id.is_none() && !c.ignored)
        .collect();

    if tops.is_empty() {
        return rsx! {
            Panel { title: l.t("Change budget", "Ändra budget"), icon: "pencil", tone: Tone::Green,
                p { class: "empty-state",
                    {l.t(
                        "You need a few categories first, like Food or Home. Create them on the Sort page.",
                        "Ni behöver några kategorier först, till exempel Mat eller Hem. Skapa dem på sidan Sortera.",
                    )}
                }
                div { class: "budget-editor__actions",
                    Link { to: Route::Classify {}, class: "btn-primary", {l.t("Go to Sort", "Gå till Sortera")} }
                    button { class: "btn-ghost", onclick: move |_| on_cancel.call(()), {l.t("Back", "Tillbaka")} }
                }
            }
        };
    }

    let total: Decimal = values.read().values().filter_map(|v| parse_amount(v)).sum();
    let any_suggestion = tops.iter().any(|c| {
        by_id
            .get(&c.id)
            .is_some_and(|e| e.suggested > Decimal::ZERO)
    });

    let fill_suggestions = {
        let by_id = by_id.clone();
        let ids: Vec<Uuid> = tops.iter().map(|c| c.id).collect();
        move |_| {
            let mut v = values.write();
            for id in &ids {
                if let Some(e) = by_id.get(id).filter(|e| e.suggested > Decimal::ZERO) {
                    v.insert(*id, plain_number(e.suggested));
                }
            }
        }
    };

    let ids: Vec<Uuid> = tops.iter().map(|c| c.id).collect();
    let save = move |_| {
        let mut amounts = Vec::new();
        for id in &ids {
            let raw = values.read().get(id).cloned().unwrap_or_default();
            if raw.trim().is_empty() {
                amounts.push(BudgetAmount {
                    category_id: *id,
                    amount: Decimal::ZERO,
                });
                continue;
            }
            match parse_amount(&raw) {
                Some(a) => amounts.push(BudgetAmount {
                    category_id: *id,
                    amount: a,
                }),
                None => {
                    error.set(Some(l.s(
                        format!("\u{201c}{raw}\u{201d} doesn't look like an amount."),
                        format!("\u{201d}{raw}\u{201d} ser inte ut som ett belopp."),
                    )));
                    return;
                }
            }
        }
        error.set(None);
        spawn(async move {
            saving.set(true);
            match set_budgets(amounts).await {
                Ok(()) => on_saved.call(()),
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    rsx! {
        Panel {
            title: l.t("How much per month?", "Hur mycket per månad?"),
            icon: "pencil",
            tone: Tone::Green,
            class: "budget-editor",
            actions: rsx! {
                if any_suggestion {
                    button { class: "btn-text", onclick: fill_suggestions,
                        {l.t("Fill in all suggestions", "Fyll i alla förslag")}
                    }
                }
            },
            p { class: "budget-editor__hint",
                {l.t(
                    "Write how much you want to spend on each thing in a normal month. Leave it empty to skip.",
                    "Skriv hur mycket ni vill lägga på varje sak en vanlig månad. Lämna tomt för att hoppa över.",
                )}
            }
            ul { class: "budget-editor__list",
                for c in tops {
                    {
                        let id = c.id;
                        let suggested = by_id.get(&id).map(|e| e.suggested).unwrap_or_default();
                        let spent = by_id.get(&id).map(|e| e.spent).unwrap_or_default();
                        let value = values.read().get(&id).cloned().unwrap_or_default();
                        rsx! {
                            li { key: "{id}", class: "budget-editor__row",
                                span { class: "envelope__dot", style: "background: {c.color};" }
                                label { class: "budget-editor__name", r#for: "budget-{id}",
                                    "{c.name}"
                                    if spent > Decimal::ZERO {
                                        small {
                                            {l.s(
                                                format!("{} spent so far this month", fmt_kr(spent)),
                                                format!("{} använt hittills i månaden", fmt_kr(spent)),
                                            )}
                                        }
                                    }
                                }
                                if suggested > Decimal::ZERO {
                                    button {
                                        class: "budget-editor__suggest",
                                        title: l.t("Use the suggestion", "Använd förslaget"),
                                        onclick: move |_| { values.write().insert(id, plain_number(suggested)); },
                                        {l.s(
                                            format!("Suggestion: {}", fmt_kr(suggested)),
                                            format!("Förslag: {}", fmt_kr(suggested)),
                                        )}
                                    }
                                }
                                span { class: "budget-editor__input",
                                    input {
                                        id: "budget-{id}",
                                        class: "input-std",
                                        r#type: "text",
                                        inputmode: "numeric",
                                        placeholder: "0",
                                        value,
                                        oninput: move |e| { values.write().insert(id, e.value()); },
                                    }
                                    span { "kr" }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "budget-editor__footer",
                p { class: "budget-editor__total",
                    {l.s(
                        format!("In total {} a month", fmt_kr(total)),
                        format!("Totalt {} i månaden", fmt_kr(total)),
                    )}
                }
                if let Some(err) = error() {
                    p { class: "form-error", "{err}" }
                }
                div { class: "budget-editor__actions",
                    button { class: "btn-ghost", onclick: move |_| on_cancel.call(()), {l.t("Cancel", "Avbryt")} }
                    button { class: "btn-primary", disabled: saving(), onclick: save,
                        {if saving() { l.t("Saving…", "Sparar…") } else { l.t("Save budget", "Spara budget") }}
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Parse a typed amount: allows spaces, "kr" and a decimal comma. Rejects negatives.
fn parse_amount(raw: &str) -> Option<Decimal> {
    let cleaned: String = raw
        .trim()
        .trim_end_matches("kr")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if cleaned.is_empty() {
        return Some(Decimal::ZERO);
    }
    Decimal::from_str(&cleaned)
        .ok()
        .filter(|d| *d >= Decimal::ZERO)
}

/// A whole-number string for an input field (no thousands separators).
fn plain_number(d: Decimal) -> String {
    d.round().normalize().to_string()
}

fn short_month(l: Lang, month: u32) -> String {
    l.month_name(month).chars().take(3).collect()
}

fn short_date(l: Lang, d: NaiveDate) -> String {
    match l {
        Lang::Sv => format!("{} {}", d.day(), l.month_name(d.month())),
        Lang::En => format!("{} {}", capitalize(l.month_name(d.month())), d.day()),
    }
}

/// "1–31 December" for a calendar month, "25 Nov – 24 Dec" otherwise.
fn period_label(l: Lang, start: NaiveDate, end: NaiveDate) -> String {
    if start.month() == end.month() && start.year() == end.year() {
        // Swedish month names stay lowercase; English ones are capitalised.
        let month = match l {
            Lang::Sv => l.month_name(start.month()).to_string(),
            Lang::En => capitalize(l.month_name(start.month())),
        };
        format!("{}–{} {}", start.day(), end.day(), month)
    } else {
        format!(
            "{} {} – {} {}",
            start.day(),
            short_month(l, start.month()),
            end.day(),
            short_month(l, end.month())
        )
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_friendly_amounts() {
        assert_eq!(parse_amount("4 000"), Some(Decimal::from(4000)));
        assert_eq!(parse_amount("4000 kr"), Some(Decimal::from(4000)));
        assert_eq!(parse_amount("1250,50"), Decimal::from_str("1250.50").ok());
        assert_eq!(parse_amount(""), Some(Decimal::ZERO));
        assert_eq!(parse_amount("-5"), None);
        assert_eq!(parse_amount("mat"), None);
    }

    #[test]
    fn labels_periods() {
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        assert_eq!(period_label(Lang::Sv, d(12, 1), d(12, 31)), "1–31 december");
        assert_eq!(period_label(Lang::En, d(12, 1), d(12, 31)), "1–31 December");
        assert_eq!(
            period_label(Lang::En, d(11, 25), d(12, 24)),
            "25 Nov – 24 Dec"
        );
        assert_eq!(plain_number(Decimal::from_str("1300.00").unwrap()), "1300");
    }
}
