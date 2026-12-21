//! A calendar of the current budget period listing each day's purchases.

use std::collections::HashMap;

use api::models::DaySpending;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use dioxus::prelude::*;
use ui::{fmt_kr, use_lang, Lang, Panel, Tone};

use crate::Route;

/// Week rows (Monday–Sunday) covering the inclusive range `[start, end]`.
fn calendar_weeks(start: NaiveDate, end: NaiveDate) -> Vec<Vec<NaiveDate>> {
    if start > end {
        return Vec::new();
    }
    let offset = start.weekday().num_days_from_monday() as i64;
    let mut cursor = start - Duration::days(offset);
    let mut weeks = Vec::new();
    while cursor <= end {
        let week: Vec<NaiveDate> = (0..7).map(|d| cursor + Duration::days(d)).collect();
        weeks.push(week);
        cursor += Duration::days(7);
    }
    weeks
}

fn weekday_name(l: Lang, wd: Weekday) -> &'static str {
    match (l, wd) {
        (Lang::En, Weekday::Mon) => "Monday",
        (Lang::En, Weekday::Tue) => "Tuesday",
        (Lang::En, Weekday::Wed) => "Wednesday",
        (Lang::En, Weekday::Thu) => "Thursday",
        (Lang::En, Weekday::Fri) => "Friday",
        (Lang::En, Weekday::Sat) => "Saturday",
        (Lang::En, Weekday::Sun) => "Sunday",
        (Lang::Sv, Weekday::Mon) => "måndag",
        (Lang::Sv, Weekday::Tue) => "tisdag",
        (Lang::Sv, Weekday::Wed) => "onsdag",
        (Lang::Sv, Weekday::Thu) => "torsdag",
        (Lang::Sv, Weekday::Fri) => "fredag",
        (Lang::Sv, Weekday::Sat) => "lördag",
        (Lang::Sv, Weekday::Sun) => "söndag",
    }
}

fn month_name(l: Lang, month: u32) -> String {
    let name = l.month_name(month);
    if l == Lang::En {
        let mut chars = name.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    } else {
        name.to_string()
    }
}

fn format_day(l: Lang, date: NaiveDate) -> String {
    format!(
        "{} {} {}",
        weekday_name(l, date.weekday()),
        date.day(),
        month_name(l, date.month())
    )
}

#[component]
pub fn PurchaseCalendar(
    period_start: NaiveDate,
    period_end: NaiveDate,
    today: NaiveDate,
    days: Vec<DaySpending>,
) -> Element {
    let l = use_lang();
    let by_day: HashMap<NaiveDate, &DaySpending> = days.iter().map(|d| (d.date, d)).collect();
    let initial = if today >= period_start && today <= period_end {
        today
    } else if let Some(last) = days.last() {
        last.date
    } else {
        period_start
    };
    let mut selected = use_signal(|| initial);
    let weeks = calendar_weeks(period_start, period_end);
    let selected_date = selected();
    let selected_day = by_day.get(&selected_date).copied();

    rsx! {
        Panel {
            title: l.t("Purchases by day", "Köp per dag"),
            icon: "calendar",
            tone: Tone::Ice,
            class: "calendar-panel",
            actions: rsx! {
                Link { to: Route::Transactions {}, class: "btn-text",
                    {l.t("History", "Historik")}
                }
            },
            p { class: "insights-hint",
                {l.s(
                    format!("Every purchase from {} to {}, day by day.", period_start, period_end),
                    format!("Alla köp från {} till {}, dag för dag.", period_start, period_end),
                )}
            }
            div { class: "cal",
                div { class: "cal__weekdays",
                    for wd in [
                        l.t("Mon", "Mån"),
                        l.t("Tue", "Tis"),
                        l.t("Wed", "Ons"),
                        l.t("Thu", "Tor"),
                        l.t("Fri", "Fre"),
                        l.t("Sat", "Lör"),
                        l.t("Sun", "Sön"),
                    ] {
                        span { class: "cal__weekday", "{wd}" }
                    }
                }
                div { class: "cal__weeks",
                    for (wi, week) in weeks.iter().enumerate() {
                        div { key: "week-{wi}", class: "cal__week",
                            for date in week.iter().copied() {
                                {
                                    let in_period = date >= period_start && date <= period_end;
                                    let day = by_day.get(&date);
                                    let is_selected = date == selected_date;
                                    let is_today = date == today;
                                    let mut class = String::from("cal-day");
                                    if !in_period {
                                        class.push_str(" cal-day--outside");
                                    }
                                    if is_today {
                                        class.push_str(" cal-day--today");
                                    }
                                    if is_selected {
                                        class.push_str(" cal-day--selected");
                                    }
                                    if day.is_some() {
                                        class.push_str(" cal-day--has-spend");
                                    }
                                    rsx! {
                                        button {
                                            key: "{date}",
                                            class: "{class}",
                                            disabled: !in_period,
                                            "aria-label": "{format_day(l, date)}",
                                            "aria-pressed": "{is_selected && in_period}",
                                            onclick: move |_| {
                                                if in_period {
                                                    selected.set(date);
                                                }
                                            },
                                            span { class: "cal-day__num", "{date.day()}" }
                                            if let Some(day) = day {
                                                span { class: "cal-day__total", "{fmt_kr(day.total)}" }
                                                span { class: "cal-day__count",
                                                    {l.s(
                                                        format!("{} purchases", day.purchases.len()),
                                                        format!("{} köp", day.purchases.len()),
                                                    )}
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

            div { class: "cal-detail",
                div { class: "cal-detail__head",
                    h3 { {format_day(l, selected_date)} }
                    if let Some(day) = selected_day {
                        span { class: "cal-detail__total", "{fmt_kr(day.total)}" }
                    }
                }
                if let Some(day) = selected_day {
                    ul { class: "cal-detail__list",
                        for (i, p) in day.purchases.iter().enumerate() {
                            li { key: "{i}-{p.description}-{p.amount}", class: "cal-purchase",
                                div { class: "cal-purchase__main",
                                    p { class: "cal-purchase__name", "{p.description}" }
                                    p { class: "cal-purchase__meta",
                                        if let Some(name) = p.category_name.as_ref() {
                                            if let Some(color) = p.category_color.as_ref() {
                                                span { class: "envelope__dot", style: "background: {color};" }
                                            }
                                            "{name}"
                                        } else {
                                            {l.t("Unsorted", "Osorterat")}
                                        }
                                    }
                                }
                                span { class: "cal-purchase__amount", "{fmt_kr(p.amount)}" }
                            }
                        }
                    }
                } else {
                    p { class: "empty-state",
                        {l.t("No purchases on this day.", "Inga köp den här dagen.")}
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
    fn weeks_start_on_monday_and_cover_the_range() {
        let start = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(); // Monday
        let end = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap(); // Tuesday
        let weeks = calendar_weeks(start, end);
        assert_eq!(weeks.len(), 5);
        assert_eq!(weeks[0][0], start);
        assert_eq!(weeks[4][1], end);
        // A period starting mid-week still starts the grid on Monday.
        let start = NaiveDate::from_ymd_opt(2026, 6, 3).unwrap(); // Wednesday
        let end = NaiveDate::from_ymd_opt(2026, 6, 10).unwrap(); // Wednesday
        let weeks = calendar_weeks(start, end);
        assert_eq!(weeks[0][0], NaiveDate::from_ymd_opt(2026, 6, 1).unwrap());
        assert_eq!(weeks.last().unwrap()[2], end);
    }
}
