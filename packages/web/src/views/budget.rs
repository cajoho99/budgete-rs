//! The Budget page: the budget plan for the current period, with one envelope
//! per category, an expandable detail sheet and a moon mascot whose mood follows
//! the budget. The broader spending overview lives on the Overview page.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use api::models::{BudgetAmount, BudgetKind, BudgetOverview, Category, Envelope};
use api::{get_budget_overview, list_categories, set_budgets};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::budget::{budget_mood, per_day, period_days, used_fraction};
use ui::{fmt_kr, use_lang, Icon, Lang, Mood, MoonMood, PageHeader, Panel, Tile, Tone};
use uuid::Uuid;

use crate::Route;

#[component]
pub fn Budget() -> Element {
    let l = use_lang();
    let period_offset = use_signal(|| 0i32);
    let mut overview = use_server_future(move || get_budget_overview(period_offset()))?;
    let mut editing = use_signal(|| false);

    let on_saved = move |_| {
        editing.set(false);
        overview.restart();
    };

    match overview() {
        None => rsx! { p { class: "view empty-state", {l.t("Loading…", "Laddar…")} } },
        Some(Err(e)) => rsx! { p { class: "view text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
        Some(Ok(o)) => rsx! {
            BudgetContent { overview: o, editing, on_saved, period_offset }
        },
    }
}

#[component]
fn BudgetContent(
    overview: BudgetOverview,
    editing: Signal<bool>,
    on_saved: EventHandler<()>,
    period_offset: Signal<i32>,
) -> Element {
    let l = use_lang();
    let has_budget = overview.envelopes.iter().any(|e| e.budget.is_some());
    let period = budget_month_label(l, overview.period_start, overview.period_end);

    let subtitle = if has_budget {
        l.t(
            "How much is left this period, and where the money goes.",
            "Hur mycket som finns kvar den här perioden, och vart pengarna går.",
        )
    } else {
        l.t(
            "A simple plan for what you want to spend each month, adjusted to your budget period.",
            "En enkel plan för vad ni vill lägga varje månad, anpassad till er budgetperiod.",
        )
    };

    rsx! {
        div { class: "view budget-view",
            PageHeader {
                eyebrow: period.clone(),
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

            div { class: "budget-month-nav",
                button {
                    class: "btn-ghost btn-ghost--sm",
                    onclick: move |_| {
                        editing.set(false);
                        period_offset.set(period_offset() - 1);
                    },
                    Icon { name: "chevron-left" }
                    {l.t("Previous", "Föregående")}
                }
                div { class: "budget-month-nav__current",
                    span { class: "budget-month-nav__label", "{period}" }
                    if period_offset() != 0 {
                        button {
                            class: "btn-text",
                            onclick: move |_| {
                                editing.set(false);
                                period_offset.set(0);
                            },
                            {l.t("This month", "Denna månad")}
                        }
                    }
                }
                button {
                    class: "btn-ghost btn-ghost--sm",
                    onclick: move |_| {
                        editing.set(false);
                        period_offset.set(period_offset() + 1);
                    },
                    {l.t("Next", "Nästa")}
                    Icon { name: "chevron-right" }
                }
            }

            if editing() {
                BudgetEditor {
                    envelopes: overview.envelopes.clone(),
                    period_start: overview.period_start,
                    on_saved,
                    on_cancel: move |_| editing.set(false),
                }
            } else if !has_budget {
                BudgetIntro {
                    envelopes: overview.envelopes.clone(),
                    period_start: overview.period_start,
                    on_saved,
                    on_customize: move |_| editing.set(true),
                }
            } else {
                BudgetHero { overview: overview.clone() }
                BudgetSheet {
                    envelopes: overview.envelopes.clone(),
                    period_start: overview.period_start,
                    period_end: overview.period_end,
                    on_edit: move |_| editing.set(true),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Hero: left to spend + the moon
// ---------------------------------------------------------------------------

#[component]
pub fn BudgetHero(overview: BudgetOverview) -> Element {
    let l = use_lang();
    let budgeted: Vec<&Envelope> = overview
        .envelopes
        .iter()
        // "Left to spend" follows everyday (variable) costs: fixed costs are
        // known in advance and usually paid all at once, which would make the
        // pace (and the moon) look worse than it is.
        .filter(|e| e.budget.is_some() && e.kind == BudgetKind::Variable)
        .collect();
    // Money carried in from earlier months (rollover) counts as available.
    let total: Decimal = budgeted.iter().map(|e| e.available()).sum();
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
                "Money is going a little fast this period. Take it easy for a while.",
                "Pengarna går lite fort den här perioden. Ta det lugnt ett tag.",
            )
            .to_string(),
        Mood::Worried | Mood::Sleepy => l.s(
            format!(
                "The budget is used up for this time. No worries – a new period starts {}.",
                short_date(l, next_start)
            ),
            format!(
                "Budgeten är slut för den här gången. Ingen fara – en ny period börjar {}.",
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
                p { class: "budget-hero__scope",
                    {l.t("for everyday costs this period", "på rörliga kostnader den här perioden")}
                }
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

/// What friends still owe (negative balance) or what came back beyond the
/// outlay (positive), from the Utlägg category.
#[component]
pub fn OutlayCard(balance: Decimal) -> Element {
    let l = use_lang();
    let owed = balance < Decimal::ZERO;
    rsx! {
        Link { to: Route::Transactions {}, class: "budget-outlay",
            Tile { icon: "users", tone: Tone::Lilac }
            span { class: "budget-nudge__text",
                strong {
                    if owed {
                        {l.s(
                            format!("Friends owe you {}", fmt_kr(balance)),
                            format!("Vänner är skyldiga er {}", fmt_kr(balance)),
                        )}
                    } else {
                        {l.s(
                            format!("You've been paid back {} more than you laid out", fmt_kr(balance)),
                            format!("Ni har fått tillbaka {} mer än ni lagt ut", fmt_kr(balance)),
                        )}
                    }
                }
                small {
                    {l.t(
                        "In History, use Match transaction to connect each Swish repayment to its outlay.",
                        "I Historik kan ni välja Matcha transaktion för att koppla varje Swish-återbetalning till sitt utlägg.",
                    )}
                }
            }
        }
    }
}

#[component]
pub fn UnsortedNudge(count: i64) -> Element {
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
// Budget sections (like the blocks of a household budget sheet)
// ---------------------------------------------------------------------------

/// Section order on the page, matching a classic budget sheet.
const KINDS: [BudgetKind; 4] = BudgetKind::ALL;

fn kind_label(l: Lang, kind: BudgetKind) -> &'static str {
    match kind {
        BudgetKind::Income => l.t("Money in", "Inkomster"),
        BudgetKind::Fixed => l.t("Fixed costs", "Fasta kostnader"),
        BudgetKind::Variable => l.t("Everyday costs", "Rörliga kostnader"),
        BudgetKind::Savings => l.t("Savings", "Sparande"),
    }
}

fn kind_hint(l: Lang, kind: BudgetKind) -> &'static str {
    match kind {
        BudgetKind::Income => l.t(
            "Salary and other money coming in.",
            "Lön och andra pengar som kommer in.",
        ),
        BudgetKind::Fixed => l.t(
            "The same every period, like rent and insurance.",
            "Samma varje period, som hyra och försäkringar.",
        ),
        BudgetKind::Variable => l.t(
            "Changes from period to period, like food and fun.",
            "Ändras från period till period, som mat och nöjen.",
        ),
        BudgetKind::Savings => l.t("Money you put aside.", "Pengar ni lägger undan."),
    }
}

fn kind_class(kind: BudgetKind) -> &'static str {
    match kind {
        BudgetKind::Income => "kind-income",
        BudgetKind::Fixed => "kind-fixed",
        BudgetKind::Variable => "kind-variable",
        BudgetKind::Savings => "kind-savings",
    }
}

/// Chart colours per section (validated for CVD separation in light and dark).
const CHART_FIXED: &str = "#c98a2e";
const CHART_VARIABLE: &str = "#c2577f";
const CHART_SAVINGS: &str = "#2f84c4";
const CHART_LEFT: &str = "#6f9b4a";

/// (planned, actual) totals for one section.
fn section_totals(envelopes: &[Envelope], kind: BudgetKind) -> (Decimal, Decimal) {
    envelopes
        .iter()
        .filter(|e| e.kind == kind)
        .fold((Decimal::ZERO, Decimal::ZERO), |(b, a), e| {
            (b + e.budget.unwrap_or_default(), a + e.spent)
        })
}

/// Positive means costs are under budget or income and savings are above target.
fn difference(kind: BudgetKind, budget: Decimal, actual: Decimal) -> Decimal {
    if matches!(kind, BudgetKind::Income | BudgetKind::Savings) {
        actual - budget
    } else {
        budget - actual
    }
}

/// Signed kronor with a real minus sign: "+1 200 kr", "−300 kr", "0 kr".
fn fmt_signed_kr(d: Decimal) -> String {
    let rounded = d.round();
    if rounded > Decimal::ZERO {
        format!("+{}", fmt_kr(rounded))
    } else if rounded < Decimal::ZERO {
        format!("\u{2212}{}", fmt_kr(rounded))
    } else {
        fmt_kr(Decimal::ZERO)
    }
}

/// Share of `whole` in whole percent (0 when the whole is zero).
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

// ---------------------------------------------------------------------------
// Overview: totals per section + how the income is split
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverviewView {
    Budget,
    Income,
}

#[component]
pub fn BudgetOverviewPanel(envelopes: Vec<Envelope>) -> Element {
    let l = use_lang();
    let mut view = use_signal(|| OverviewView::Budget);
    let totals: Vec<(BudgetKind, Decimal, Decimal)> = KINDS
        .iter()
        .map(|k| {
            let (b, a) = section_totals(&envelopes, *k);
            (*k, b, a)
        })
        .collect();
    let get = |k: BudgetKind| {
        totals
            .iter()
            .find(|(kind, _, _)| *kind == k)
            .map(|(_, b, a)| (*b, *a))
            .unwrap_or_default()
    };
    let (inc_b, inc_a) = get(BudgetKind::Income);
    let (fix_b, fix_a) = get(BudgetKind::Fixed);
    let (var_b, var_a) = get(BudgetKind::Variable);
    let (sav_b, sav_a) = get(BudgetKind::Savings);
    let left_b = inc_b - fix_b - var_b - sav_b;
    let left_a = inc_a - fix_a - var_a - sav_a;

    let split = |income: Decimal, fixed: Decimal, variable: Decimal, savings: Decimal| {
        let left = (income - fixed - variable - savings).max(Decimal::ZERO);
        let whole = income.max(fixed + variable + savings);
        let parts = vec![
            SplitPart::new(
                kind_label(l, BudgetKind::Fixed),
                fixed,
                whole,
                CHART_FIXED,
                false,
            ),
            SplitPart::new(
                kind_label(l, BudgetKind::Variable),
                variable,
                whole,
                CHART_VARIABLE,
                true,
            ),
            SplitPart::new(
                kind_label(l, BudgetKind::Savings),
                savings,
                whole,
                CHART_SAVINGS,
                true,
            ),
            SplitPart::new(l.t("Left over", "Kvar"), left, whole, CHART_LEFT, false),
        ];
        parts
    };
    let planned_parts = split(inc_b, fix_b, var_b, sav_b);
    let actual_parts = split(inc_a, fix_a, var_a, sav_a);

    rsx! {
        Panel {
            title: l.t("Overview", "Översikt"),
            icon: "pie",
            tone: Tone::Butter,
            class: "budget-overview",
            div { class: "overview-toggle", role: "tablist",
                button {
                    class: if view() == OverviewView::Budget { "overview-toggle__tab overview-toggle__tab--active" } else { "overview-toggle__tab" },
                    role: "tab",
                    "aria-selected": "{view() == OverviewView::Budget}",
                    onclick: move |_| view.set(OverviewView::Budget),
                    {l.t("Budget & outcome", "Budget & utfall")}
                }
                button {
                    class: if view() == OverviewView::Income { "overview-toggle__tab overview-toggle__tab--active" } else { "overview-toggle__tab" },
                    role: "tab",
                    "aria-selected": "{view() == OverviewView::Income}",
                    onclick: move |_| view.set(OverviewView::Income),
                    {l.t("Income", "Inkomster")}
                }
            }

            if view() == OverviewView::Budget {
                table { class: "overview-table",
                    thead {
                        tr {
                            th { span { class: "sr-only", {l.t("Part", "Del")} } }
                            th { class: "num", {l.t("Budget", "Budget")} }
                            th { class: "num", {l.t("Actual", "Utfall")} }
                        }
                    }
                    tbody {
                        for (kind, b, a) in totals.iter().copied() {
                            tr { key: "{kind.as_str()}", class: "{kind_class(kind)}",
                                th { scope: "row",
                                    span { class: "kind-swatch" }
                                    "{kind_label(l, kind)}"
                                }
                                td { class: "num",
                                    "{fmt_kr(b)}"
                                    if kind != BudgetKind::Income && inc_b > Decimal::ZERO {
                                        small { "{percent(b, inc_b):.0} %" }
                                    }
                                }
                                td { class: "num",
                                    "{fmt_kr(a)}"
                                    if kind != BudgetKind::Income && inc_a > Decimal::ZERO {
                                        small { "{percent(a, inc_a):.0} %" }
                                    }
                                }
                            }
                        }
                    }
                    tfoot {
                        tr {
                            th { scope: "row", {l.t("Left after everything", "Kvar efter allt")} }
                            td { class: if left_b < Decimal::ZERO { "num diff-neg" } else { "num" }, "{fmt_signed_kr(left_b)}" }
                            td { class: if left_a < Decimal::ZERO { "num diff-neg" } else { "num" }, "{fmt_signed_kr(left_a)}" }
                        }
                    }
                }
            } else {
                div { class: "income-split",
                    p { class: "income-split__title", {l.t("How the income is split", "Så fördelas inkomsten")} }
                    if inc_b <= Decimal::ZERO && inc_a <= Decimal::ZERO {
                        p { class: "empty-state",
                            {l.t(
                                "Add your income to the budget to see how it is split.",
                                "Lägg in era inkomster i budgeten för att se hur de fördelas.",
                            )}
                        }
                    } else {
                        SplitBar { label: l.t("Planned", "Planerat"), parts: planned_parts.clone() }
                        SplitBar { label: l.t("Actual", "Utfall"), parts: actual_parts }
                        ul { class: "split-legend",
                            for part in planned_parts {
                                li { key: "{part.name}",
                                    span { class: "split-legend__swatch", style: "background: {part.color};" }
                                    "{part.name}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SplitPart {
    name: String,
    amount: Decimal,
    pct: f64,
    color: &'static str,
    /// White text on dark blocks, near-black on light ones.
    light_text: bool,
}

impl SplitPart {
    fn new(
        name: &str,
        amount: Decimal,
        whole: Decimal,
        color: &'static str,
        light_text: bool,
    ) -> Self {
        Self {
            name: name.to_string(),
            amount,
            pct: percent(amount, whole),
            color,
            light_text,
        }
    }
}

/// A tall segmented bar: one whole (the income) split into its parts, the
/// share printed on each block that has room.
#[component]
fn SplitBar(#[props(into)] label: String, parts: Vec<SplitPart>) -> Element {
    let description = parts
        .iter()
        .filter(|p| p.pct > 0.0)
        .map(|p| format!("{} {:.0} %", p.name, p.pct))
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { class: "splitbar",
            span { class: "splitbar__label", "{label}" }
            div { class: "splitbar__track", role: "img", "aria-label": "{label}: {description}",
                for part in parts.into_iter().filter(|p| p.pct > 0.0) {
                    div {
                        key: "{part.name}",
                        class: if part.light_text { "splitbar__part splitbar__part--light" } else { "splitbar__part" },
                        style: "flex: {part.pct} 1 0; background: {part.color};",
                        title: "{part.name}: {fmt_kr(part.amount)} ({part.pct:.0} %)",
                        if part.pct >= 9.0 {
                            span { "{part.pct:.0} %" }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The budget in detail: one table per section
// ---------------------------------------------------------------------------

fn active_kinds(envelopes: &[Envelope]) -> Vec<BudgetKind> {
    KINDS
        .into_iter()
        .filter(|kind| envelopes.iter().any(|e| e.kind == *kind))
        .collect()
}

#[component]
fn BudgetSheet(
    envelopes: Vec<Envelope>,
    period_start: NaiveDate,
    period_end: NaiveDate,
    on_edit: EventHandler<()>,
) -> Element {
    let l = use_lang();
    rsx! {
        h2 { class: "budget-section-title", {l.t("The budget in detail", "Budgeten i detalj")} }
        div { class: "sheet-grid",
            for kind in active_kinds(&envelopes) {
                {
                    let rows: Vec<Envelope> = envelopes
                        .iter()
                        .filter(|e| e.kind == kind)
                        .cloned()
                        .collect();
                    rsx! {
                        SheetSection {
                            key: "{kind.as_str()}",
                            kind,
                            rows,
                            period_start,
                            period_end,
                            on_edit,
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn SheetSection(
    kind: BudgetKind,
    rows: Vec<Envelope>,
    period_start: NaiveDate,
    period_end: NaiveDate,
    on_edit: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let (total_b, total_a) = section_totals(&rows, kind);
    let total_carried: Decimal = rows.iter().map(|e| e.carried).sum();
    let total_diff = difference(kind, total_b + total_carried, total_a);
    // Subcategories start visible and fold into their parent when it is clicked.
    let mut collapsed: Signal<HashSet<Uuid>> = use_signal(HashSet::new);
    let mut expanded: Signal<HashSet<Uuid>> = use_signal(HashSet::new);

    rsx! {
        section { class: "sheet {kind_class(kind)}",
            header { class: "sheet__head",
                span { class: "sheet__title-wrap",
                    span { class: "sheet__title-text",
                        h3 { span { class: "kind-swatch" } "{kind_label(l, kind)}" }
                        p { "{kind_hint(l, kind)}" }
                    }
                }
                span { class: "sheet__head-total", "{fmt_kr(total_a)}" }
            }
            table { class: "sheet__table",
                thead {
                    tr {
                        th { {l.t("Category", "Kategori")} }
                        th { class: "num", {l.t("Budget", "Budget")} }
                        th { class: "num", {l.t("Actual", "Utfall")} }
                        th { class: "num", {l.t("Difference", "Skillnad")} }
                    }
                }
                tbody {
                    if rows.is_empty() {
                        tr {
                            td { class: "sheet__empty", colspan: "4",
                                {l.t("Nothing here yet.", "Inget här än.")}
                                " "
                                button { class: "btn-text", onclick: move |_| on_edit.call(()),
                                    {l.t("Add a category", "Lägg till en kategori")}
                                }
                            }
                        }
                    }
                    for e in rows.iter() {
                        {
                            let eid = e.category_id;
                            let available = e.available();
                            let diff = difference(kind, available, e.spent);
                            let pct = (used_fraction(e.spent, available) * 100.0).clamp(0.0, 100.0);
                            let over = kind.is_spending() && e.budget.is_some() && e.spent > available;
                            let carried_note = (e.rollover && e.carried.round() != Decimal::ZERO)
                                .then(|| fmt_signed_kr(e.carried));
                            let has_subs = !e.subcategories.is_empty();
                            let is_collapsed = collapsed().contains(&eid);
                            let detail_open = !has_subs && expanded().contains(&eid);
                            let is_open = if has_subs { !is_collapsed } else { detail_open };
                            rsx! {
                                tr {
                                    key: "{eid}",
                                    class: if is_open { "sheet__row sheet__row--top sheet__row--clickable sheet__row--open" } else { "sheet__row sheet__row--top sheet__row--clickable" },
                                    style: "--row-raw: {e.color};",
                                    "aria-expanded": "{is_open}",
                                    onclick: move |_| {
                                        if has_subs {
                                            let mut col = collapsed.write();
                                            if col.contains(&eid) {
                                                col.remove(&eid);
                                            } else {
                                                col.insert(eid);
                                            }
                                        } else {
                                            let mut exp = expanded.write();
                                            if exp.contains(&eid) {
                                                exp.remove(&eid);
                                            } else {
                                                exp.insert(eid);
                                            }
                                        }
                                    },
                                    td { class: "sheet__name",
                                        span { class: "sheet__cat-chevron", Icon { name: "chevron-right" } }
                                        span { class: "envelope__dot", style: "background: {e.color};" }
                                        span { class: "sheet__name-text",
                                            "{e.name}"
                                            if e.budget.is_some() && kind != BudgetKind::Income {
                                                span { class: "sheet__meter",
                                                    span {
                                                        class: if over { "sheet__meter-fill sheet__meter-fill--over" } else { "sheet__meter-fill" },
                                                        style: "width: {pct:.1}%; background: {e.color};",
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    td { class: "num",
                                        if let Some(b) = e.budget { "{fmt_kr(b)}" } else { span { class: "muted", "–" } }
                                        if let (Some(b), Some(monthly)) = (e.budget, e.monthly_budget) {
                                            if (monthly - b).abs() > Decimal::ZERO {
                                                small { class: "sheet__carried",
                                                    {l.s(
                                                        format!("{} / month", fmt_kr(monthly)),
                                                        format!("{} / mån", fmt_kr(monthly)),
                                                    )}
                                                }
                                            }
                                        }
                                        if let Some(note) = carried_note {
                                            small {
                                                class: "sheet__carried",
                                                title: l.t("Carried over from earlier periods", "Med från tidigare perioder"),
                                                "{note}"
                                            }
                                        } else if e.rollover {
                                            small { class: "sheet__carried", title: l.t("Rolls over", "Följer med"), "↻" }
                                        }
                                    }
                                    td { class: "num", "{fmt_kr(e.spent)}" }
                                    td {
                                        class: if e.budget.is_none() { "num muted" } else if diff < Decimal::ZERO { "num diff-neg" } else { "num diff-pos" },
                                        if e.budget.is_some() { "{fmt_signed_kr(diff)}" } else { "–" }
                                    }
                                }
                                if detail_open {
                                    tr { key: "detail-{eid}", class: "sheet__detail-row",
                                        td { colspan: "4",
                                            super::category_details::CategoryPurchasesDetail {
                                                category_id: eid,
                                                period_start,
                                                period_end,
                                            }
                                        }
                                    }
                                }
                                if !has_subs || !is_collapsed {
                                    for sub in e.subcategories.iter() {
                                        {
                                            let sid = sub.category_id;
                                            let sub_open = expanded().contains(&sid);
                                            rsx! {
                                                tr {
                                                    key: "sub-{sid}",
                                                    class: if sub_open { "sheet__row sheet__row--sub sheet__row--clickable sheet__row--open" } else { "sheet__row sheet__row--sub sheet__row--clickable" },
                                                    "aria-expanded": "{sub_open}",
                                                    onclick: move |_| {
                                                        let mut exp = expanded.write();
                                                        if exp.contains(&sid) {
                                                            exp.remove(&sid);
                                                        } else {
                                                            exp.insert(sid);
                                                        }
                                                    },
                                                    td { class: "sheet__name sheet__name--sub",
                                                        span { class: "sheet__branch" }
                                                        span { class: "sheet__cat-chevron", Icon { name: "chevron-right" } }
                                                        span { class: "envelope__dot", style: "background: {sub.color};" }
                                                        span { class: "sheet__name-text", "{sub.name}" }
                                                    }
                                                    td { class: "num",
                                                        if let Some(b) = sub.budget { "{fmt_kr(b)}" } else { span { class: "muted", "–" } }
                                                        if let (Some(b), Some(monthly)) = (sub.budget, sub.monthly_budget) {
                                                            if (monthly - b).abs() > Decimal::ZERO {
                                                                small { class: "sheet__carried",
                                                                    {l.s(
                                                                        format!("{} / month", fmt_kr(monthly)),
                                                                        format!("{} / mån", fmt_kr(monthly)),
                                                                    )}
                                                                }
                                                            }
                                                        }
                                                    }
                                                    td { class: if sub.spent == Decimal::ZERO { "num muted" } else { "num" }, "{fmt_kr(sub.spent)}" }
                                                    td {
                                                        class: if sub.budget.is_none() {
                                                            "num muted"
                                                        } else if difference(kind, sub.budget.unwrap_or_default(), sub.spent) < Decimal::ZERO {
                                                            "num diff-neg"
                                                        } else {
                                                            "num diff-pos"
                                                        },
                                                        if sub.budget.is_some() {
                                                            {fmt_signed_kr(difference(kind, sub.budget.unwrap_or_default(), sub.spent))}
                                                        } else {
                                                            "–"
                                                        }
                                                    }
                                                }
                                                if sub_open {
                                                    tr { key: "detail-sub-{sid}", class: "sheet__detail-row",
                                                        td { colspan: "4",
                                                            super::category_details::CategoryPurchasesDetail {
                                                                category_id: sid,
                                                                period_start,
                                                                period_end,
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !rows.is_empty() {
                    tfoot {
                        tr {
                            th { {l.t("Total", "Totalt")} }
                            td { class: "num", "{fmt_kr(total_b)}" }
                            td { class: "num", "{fmt_kr(total_a)}" }
                            td { class: if total_diff < Decimal::ZERO { "num diff-neg" } else { "num diff-pos" }, "{fmt_signed_kr(total_diff)}" }
                        }
                    }
                }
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
    period_start: NaiveDate,
    on_saved: EventHandler<()>,
    on_customize: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let suggestions: Vec<Envelope> = envelopes
        .into_iter()
        .filter(|e| e.suggested > Decimal::ZERO)
        .collect();
    let spending_total: Decimal = suggestions
        .iter()
        .filter(|e| e.kind.is_spending())
        .map(|e| e.suggested)
        .sum();
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let to_save: Vec<BudgetAmount> = suggestions
        .iter()
        .map(|e| BudgetAmount {
            category_id: e.category_id,
            amount: e.suggested,
            kind: e.kind,
            rollover: false,
        })
        .collect();
    let use_suggestion = move |_| {
        let amounts = to_save.clone();
        spawn(async move {
            saving.set(true);
            match set_budgets(amounts, period_start).await {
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
                    "A budget is just a plan for how much you want to spend on food, fun and everything else each month. The app keeps track and scales it to your budget period, so you know if something starts running out.",
                    "En budget är bara en plan för hur mycket ni vill lägga på mat, nöjen och allt annat varje månad. Appen håller koll och anpassar det till er budgetperiod, så ni vet om något börjar ta slut.",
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
                            "We looked at your last few periods and made a suggestion:",
                            "Vi har tittat på era senaste perioder och gjort ett förslag:",
                        )}
                    }
                    ul {
                        for e in suggestions.iter() {
                            li { key: "{e.category_id}", class: "{kind_class(e.kind)}",
                                span { class: "envelope__dot", style: "background: {e.color};" }
                                span { class: "budget-intro__name",
                                    "{e.name}"
                                    small { "{kind_label(l, e.kind)}" }
                                }
                                span { class: "budget-intro__amount",
                                    {l.s(
                                        format!("{} a month", fmt_kr(e.suggested)),
                                        format!("{} i månaden", fmt_kr(e.suggested)),
                                    )}
                                }
                            }
                        }
                        li { class: "budget-intro__total",
                            span { {l.t("Costs in total", "Kostnader totalt")} }
                            span { class: "budget-intro__amount", "{fmt_kr(spending_total)}" }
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
    period_start: NaiveDate,
    on_saved: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let categories = use_resource(list_categories);
    let mut values: Signal<HashMap<Uuid, String>> = use_signal(|| {
        let mut map = HashMap::new();
        for e in &envelopes {
            if let Some(b) = e.own_monthly_budget {
                map.insert(e.category_id, plain_number(b));
            }
            for sub in &e.subcategories {
                if let Some(b) = sub.monthly_budget {
                    map.insert(sub.category_id, plain_number(b));
                }
            }
        }
        map
    });
    // Section per top-level category; subcategories follow their parent.
    let mut kinds: Signal<HashMap<Uuid, BudgetKind>> =
        use_signal(|| envelopes.iter().map(|e| (e.category_id, e.kind)).collect());
    let mut rollovers: Signal<HashMap<Uuid, bool>> = use_signal(|| {
        envelopes
            .iter()
            .map(|e| (e.category_id, e.rollover))
            .collect()
    });
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let by_id: HashMap<Uuid, Envelope> = envelopes
        .iter()
        .map(|e| (e.category_id, e.clone()))
        .collect();
    let sub_by_id: HashMap<Uuid, api::models::SubcategoryEnvelope> = envelopes
        .iter()
        .flat_map(|e| {
            e.subcategories
                .iter()
                .map(|s| (s.category_id, s.clone()))
                .collect::<Vec<_>>()
        })
        .collect();

    let Some(Ok(all)) = categories() else {
        return rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } };
    };
    let all: Vec<Category> = all.into_iter().filter(|c| !c.ignored).collect();
    let tops: Vec<Category> = all
        .iter()
        .filter(|c| c.parent_id.is_none())
        .cloned()
        .collect();
    let mut subs_by_parent: HashMap<Uuid, Vec<Category>> = HashMap::new();
    let mut sub_parent: HashMap<Uuid, Uuid> = HashMap::new();
    for c in all.iter().filter(|c| c.parent_id.is_some()) {
        if let Some(pid) = c.parent_id {
            sub_parent.insert(c.id, pid);
            subs_by_parent.entry(pid).or_default().push(c.clone());
        }
    }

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

    let suggestions: HashMap<Uuid, Decimal> = envelopes
        .iter()
        .flat_map(|e| {
            let mut items = vec![(e.category_id, e.suggested)];
            for s in &e.subcategories {
                items.push((s.category_id, s.suggested));
            }
            items
        })
        .collect();
    let all_ids: Vec<Uuid> = tops
        .iter()
        .map(|c| c.id)
        .chain(subs_by_parent.values().flatten().map(|c| c.id))
        .collect();

    let kind_for = |id: &Uuid| -> BudgetKind {
        let map = kinds.read();
        if let Some(k) = map.get(id) {
            return *k;
        }
        if let Some(pid) = sub_parent.get(id) {
            if let Some(k) = map.get(pid) {
                return *k;
            }
        }
        BudgetKind::Variable
    };
    let any_suggestion = all_ids
        .iter()
        .any(|id| suggestions.get(id).is_some_and(|s| *s > Decimal::ZERO));

    let parents_with_subs: HashSet<Uuid> = subs_by_parent
        .iter()
        .filter(|(_, subs)| !subs.is_empty())
        .map(|(pid, _)| *pid)
        .collect();

    // Totals per section for the footer.
    let section_sum = |kind: BudgetKind| -> Decimal {
        all_ids
            .iter()
            .filter(|id| kind_for(id) == kind)
            .filter(|id| !parents_with_subs.contains(id))
            .filter_map(|id| values.read().get(id).and_then(|v| parse_amount(v)))
            .sum()
    };
    let income_total = section_sum(BudgetKind::Income);
    let cost_total = section_sum(BudgetKind::Fixed) + section_sum(BudgetKind::Variable);
    let savings_total = section_sum(BudgetKind::Savings);
    let left = income_total - cost_total - savings_total;

    let fill_suggestions = {
        let suggestions = suggestions.clone();
        let ids: Vec<Uuid> = all_ids
            .iter()
            .filter(|id| !parents_with_subs.contains(id))
            .copied()
            .collect();
        move |_| {
            let mut v = values.write();
            for id in &ids {
                if let Some(s) = suggestions.get(id).filter(|s| **s > Decimal::ZERO) {
                    v.insert(*id, plain_number(*s));
                }
            }
        }
    };

    let sub_parent_for_save = sub_parent.clone();
    let parents_with_subs: HashSet<Uuid> = subs_by_parent
        .iter()
        .filter(|(_, subs)| !subs.is_empty())
        .map(|(pid, _)| *pid)
        .collect();
    let parents_with_subs_for_save = parents_with_subs.clone();
    let save = move |_| {
        let mut amounts = Vec::new();
        for id in &all_ids {
            let kind = {
                let map = kinds.read();
                map.get(id)
                    .copied()
                    .or_else(|| {
                        sub_parent_for_save
                            .get(id)
                            .and_then(|pid| map.get(pid).copied())
                    })
                    .unwrap_or(BudgetKind::Variable)
            };
            // Parents with subcategories are read-only totals; clear any old
            // budget stored directly on the parent so it isn't double counted.
            if parents_with_subs_for_save.contains(id) {
                amounts.push(BudgetAmount {
                    category_id: *id,
                    amount: Decimal::ZERO,
                    kind,
                    rollover: false,
                });
                continue;
            }
            let raw = values.read().get(id).cloned().unwrap_or_default();
            let Some(amount) = parse_amount(&raw) else {
                error.set(Some(l.s(
                    format!("\u{201c}{raw}\u{201d} doesn't look like an amount."),
                    format!("\u{201d}{raw}\u{201d} ser inte ut som ett belopp."),
                )));
                return;
            };
            let is_top = !sub_parent_for_save.contains_key(id);
            amounts.push(BudgetAmount {
                category_id: *id,
                amount,
                kind,
                rollover: is_top && rollovers.read().get(id).copied().unwrap_or(false),
            });
        }
        error.set(None);
        spawn(async move {
            saving.set(true);
            match set_budgets(amounts, period_start).await {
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
                    "Write how much you expect or want for each thing in a normal month, and which part of the budget it belongs to. You can budget on both main categories and subcategories; a main category total is the sum of its subcategories. It is automatically adjusted to your budget period. Leave it empty to skip.",
                    "Skriv hur mycket ni räknar med eller vill lägga på varje sak en vanlig månad, och vilken del av budgeten den hör till. Ni kan budgetera på både huvudkategorier och underkategorier; en huvudkategoris totala budget är summan av underkategorierna. Beloppet anpassas automatiskt till er budgetperiod. Lämna tomt för att hoppa över.",
                )}
            }
            p { class: "budget-editor__hint",
                {l.t(
                    "Roll over: what's left (or overspent) at the end of the period carries into the next. If you change the monthly amount later, earlier periods are counted with the new amount.",
                    "Följer med: det som blir kvar (eller överskrids) i slutet av perioden följer med till nästa. Ändrar ni månadsbeloppet senare räknas tidigare perioder med det nya beloppet.",
                )}
            }
            for kind in KINDS {
                div { key: "{kind.as_str()}", class: "budget-editor__section {kind_class(kind)}",
                    h3 { span { class: "kind-swatch" } "{kind_label(l, kind)}" small { "{kind_hint(l, kind)}" } }
                    ul { class: "budget-editor__list",
                        for c in tops.iter().filter(|c| kind_for(&c.id) == kind).cloned() {
                            {
                                let id = c.id;
                                let suggested = by_id.get(&id).map(|e| e.suggested).unwrap_or_default();
                                let spent = by_id.get(&id).map(|e| e.spent).unwrap_or_default();
                                let value = values.read().get(&id).cloned().unwrap_or_default();
                                let rolls = rollovers.read().get(&id).copied().unwrap_or(false);
                                let subs = subs_by_parent.get(&id).cloned().unwrap_or_default();
                                let has_subs = !subs.is_empty();
                                let sub_total: Decimal = subs
                                    .iter()
                                    .filter_map(|sub| {
                                        values
                                            .read()
                                            .get(&sub.id)
                                            .and_then(|v| parse_amount(v))
                                    })
                                    .sum();
                                rsx! {
                                    li { key: "{id}", class: "budget-editor__row",
                                        span { class: "envelope__dot", style: "background: {c.color};" }
                                        label { class: "budget-editor__name", r#for: "budget-{id}",
                                            "{c.name}"
                                            if spent > Decimal::ZERO {
                                                small {
                                                    {l.s(
                                                        format!("{} so far this period", fmt_kr(spent)),
                                                        format!("{} hittills i perioden", fmt_kr(spent)),
                                                    )}
                                                }
                                            }
                                        }
                                        select {
                                            class: "input-std input-std--compact budget-editor__kind",
                                            "aria-label": l.t("Part of the budget", "Del av budgeten"),
                                            onchange: move |e| {
                                                if let Some(k) = BudgetKind::parse(&e.value()) {
                                                    kinds.write().insert(id, k);
                                                }
                                            },
                                            for k in KINDS {
                                                option { value: "{k.as_str()}", selected: k == kind, "{kind_label(l, k)}" }
                                            }
                                        }
                                        if !has_subs && suggested > Decimal::ZERO {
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
                                        if kind.is_spending() && !has_subs {
                                            label { class: "checkbox-row checkbox-row--sm budget-editor__rollover",
                                                title: l.t(
                                                    "Carry what's left (or overspent) into the next period",
                                                    "Låt det som blir kvar (eller överskrids) följa med till nästa period",
                                                ),
                                                input {
                                                    r#type: "checkbox",
                                                    checked: rolls,
                                                    oninput: move |e| { rollovers.write().insert(id, e.checked()); },
                                                }
                                                span { {l.t("Roll over", "Följer med")} }
                                            }
                                        }
                                        span { class: "budget-editor__input",
                                            if has_subs {
                                                input {
                                                    class: "input-std budget-editor__readonly",
                                                    r#type: "text",
                                                    readonly: true,
                                                    disabled: true,
                                                    tabindex: "-1",
                                                    value: "{plain_number(sub_total)}",
                                                    title: l.t(
                                                        "Total of subcategories – edit the subcategories below",
                                                        "Summa av underkategorier – ändra underkategorierna nedan",
                                                    ),
                                                }
                                            } else {
                                                input {
                                                    id: "budget-{id}",
                                                    class: "input-std",
                                                    r#type: "text",
                                                    inputmode: "numeric",
                                                    placeholder: "0",
                                                    value,
                                                    oninput: move |e| { values.write().insert(id, e.value()); },
                                                }
                                            }
                                            span { "kr" }
                                        }
                                    }
                                    for sub in subs.iter() {
                                        {
                                            let sid = sub.id;
                                            let sub_suggested = sub_by_id
                                                .get(&sid)
                                                .map(|s| s.suggested)
                                                .unwrap_or_default();
                                            let sub_spent = sub_by_id
                                                .get(&sid)
                                                .map(|s| s.spent)
                                                .unwrap_or_default();
                                            let sub_value = values.read().get(&sid).cloned().unwrap_or_default();
                                            rsx! {
                                                li { key: "{sid}", class: "budget-editor__row budget-editor__row--sub",
                                                    span { class: "budget-editor__branch" }
                                                    span { class: "envelope__dot", style: "background: {sub.color};" }
                                                    label { class: "budget-editor__name", r#for: "budget-{sid}",
                                                        "{sub.name}"
                                                        if sub_spent > Decimal::ZERO {
                                                            small {
                                                                {l.s(
                                                                    format!("{} so far this period", fmt_kr(sub_spent)),
                                                                    format!("{} hittills i perioden", fmt_kr(sub_spent)),
                                                                )}
                                                            }
                                                        }
                                                    }
                                                    if sub_suggested > Decimal::ZERO {
                                                        button {
                                                            class: "budget-editor__suggest",
                                                            title: l.t("Use the suggestion", "Använd förslaget"),
                                                            onclick: move |_| { values.write().insert(sid, plain_number(sub_suggested)); },
                                                            {l.s(
                                                                format!("Suggestion: {}", fmt_kr(sub_suggested)),
                                                                format!("Förslag: {}", fmt_kr(sub_suggested)),
                                                            )}
                                                        }
                                                    }
                                                    span { class: "budget-editor__input",
                                                        input {
                                                            id: "budget-{sid}",
                                                            class: "input-std",
                                                            r#type: "text",
                                                            inputmode: "numeric",
                                                            placeholder: "0",
                                                            value: sub_value,
                                                            oninput: move |e| { values.write().insert(sid, e.value()); },
                                                        }
                                                        span { "kr" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "budget-editor__footer",
                div { class: "budget-editor__totals",
                    p { {l.s(format!("In: {}", fmt_kr(income_total)), format!("In: {}", fmt_kr(income_total)))} }
                    p { {l.s(format!("Costs: {}", fmt_kr(cost_total)), format!("Kostnader: {}", fmt_kr(cost_total)))} }
                    p { {l.s(format!("Savings: {}", fmt_kr(savings_total)), format!("Sparande: {}", fmt_kr(savings_total)))} }
                    p { class: if left < Decimal::ZERO { "budget-editor__left diff-neg" } else { "budget-editor__left" },
                        {l.s(
                            format!("Left over: {}", fmt_signed_kr(left)),
                            format!("Kvar: {}", fmt_signed_kr(left)),
                        )}
                    }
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
pub(crate) fn parse_amount(raw: &str) -> Option<Decimal> {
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
/// Month/period label for the Budget page navigation, including the year.
fn budget_month_label(l: Lang, start: NaiveDate, end: NaiveDate) -> String {
    if start.month() == end.month() && start.year() == end.year() {
        let month = match l {
            Lang::Sv => l.month_name(start.month()).to_string(),
            Lang::En => capitalize(l.month_name(start.month())),
        };
        format!("{month} {}", start.year())
    } else {
        format!("{} {}", period_label(l, start, end), end.year())
    }
}

pub(crate) fn period_label(l: Lang, start: NaiveDate, end: NaiveDate) -> String {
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
    fn differences_and_signs() {
        let d = |s: &str| Decimal::from_str(s).unwrap();
        assert_eq!(
            difference(BudgetKind::Variable, d("3000"), d("2344")),
            d("656")
        );
        assert_eq!(
            difference(BudgetKind::Income, d("30000"), d("32000")),
            d("2000")
        );
        assert_eq!(
            fmt_signed_kr(difference(BudgetKind::Savings, d("10000"), d("2000"))),
            "−8\u{202f}000 kr"
        );
        assert_eq!(
            difference(BudgetKind::Savings, d("10000"), d("12000")),
            d("2000")
        );
        assert_eq!(fmt_signed_kr(d("656")), "+656 kr");
        assert_eq!(fmt_signed_kr(d("-300")), "\u{2212}300 kr");
        assert_eq!(fmt_signed_kr(d("0.2")), "0 kr");
        assert_eq!(percent(d("200"), d("1000")), 20.0);
        assert_eq!(percent(d("1"), d("0")), 0.0);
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
