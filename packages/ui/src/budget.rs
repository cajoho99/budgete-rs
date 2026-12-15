//! Plain-language budget status, kept free of UI so it can be unit tested.

use chrono::{Datelike, NaiveDate};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::moon_mood::Mood;

/// How full one category's envelope is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeStatus {
    /// Under 75 % used.
    Plenty,
    /// 75 % used or more, but not all of it.
    RunningLow,
    /// Exactly used up (e.g. rent paid in full).
    AllUsed,
    /// More spent than budgeted.
    Over,
}

pub fn envelope_status(spent: Decimal, budget: Decimal) -> EnvelopeStatus {
    if spent > budget {
        EnvelopeStatus::Over
    } else if budget > Decimal::ZERO && spent == budget {
        EnvelopeStatus::AllUsed
    } else if budget > Decimal::ZERO && spent * Decimal::from(4) >= budget * Decimal::from(3) {
        EnvelopeStatus::RunningLow
    } else {
        EnvelopeStatus::Plenty
    }
}

/// Share (0–1, may exceed 1) of `budget` that `spent` has used.
pub fn used_fraction(spent: Decimal, budget: Decimal) -> f64 {
    if budget <= Decimal::ZERO {
        return if spent > Decimal::ZERO { 1.0 } else { 0.0 };
    }
    (spent / budget).to_f64().unwrap_or(0.0)
}

/// Days in `[start, end]`, and how many of them are still ahead including today.
pub fn period_days(start: NaiveDate, end: NaiveDate, today: NaiveDate) -> (i64, i64) {
    let total = (end - start).num_days() + 1;
    let left = ((end - today).num_days() + 1).clamp(0, total);
    (total, left)
}

/// The mascot's mood: worried when the budget is used up, careful when money
/// is going noticeably faster than the days, happy otherwise.
pub fn budget_mood(spent: Decimal, budget: Decimal, days_total: i64, days_left: i64) -> Mood {
    if budget <= Decimal::ZERO {
        return Mood::Sleepy;
    }
    if spent > budget {
        return Mood::Worried;
    }
    let elapsed = if days_total > 0 {
        (days_total - days_left + 1) as f64 / days_total as f64
    } else {
        1.0
    };
    if used_fraction(spent, budget) > elapsed + 0.1 {
        Mood::Careful
    } else {
        Mood::Happy
    }
}

/// Roughly how much can be spent per remaining day (whole kronor, never negative).
pub fn per_day(left: Decimal, days_left: i64) -> Decimal {
    if days_left <= 0 || left <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    (left / Decimal::from(days_left)).floor()
}

/// Whole kronor to put aside each month to save `remaining` by
/// `target_date`: `remaining` spread over the whole months left (at least
/// one, so a target that has passed asks for all of it now), rounded up.
/// `None` without a target date; zero once the goal is reached.
pub fn monthly_needed(
    remaining: Decimal,
    today: NaiveDate,
    target_date: Option<NaiveDate>,
) -> Option<Decimal> {
    let target = target_date?;
    if remaining <= Decimal::ZERO {
        return Some(Decimal::ZERO);
    }
    let mut months =
        (target.year() * 12 + target.month0() as i32) - (today.year() * 12 + today.month0() as i32);
    if target.day() < today.day() {
        months -= 1;
    }
    Some((remaining / Decimal::from(months.max(1))).ceil())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn envelope_statuses() {
        assert_eq!(envelope_status(d("100"), d("1000")), EnvelopeStatus::Plenty);
        assert_eq!(
            envelope_status(d("750"), d("1000")),
            EnvelopeStatus::RunningLow
        );
        assert_eq!(
            envelope_status(d("999"), d("1000")),
            EnvelopeStatus::RunningLow
        );
        assert_eq!(
            envelope_status(d("1000"), d("1000")),
            EnvelopeStatus::AllUsed
        );
        assert_eq!(envelope_status(d("1001"), d("1000")), EnvelopeStatus::Over);
    }

    #[test]
    fn moods_follow_pace() {
        // Day 1 of 30, nothing spent → happy.
        assert_eq!(budget_mood(d("0"), d("3000"), 30, 30), Mood::Happy);
        // Half the month gone, half the money gone → happy.
        assert_eq!(budget_mood(d("1500"), d("3000"), 30, 16), Mood::Happy);
        // A third of the month gone, 80 % spent → careful.
        assert_eq!(budget_mood(d("2400"), d("3000"), 30, 21), Mood::Careful);
        // Over budget → worried.
        assert_eq!(budget_mood(d("3100"), d("3000"), 30, 5), Mood::Worried);
        // No budget → sleepy.
        assert_eq!(budget_mood(d("100"), d("0"), 30, 5), Mood::Sleepy);
    }

    #[test]
    fn days_and_per_day() {
        let date = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        assert_eq!(
            period_days(date(12, 1), date(12, 31), date(12, 14)),
            (31, 18)
        );
        assert_eq!(
            period_days(date(12, 1), date(12, 31), date(12, 31)),
            (31, 1)
        );
        assert_eq!(per_day(d("1000"), 3), d("333"));
        assert_eq!(per_day(d("-5"), 3), d("0"));
    }

    #[test]
    fn monthly_needed_spreads_over_whole_months() {
        let date = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        let today = date(2026, 12, 15);
        // Three whole months to 15 March: 10 000 / 3, rounded up.
        assert_eq!(
            monthly_needed(d("10000"), today, Some(date(2027, 3, 15))),
            Some(d("3334"))
        );
        // 10 March is two whole months away.
        assert_eq!(
            monthly_needed(d("10000"), today, Some(date(2027, 3, 10))),
            Some(d("5000"))
        );
        // Less than a month left, or already passed: all of it now.
        assert_eq!(
            monthly_needed(d("900"), today, Some(date(2026, 12, 31))),
            Some(d("900"))
        );
        assert_eq!(
            monthly_needed(d("900"), today, Some(date(2026, 1, 1))),
            Some(d("900"))
        );
        // Reached, or no date.
        assert_eq!(
            monthly_needed(d("-5"), today, Some(date(2027, 3, 15))),
            Some(d("0"))
        );
        assert_eq!(monthly_needed(d("900"), today, None), None);
    }
}
