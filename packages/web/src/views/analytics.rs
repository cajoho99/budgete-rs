use api::{
    get_budget_period, get_spending_by_category, get_spending_over_time, get_transactions,
    list_groups,
    models::{BudgetPeriodConfig, Group, PeriodUnit, SpendingOverTime, TransactionFilter},
    period::period_containing,
    set_budget_period,
};
use chrono::{Datelike, Local, Months, NaiveDate};
use dioxus::prelude::*;
use rust_decimal::{prelude::ToPrimitive, Decimal};
use std::collections::HashSet;
use ui::{
    fmt_amount, tx_amount_color, use_lang, Icon, PageHeader, Panel, SpendingChart, SpendingSeries,
    StatCard, Tone, TransactionList,
};
use uuid::Uuid;

use super::helpers::{build_groups, spend_net_expense};

// ---------------------------------------------------------------------------
// Helper: CSS class for a net value (positive = green, negative = red)
// ---------------------------------------------------------------------------

fn net_class(value: Decimal) -> &'static str {
    if value >= Decimal::ZERO {
        "time-table__net time-table__net--pos"
    } else {
        "time-table__net time-table__net--neg"
    }
}

#[derive(Clone, PartialEq)]
enum FilterMode {
    Year,
    Month,
    Custom,
    Salary,
}

/// Default budget period when the household has none stored: a monthly cycle
/// starting on the 25th, shifted off Swedish red days.
fn default_period(today: NaiveDate) -> BudgetPeriodConfig {
    BudgetPeriodConfig {
        unit: PeriodUnit::Month,
        count: 1,
        anchor: month_anchor(today.year(), today.month(), 25),
        respect_red_days: true,
    }
}

/// A valid `NaiveDate` for `day` in the given year/month, clamped down to the
/// month's last day when `day` overflows it.
fn month_anchor(year: i32, month: u32, day: u32) -> NaiveDate {
    (1..=day)
        .rev()
        .find_map(|d| NaiveDate::from_ymd_opt(year, month, d))
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(year, month, 1).unwrap())
}

/// Encodes a config's unit+count as the `<select>` option value, e.g. `month:3`.
fn duration_value(cfg: &BudgetPeriodConfig) -> String {
    let unit = match cfg.unit {
        PeriodUnit::Day => "day",
        PeriodUnit::Month => "month",
    };
    format!("{unit}:{}", cfg.count)
}

/// Keep the chart spacing accurate when dates have no transactions.
fn chart_periods(
    mut rows: Vec<SpendingOverTime>,
    start: NaiveDate,
    end: NaiveDate,
    daily: bool,
) -> Vec<SpendingOverTime> {
    let mut date = if daily {
        start
    } else {
        start.with_day(1).unwrap()
    };
    rows.reverse();
    let mut periods = Vec::new();
    while date <= end {
        let period = if rows.last().is_some_and(|row| row.period_start == date) {
            rows.pop().unwrap()
        } else {
            SpendingOverTime {
                period_start: date,
                expenses: Decimal::ZERO,
                income: Decimal::ZERO,
            }
        };
        periods.push(period);
        let next = if daily {
            date.succ_opt()
        } else {
            date.checked_add_months(Months::new(1))
        };
        let Some(next) = next else { break };
        date = next;
    }
    periods
}

/// Group the daily totals into salary periods clipped to the selected year.
fn salary_chart_periods(
    rows: Vec<SpendingOverTime>,
    config: &BudgetPeriodConfig,
    start: NaiveDate,
    end: NaiveDate,
) -> Vec<SpendingOverTime> {
    let mut rows = rows.into_iter().peekable();
    let mut periods = Vec::new();
    for offset in 0.. {
        let (period_start, period_end) = period_containing(config, start, offset);
        if period_start > end {
            break;
        }
        // A shifted payday can start the next period before its nominal boundary.
        if period_end < start {
            continue;
        }
        let mut period = SpendingOverTime {
            period_start: period_start.max(start),
            expenses: Decimal::ZERO,
            income: Decimal::ZERO,
        };
        while rows
            .peek()
            .is_some_and(|row| row.period_start <= period_end.min(end))
        {
            let row = rows.next().unwrap();
            period.expenses += row.expenses;
            period.income += row.income;
        }
        periods.push(period);
    }
    periods
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

#[component]
pub fn Analytics() -> Element {
    let today = Local::now().date_naive();
    let default_from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();

    let mut filter_mode = use_signal(|| FilterMode::Salary);

    // Selected calendar year and month
    let mut sel_month = use_signal(|| today.month());
    let mut sel_year = use_signal(|| today.year());
    let mut year_salary = use_signal(|| false);

    // Custom range state
    let mut custom_from = use_signal(|| default_from.to_string());
    let mut custom_to = use_signal(|| today.to_string());

    let mut selected_group: Signal<Option<Uuid>> = use_signal(|| None);
    let mut show_transactions = use_signal(|| false);
    let mut expanded_cats: Signal<HashSet<Uuid>> = use_signal(HashSet::new);

    // Salary / budget-period mode: load the stored config (or seed a default),
    // hold it as an editable draft, and track which period is in view.
    let saved_period = use_server_future(get_budget_period)?;
    let initial_cfg = saved_period()
        .and_then(|r| r.ok())
        .flatten()
        .unwrap_or_else(|| default_period(today));
    let mut year_period_cfg = use_signal(|| initial_cfg.clone());
    let mut period_cfg = use_signal(|| initial_cfg);
    let mut period_offset = use_signal(|| 0i32);
    let mut save_msg: Signal<Option<String>> = use_signal(|| None);

    let groups_res = use_resource(list_groups);
    let groups: Vec<Group> = groups_res().and_then(|r| r.ok()).unwrap_or_default();

    // Derive resolved NaiveDate range from whichever mode is active
    let date_from = use_memo(move || match filter_mode() {
        FilterMode::Year => NaiveDate::from_ymd_opt(sel_year(), 1, 1).unwrap(),
        FilterMode::Month => NaiveDate::from_ymd_opt(sel_year(), sel_month(), 1).unwrap(),
        FilterMode::Custom => {
            NaiveDate::parse_from_str(&custom_from(), "%Y-%m-%d").unwrap_or(default_from)
        }
        FilterMode::Salary => period_containing(&period_cfg(), today, period_offset()).0,
    });
    let date_to = use_memo(move || match filter_mode() {
        FilterMode::Year => NaiveDate::from_ymd_opt(sel_year(), 12, 31)
            .unwrap()
            .min(today),
        FilterMode::Month => {
            let (y, m) = if sel_month() == 12 {
                (sel_year() + 1, 1)
            } else {
                (sel_year(), sel_month() + 1)
            };
            NaiveDate::from_ymd_opt(y, m, 1)
                .unwrap()
                .pred_opt()
                .unwrap()
        }
        FilterMode::Custom => NaiveDate::parse_from_str(&custom_to(), "%Y-%m-%d").unwrap_or(today),
        FilterMode::Salary => period_containing(&period_cfg(), today, period_offset()).1,
    });

    let category_spend_res = use_resource(move || {
        let from = date_from();
        let to = date_to();
        let gid = selected_group();
        async move { get_spending_by_category(from, to, gid).await }
    });

    let person_res = use_resource(move || {
        let from = date_from();
        let to = date_to();
        let gid = selected_group();
        async move { api::get_spending_by_person(from, to, gid).await }
    });

    let daily = use_memo(move || match filter_mode() {
        FilterMode::Month => true,
        FilterMode::Salary => (date_to() - date_from()).num_days() < 31,
        FilterMode::Year | FilterMode::Custom => false,
    });
    let salary_year = use_memo(move || filter_mode() == FilterMode::Year && year_salary());
    let series_query = use_memo(move || {
        (
            date_from(),
            date_to(),
            selected_group(),
            daily() || salary_year(),
        )
    });
    let over_time_res = use_resource(move || {
        let query = series_query();
        async move {
            let (from, to, group, daily) = query;
            (query, get_spending_over_time(from, to, group, daily).await)
        }
    });
    let series =
        over_time_res().and_then(|(query, result)| (query == series_query()).then_some(result));

    let transactions_res = use_resource(move || {
        let from = date_from();
        let to = date_to();
        let gid = selected_group();
        let visible = show_transactions();
        async move {
            if !visible {
                return Ok(Vec::new());
            }
            get_transactions(TransactionFilter {
                date_from: Some(from),
                date_to: Some(to),
                group_id: gid,
                exclude_ignored: true,
                ..Default::default()
            })
            .await
        }
    });

    // Totals summed across all returned rows (used by summary cards)
    let (total_expenses, total_income) = match &series {
        Some(Ok(rows)) => {
            let exp: Decimal = rows.iter().map(|r| r.expenses).sum();
            let inc: Decimal = rows.iter().map(|r| r.income).sum();
            (exp, inc)
        }
        _ => (Decimal::ZERO, Decimal::ZERO),
    };
    let net = total_income - total_expenses;

    let l = use_lang();

    // Human-readable label for the selected range
    let range_label: String = match filter_mode() {
        FilterMode::Year if sel_year() == today.year() => l.s(
            format!("{} year to date", sel_year()),
            format!("{} hittills", sel_year()),
        ),
        FilterMode::Year => sel_year().to_string(),
        FilterMode::Month => format!("{} {}", l.month_name(sel_month()), sel_year()),
        FilterMode::Custom | FilterMode::Salary => format!("{} — {}", date_from(), date_to()),
    };
    let net_color = tx_amount_color(net).to_string();

    let pill_class = move |mode: FilterMode| {
        if filter_mode() == mode {
            "mode-pill mode-pill--active"
        } else {
            "mode-pill"
        }
    };

    rsx! {
        div {
            class: "view",
            PageHeader {
                eyebrow: capitalize(&range_label),
                title: l.t("Trends", "Trender"),
                subtitle: l.t(
                    "Spending and income over time, by category and project.",
                    "Utgifter och inkomster över tid, per kategori och projekt.",
                ),
                // Mode toggle pills
                div {
                    class: "analytics-mode-toggle",
                    role: "group",
                    "aria-label": l.t("Period type", "Periodtyp"),
                    button {
                        class: pill_class(FilterMode::Salary),
                        "aria-pressed": filter_mode() == FilterMode::Salary,
                        onclick: move |_| filter_mode.set(FilterMode::Salary),
                        {l.t("Salary period", "Löneperiod")}
                    }
                    button {
                        class: pill_class(FilterMode::Year),
                        "aria-pressed": filter_mode() == FilterMode::Year,
                        onclick: move |_| filter_mode.set(FilterMode::Year),
                        {l.t("Year", "År")}
                    }
                    button {
                        class: pill_class(FilterMode::Month),
                        "aria-pressed": filter_mode() == FilterMode::Month,
                        onclick: move |_| filter_mode.set(FilterMode::Month),
                        {l.t("Month", "Månad")}
                    }
                    button {
                        class: pill_class(FilterMode::Custom),
                        "aria-pressed": filter_mode() == FilterMode::Custom,
                        onclick: move |_| filter_mode.set(FilterMode::Custom),
                        {l.t("Pick dates", "Välj datum")}
                    }
                }
            }

            // --- Filter fields ---
            Panel {
                title: l.t("Period & filters", "Period & filter"),
                icon: "calendar",
                tone: Tone::Butter,
                class: "analytics-filter-panel",
                div { class: "analytics-filters",

                    // Month mode fields
                    if matches!(filter_mode(), FilterMode::Month) {
                        div { class: "form-field",
                            label { class: "filter-label", {l.t("Month", "Månad")} }
                            select {
                                class: "input-std",
                                value: "{sel_month()}",
                                onchange: move |e: Event<FormData>| {
                                    if let Ok(v) = e.value().parse::<u32>() {
                                        sel_month.set(v);
                                    }
                                },
                                for m in 1u32..=12 {
                                    option {
                                        value: "{m}",
                                        selected: sel_month() == m,
                                        {capitalize(l.month_name(m))}
                                    }
                                }
                            }
                        }
                    }
                    if matches!(filter_mode(), FilterMode::Year | FilterMode::Month) {
                        div { class: "form-field",
                            label { class: "filter-label", r#for: "analytics-year", {l.t("Year", "År")} }
                            select {
                                class: "input-std",
                                id: "analytics-year",
                                value: "{sel_year()}",
                                onchange: move |e: Event<FormData>| {
                                    if let Ok(v) = e.value().parse::<i32>() {
                                        sel_year.set(v);
                                    }
                                },
                                for y in (today.year() - 5)..=(today.year()) {
                                    option {
                                        value: "{y}",
                                        selected: sel_year() == y,
                                        "{y}"
                                    }
                                }
                            }
                        }
                    }

                    if filter_mode() == FilterMode::Year {
                        div { class: "form-field",
                            label { class: "filter-label", r#for: "analytics-year-grouping", {l.t("Group by", "Gruppera per")} }
                            select {
                                id: "analytics-year-grouping",
                                class: "input-std",
                                onchange: move |e| year_salary.set(e.value() == "salary"),
                                option { value: "calendar", selected: !year_salary(), {l.t("Calendar months", "Kalendermånader")} }
                                option { value: "salary", selected: year_salary(), {l.t("Salary periods", "Löneperioder")} }
                            }
                        }
                    }

                    // Custom range fields
                    if matches!(filter_mode(), FilterMode::Custom) {
                        div { class: "form-field",
                            label { class: "filter-label", {l.t("From", "Från")} }
                            input {
                                r#type: "date",
                                class: "input-std",
                                value: custom_from(),
                                oninput: move |e| custom_from.set(e.value()),
                            }
                        }
                        div { class: "form-field",
                            label { class: "filter-label", {l.t("To", "Till")} }
                            input {
                                r#type: "date",
                                class: "input-std",
                                value: custom_to(),
                                oninput: move |e| custom_to.set(e.value()),
                            }
                        }
                    }

                    // Salary / budget-period fields
                    if matches!(filter_mode(), FilterMode::Salary) {
                        div { class: "form-field",
                            label { class: "filter-label", {l.t("Duration", "Längd")} }
                            select {
                                class: "input-std",
                                value: duration_value(&period_cfg()),
                                onchange: move |e: Event<FormData>| {
                                    if let Some((u, c)) = e.value().split_once(':') {
                                        if let Ok(count) = c.parse::<i32>() {
                                            period_cfg
                                                .with_mut(|cfg| {
                                                    cfg.unit = if u == "day" {
                                                        PeriodUnit::Day
                                                    } else {
                                                        PeriodUnit::Month
                                                    };
                                                    cfg.count = count;
                                                });
                                            period_offset.set(0);
                                        }
                                    }
                                },
                                option { value: "day:1", selected: duration_value(&period_cfg()) == "day:1", {l.t("1 day", "1 dag")} }
                                option { value: "day:7", selected: duration_value(&period_cfg()) == "day:7", {l.t("7 days", "7 dagar")} }
                                option { value: "day:14", selected: duration_value(&period_cfg()) == "day:14", {l.t("14 days", "14 dagar")} }
                                option { value: "month:1", selected: duration_value(&period_cfg()) == "month:1", {l.t("1 month", "1 månad")} }
                                option { value: "month:2", selected: duration_value(&period_cfg()) == "month:2", {l.t("2 months (bi-monthly)", "2 månader (varannan månad)")} }
                                option { value: "month:3", selected: duration_value(&period_cfg()) == "month:3", {l.t("3 months (quarterly)", "3 månader (kvartal)")} }
                                option { value: "month:12", selected: duration_value(&period_cfg()) == "month:12", {l.t("12 months (yearly)", "12 månader (år)")} }
                            }
                        }

                        if matches!(period_cfg().unit, PeriodUnit::Month) {
                            div { class: "form-field",
                                label { class: "filter-label", {l.t("Start day", "Startdag")} }
                                input {
                                    r#type: "number",
                                    class: "input-std",
                                    min: "1",
                                    max: "31",
                                    value: "{period_cfg().anchor.day()}",
                                    oninput: move |e| {
                                        if let Ok(day) = e.value().parse::<u32>() {
                                            period_cfg
                                                .with_mut(|cfg| {
                                                    cfg.anchor = month_anchor(
                                                        cfg.anchor.year(),
                                                        cfg.anchor.month(),
                                                        day.clamp(1, 31),
                                                    );
                                                });
                                            period_offset.set(0);
                                        }
                                    },
                                }
                            }
                            if period_cfg().count > 1 {
                                div { class: "form-field",
                                    label { class: "filter-label", {l.t("Start month", "Startmånad")} }
                                    select {
                                        class: "input-std",
                                        value: "{period_cfg().anchor.month()}",
                                        onchange: move |e: Event<FormData>| {
                                            if let Ok(m) = e.value().parse::<u32>() {
                                                period_cfg
                                                    .with_mut(|cfg| {
                                                        cfg.anchor = month_anchor(
                                                            cfg.anchor.year(),
                                                            m,
                                                            cfg.anchor.day(),
                                                        );
                                                    });
                                                period_offset.set(0);
                                            }
                                        },
                                        for m in 1u32..=12 {
                                            option {
                                                value: "{m}",
                                                selected: period_cfg().anchor.month() == m,
                                                {capitalize(l.month_name(m))}
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "form-field",
                                label { class: "filter-label", "\u{00a0}" }
                                label { class: "checkbox-row",
                                    input {
                                        r#type: "checkbox",
                                        checked: period_cfg().respect_red_days,
                                        oninput: move |e| {
                                            period_cfg.with_mut(|cfg| cfg.respect_red_days = e.checked());
                                            period_offset.set(0);
                                        },
                                    }
                                    span { {l.t("Respect red days", "Ta hänsyn till röda dagar")} }
                                }
                            }
                        } else {
                            div { class: "form-field",
                                label { class: "filter-label", {l.t("Start date", "Startdatum")} }
                                input {
                                    r#type: "date",
                                    class: "input-std",
                                    value: "{period_cfg().anchor}",
                                    oninput: move |e| {
                                        if let Ok(d) = NaiveDate::parse_from_str(&e.value(), "%Y-%m-%d") {
                                            period_cfg.with_mut(|cfg| cfg.anchor = d);
                                            period_offset.set(0);
                                        }
                                    },
                                }
                            }
                        }

                        div { class: "form-field",
                            label { class: "filter-label", "\u{00a0}" }
                            button {
                                class: "btn-primary btn-primary--sm",
                                onclick: move |_| {
                                    let cfg = period_cfg();
                                    spawn(async move {
                                        match set_budget_period(cfg.clone()).await {
                                            Ok(_) => {
                                                year_period_cfg.set(cfg);
                                                save_msg.set(Some(l.t("Saved", "Sparat").to_string()));
                                            }
                                            Err(e) => {
                                                save_msg.set(Some(format!("{}: {e}", l.t("Error", "Fel"))))
                                            }
                                        }
                                    });
                                },
                                {l.t("Save period", "Spara period")}
                            }
                        }
                    }

                    // Project filter — always visible
                    if !groups.is_empty() {
                        div { class: "form-field",
                            label { class: "filter-label", {l.t("Project", "Projekt")} }
                            select {
                                class: "input-std",
                                onchange: move |e: Event<FormData>| {
                                    selected_group.set(Uuid::parse_str(&e.value()).ok());
                                },
                                option { value: "", {l.t("All projects", "Alla projekt")} }
                                for g in groups.iter() {
                                    option { value: "{g.id}", "{g.name}" }
                                }
                            }
                        }
                    }
                }

                // --- Salary period navigation ---
                if matches!(filter_mode(), FilterMode::Salary) {
                    div { class: "salary-nav",
                        button {
                            class: "btn-ghost btn-ghost--sm",
                            onclick: move |_| period_offset.set(period_offset() - 1),
                            Icon { name: "chevron-left" }
                            {l.t("Prev", "Föregående")}
                        }
                        span { class: "salary-nav__label", "{range_label}" }
                        button {
                            class: "btn-ghost btn-ghost--sm",
                            // The period at offset 0 contains today; any later period
                            // hasn't started yet, so don't allow navigating into the future.
                            disabled: period_offset() >= 0,
                            onclick: move |_| period_offset.set(period_offset() + 1),
                            {l.t("Next", "Nästa")}
                            Icon { name: "chevron-right" }
                        }
                        button {
                            class: "btn-text",
                            onclick: move |_| period_offset.set(0),
                            {l.t("This period", "Denna period")}
                        }
                        if let Some(msg) = save_msg() {
                            span { class: "salary-nav__saved", "{msg}" }
                        }
                    }
                }
            }

            // --- Summary cards ---
            div { class: "grid-3 analytics-summary",
                StatCard {
                    label: l.t("Money out", "Pengar ut").to_string(),
                    value: fmt_amount(total_expenses),
                    sub_label: None,
                    value_color: "var(--expense)".to_string(),
                    icon: "trending-down",
                    tone: Tone::Pink,
                }
                StatCard {
                    label: l.t("Money in", "Pengar in").to_string(),
                    value: fmt_amount(total_income),
                    sub_label: None,
                    value_color: "var(--income)".to_string(),
                    icon: "trending-up",
                    tone: Tone::Green,
                }
                StatCard {
                    label: l.t("Left over", "Kvar").to_string(),
                    value: fmt_amount(net),
                    sub_label: None,
                    value_color: net_color,
                    icon: "wallet",
                    tone: Tone::Butter,
                }
            }

            // --- Overview section ---
            // Plot calendar months for Year and days for a month or short salary period.
            match series {
                None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                Some(Ok(rows)) if rows.is_empty() => rsx! {
                    p { class: "empty-state analytics-empty",
                        {l.t("Nothing to show for this period.", "Inget att visa för den här perioden.")}
                    }
                },
                Some(Ok(rows)) if daily() => {
                    let periods = chart_periods(rows, date_from(), date_to(), true);
                    let has_income = periods.iter().any(|period| !period.income.is_zero());
                    rsx! {
                        Panel {
                            title: l.t("Spending by day", "Utgifter per dag"),
                            icon: "calendar",
                            tone: Tone::Ice,
                            SpendingChart { periods: periods.clone(), daily: true, series: SpendingSeries::Expenses }
                        }
                        if has_income {
                            Panel {
                                title: l.t("Income by day", "Inkomster per dag"),
                                icon: "chart",
                                tone: Tone::Ice,
                                SpendingChart { periods, daily: true, series: SpendingSeries::Income }
                            }
                        }
                    }
                },
                Some(Ok(rows)) if filter_mode() == FilterMode::Year => {
                    let use_salary = salary_year();
                    let periods = if use_salary {
                        salary_chart_periods(rows, &year_period_cfg(), date_from(), date_to())
                    } else {
                        chart_periods(rows, date_from(), date_to(), false)
                    };
                    rsx! {
                        Panel {
                            title: if use_salary { l.t("Spending and income by salary period", "Utgifter och inkomster per löneperiod") }
                                   else { l.t("Spending and income by month", "Utgifter och inkomster per månad") },
                            icon: "calendar",
                            tone: Tone::Ice,
                            if use_salary {
                                p { class: "field-hint",
                                    {l.t("Salary periods are limited to dates within the selected year.", "Löneperioderna omfattar bara datum inom det valda året.")}
                                }
                            }
                            SpendingChart { periods: periods.clone(), daily: false, salary_periods: use_salary }
                        }
                        Panel {
                            title: if use_salary { l.t("Net cash flow by salary period", "Nettoflöde per löneperiod") }
                                   else { l.t("Net cash flow by month", "Nettoflöde per månad") },
                            icon: "chart",
                            tone: Tone::Ice,
                            SpendingChart { periods: periods.clone(), daily: false, salary_periods: use_salary, series: SpendingSeries::Net }
                        }
                        SpendingBreakdown { rows: periods, total_expenses, total_income, salary_periods: use_salary }
                    }
                },
                Some(Ok(rows)) if rows.len() == 1 || matches!(filter_mode(), FilterMode::Salary) => rsx! {},
                Some(Ok(rows)) => rsx! {
                    SpendingBreakdown { rows, total_expenses, total_income }
                },
            }

            // --- By category ---
            Panel {
                title: l.t("By category", "Per kategori"),
                icon: "pie",
                tone: Tone::Pink,
            match category_spend_res() {
                None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                Some(Ok(cats)) if cats.is_empty() => rsx! {
                    p { class: "empty-state",
                        {l.t("No sorted purchases in this period.", "Inga sorterade köp under den här perioden.")}
                    }
                },
                Some(Ok(cats)) => {
                    let cat_groups = build_groups(&cats);
                    // Bar widths are a share of total *net* spending: each
                    // category's expenses minus any income booked to it. A
                    // category reimbursed to net-positive contributes nothing.
                    let total: f64 = cat_groups
                        .iter()
                        .filter_map(|g| g.net_expense().to_f64())
                        .sum();
                    rsx! {
                        div {
                            class: "cat-bars",
                            // Column headers: expense (debit) and income (credit).
                            div { class: "cat-bars__head",
                                span { class: "cat-bars__head-spacer" }
                                // Empty cell matching the per-row percentage column.
                                span { class: "cat-bar__pct" }
                                span { class: "cat-bar__debit", {l.t("Out", "Ut")} }
                                span { class: "cat-bar__credit", {l.t("In", "In")} }
                                span { class: "cat-bar__net", {l.t("Left over", "Kvar")} }
                            }
                            for group in cat_groups.iter() {
                                {
                                    let gid = group.id;
                                    let has_subs = !group.subcategories.is_empty();
                                    let pct = group.net_expense().to_f64()
                                        .map(|v| if total > 0.0 { v / total * 100.0 } else { 0.0 })
                                        .unwrap_or(0.0);
                                    let group_net = group.net();
                                    let label_class = if has_subs {
                                        "cat-bar__label-row cat-bar__label-row--clickable"
                                    } else {
                                        "cat-bar__label-row"
                                    };
                                    let arrow_class = if expanded_cats().contains(&gid) {
                                        "expand-arrow expand-arrow--open"
                                    } else {
                                        "expand-arrow"
                                    };
                                    rsx! {
                                        div {
                                            key: "{gid}",
                                            class: "cat-bar",
                                            div {
                                                class: "cat-bar__label-row-wrap",
                                                div {
                                                    class: "{label_class}",
                                                    onclick: move |_| {
                                                        if has_subs {
                                                            let mut exp = expanded_cats.write();
                                                            if exp.contains(&gid) {
                                                                exp.remove(&gid);
                                                            } else {
                                                                exp.insert(gid);
                                                            }
                                                        }
                                                    },
                                                    span {
                                                        class: "cat-bar__name-group",
                                                        span {
                                                            class: "color-dot color-dot--md",
                                                            style: "background: {group.color};",
                                                        }
                                                        "{group.name}"
                                                        if has_subs {
                                                            span { class: "{arrow_class}", "▶" }
                                                        }
                                                    }
                                                    span { class: "cat-bar__pct", "{pct:.1}%" }
                                                    // Debit (expense) column — always reserved so figures align.
                                                    span { class: "cat-bar__debit",
                                                        if group.expenses > Decimal::ZERO {
                                                            "{fmt_amount(group.expenses)}"
                                                        }
                                                    }
                                                    // Credit (income) column — always reserved so figures align.
                                                    span { class: "cat-bar__credit",
                                                        if group.income > Decimal::ZERO {
                                                            "{fmt_amount(group.income)}"
                                                        }
                                                    }
                                                    // Net column (income − expenses), coloured by sign.
                                                    span {
                                                        class: "cat-bar__net",
                                                        style: "color: {tx_amount_color(group_net)};",
                                                        "{fmt_amount(group_net)}"
                                                    }
                                                }
                                                div {
                                                    class: "cat-bar__track",
                                                    div { class: "cat-bar__tint", style: "background: {group.color};" }
                                                    div {
                                                        class: "cat-bar__fill",
                                                        style: "background: {group.color}; width: {pct:.1}%;",
                                                    }
                                                }
                                            }
                                            if expanded_cats().contains(&gid) && has_subs {
                                                div {
                                                    class: "cat-bar__subs",
                                                    for sub in group.subcategories.iter() {
                                                        {
                                                            let sub_pct = spend_net_expense(sub).to_f64()
                                                                .map(|v| if total > 0.0 { v / total * 100.0 } else { 0.0 })
                                                                .unwrap_or(0.0);
                                                            let sub_net = sub.income - sub.expenses;
                                                            rsx! {
                                                                div {
                                                                    key: "{sub.category_id}",
                                                                    class: "cat-bar__sub",
                                                                    div {
                                                                        class: "cat-bar__sub-label-row",
                                                                        span {
                                                                            class: "cat-bar__sub-name-group",
                                                                            span {
                                                                                class: "color-dot color-dot--sm",
                                                                                style: "background: {sub.category_color};",
                                                                            }
                                                                            "{sub.category_name}"
                                                                        }
                                                                        span { class: "cat-bar__sub-pct", "{sub_pct:.1}%" }
                                                                        span { class: "cat-bar__debit cat-bar__debit--sm",
                                                                            if sub.expenses > Decimal::ZERO {
                                                                                "{fmt_amount(sub.expenses)}"
                                                                            }
                                                                        }
                                                                        span { class: "cat-bar__credit cat-bar__credit--sm",
                                                                            if sub.income > Decimal::ZERO {
                                                                                "{fmt_amount(sub.income)}"
                                                                            }
                                                                        }
                                                                        span {
                                                                            class: "cat-bar__net cat-bar__net--sm",
                                                                            style: "color: {tx_amount_color(sub_net)};",
                                                                            "{fmt_amount(sub_net)}"
                                                                        }
                                                                    }
                                                                    div {
                                                                        class: "cat-bar__track cat-bar__track--sm",
                                                                        div { class: "cat-bar__tint", style: "background: {sub.category_color};" }
                                                                        div {
                                                                            class: "cat-bar__fill cat-bar__fill--sm",
                                                                            style: "background: {sub.category_color}; width: {sub_pct:.1}%;",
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
                        }
                    }
                },
            }
            }

            // --- Per person (who it was for) ---
            if let Some(Ok(rows)) = person_res() {
                super::per_person::PerPersonPanel { rows }
            }

            // --- Transaction drill-down ---
            Panel {
                title: l.t("History", "Historik"),
                icon: "list",
                tone: Tone::Lilac,
                class: "analytics-tx-panel",
                actions: rsx! {
                    button {
                        onclick: move |_| show_transactions.set(!show_transactions()),
                        class: "btn-ghost",
                        "aria-expanded": "{show_transactions()}",
                        if show_transactions() {
                            {l.t("Hide", "Dölj")}
                        } else {
                            {l.t("Show all", "Visa alla")}
                        }
                    }
                },
                if show_transactions() {
                    match transactions_res() {
                        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                        Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                        Some(Ok(txs)) => rsx! {
                            TransactionList { transactions: txs, classify_action: None }
                        },
                    }
                } else {
                    p { class: "empty-state",
                        {l.t(
                            "Every purchase and payment in this period (except categories that don't count).",
                            "Alla köp och inbetalningar under perioden (utom kategorier som inte räknas).",
                        )}
                    }
                }
            }
        }
    }
}

/// Uppercase the first letter (Swedish month names are lowercase).
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[component]
fn SpendingBreakdown(
    rows: Vec<SpendingOverTime>,
    total_expenses: Decimal,
    total_income: Decimal,
    #[props(default)] salary_periods: bool,
) -> Element {
    let l = use_lang();
    let net = total_income - total_expenses;
    rsx! {
        Panel {
            title: if salary_periods { l.t("Salary period breakdown", "Per löneperiod") } else { l.t("Monthly breakdown", "Per månad") },
            icon: "calendar",
            tone: Tone::Ice,
            div {
                class: "time-table",
                div {
                    class: "time-table__header",
                    span { {if salary_periods { l.t("Period starts", "Perioden börjar") } else { l.t("Period", "Period") }} }
                    span { class: "time-table__header-r", {l.t("Money out", "Pengar ut")} }
                    span { class: "time-table__header-r", {l.t("Money in", "Pengar in")} }
                    span { class: "time-table__header-r", {l.t("Left over", "Kvar")} }
                }
                for row in rows.iter() {
                    {
                        let row_net = row.income - row.expenses;
                        rsx! {
                            div {
                                key: "{row.period_start}",
                                class: "time-table__row",
                                span { class: "time-table__period", {row.period_start.format(if salary_periods { "%Y-%m-%d" } else { "%Y-%m" }).to_string()} }
                                span { class: "time-table__expense", "{fmt_amount(row.expenses)}" }
                                span { class: "time-table__income",  "{fmt_amount(row.income)}" }
                                span { class: "{net_class(row_net)}", "{fmt_amount(row_net)}" }
                            }
                        }
                    }
                }
                div {
                    class: "time-table__row time-table__row--total",
                    span { class: "time-table__period", {l.t("Total", "Totalt")} }
                    span { class: "time-table__expense", "{fmt_amount(total_expenses)}" }
                    span { class: "time-table__income", "{fmt_amount(total_income)}" }
                    span { class: "{net_class(net)}", "{fmt_amount(net)}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_groups_daily_totals_at_shifted_paydays() {
        let date = |month, day| NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        let config = BudgetPeriodConfig {
            unit: PeriodUnit::Month,
            count: 1,
            anchor: date(1, 25),
            respect_red_days: true,
        };
        // January 25 falls on a Sunday, so the new period starts on Friday the 23rd.
        let rows = vec![
            SpendingOverTime {
                period_start: date(1, 22),
                expenses: Decimal::from(100),
                income: Decimal::ZERO,
            },
            SpendingOverTime {
                period_start: date(1, 23),
                expenses: Decimal::ZERO,
                income: Decimal::from(2000),
            },
            SpendingOverTime {
                period_start: date(2, 1),
                expenses: Decimal::from(50),
                income: Decimal::ZERO,
            },
        ];
        let periods = salary_chart_periods(rows, &config, date(1, 1), date(2, 2));
        assert_eq!(periods.len(), 2);
        assert_eq!(periods[0].period_start, date(1, 1));
        assert_eq!(periods[0].expenses, Decimal::from(100));
        assert_eq!(periods[1].period_start, date(1, 23));
        assert_eq!(periods[1].expenses, Decimal::from(50));
        assert_eq!(periods[1].income, Decimal::from(2000));
    }

    #[test]
    fn year_starts_inside_a_period_shifted_into_december() {
        let start = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let config = BudgetPeriodConfig {
            unit: PeriodUnit::Month,
            count: 1,
            anchor: start.succ_opt().unwrap(),
            respect_red_days: true,
        };
        let row = SpendingOverTime {
            period_start: start,
            expenses: Decimal::from(80),
            income: Decimal::ZERO,
        };
        assert_eq!(
            salary_chart_periods(vec![row.clone()], &config, start, start),
            vec![row]
        );
    }

    #[test]
    fn chart_includes_days_without_transactions_across_months() {
        let date = |month, day| NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        let purchase = SpendingOverTime {
            period_start: date(2, 1),
            expenses: Decimal::from(100),
            income: Decimal::ZERO,
        };
        let periods = chart_periods(vec![purchase.clone()], date(1, 31), date(2, 2), true);
        assert_eq!(periods.len(), 3);
        assert_eq!(periods[0].period_start, date(1, 31));
        assert_eq!(periods[0].expenses, Decimal::ZERO);
        assert_eq!(periods[1], purchase);
        assert_eq!(periods[2].period_start, date(2, 2));
        assert_eq!(periods[2].income, Decimal::ZERO);
    }
}
