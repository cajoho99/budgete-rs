//! Pure math for "days without spending on X" goals (no DB).

use chrono::NaiveDate;

/// Current and best no-spend runs for a goal that starts on `start_date` and
/// is evaluated through `today`. `spend_dates` may contain duplicates or dates
/// outside the range; they are ignored.
///
/// A no-spend day is a calendar day with *no* expense in the chosen category.
/// Today counts as a no-spend day until a purchase is booked on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreakStats {
    pub current_days: i32,
    pub best_days: i32,
    pub last_spend_date: Option<NaiveDate>,
}

pub fn streak_stats(
    spend_dates: &[NaiveDate],
    start_date: NaiveDate,
    today: NaiveDate,
) -> StreakStats {
    if start_date > today {
        return StreakStats {
            current_days: 0,
            best_days: 0,
            last_spend_date: None,
        };
    }

    let mut dates: Vec<NaiveDate> = spend_dates
        .iter()
        .copied()
        .filter(|d| *d >= start_date && *d <= today)
        .collect();
    dates.sort_unstable();
    dates.dedup();
    let last_spend_date = dates.last().copied();

    if dates.is_empty() {
        let days = (today - start_date).num_days() as i32 + 1;
        return StreakStats {
            current_days: days,
            best_days: days,
            last_spend_date: None,
        };
    }

    // Current run: days after the most recent purchase through today. A
    // purchase today resets it to zero.
    let current_days = match last_spend_date {
        Some(last) if last == today => 0,
        Some(last) => (today - last).num_days() as i32,
        None => (today - start_date).num_days() as i32 + 1,
    };

    // Best run: the longest gap between purchases, also considering the run
    // before the first purchase and the current run after the last one.
    let first = dates[0];
    let mut best_days = (first - start_date).num_days() as i32;
    for pair in dates.windows(2) {
        let gap = (pair[1] - pair[0]).num_days() as i32 - 1;
        if gap > best_days {
            best_days = gap;
        }
    }
    best_days = best_days.max(current_days);

    StreakStats {
        current_days,
        best_days,
        last_spend_date,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn counts_inclusive_days_when_nothing_spent() {
        let stats = streak_stats(&[], date(2026, 6, 1), date(2026, 6, 7));
        assert_eq!(stats.current_days, 7);
        assert_eq!(stats.best_days, 7);
        assert_eq!(stats.last_spend_date, None);
    }

    #[test]
    fn spending_today_resets_current_streak() {
        let stats = streak_stats(
            &[date(2026, 6, 1), date(2026, 6, 7)],
            date(2026, 6, 1),
            date(2026, 6, 7),
        );
        assert_eq!(stats.current_days, 0);
        assert_eq!(stats.best_days, 5); // 2..=6
        assert_eq!(stats.last_spend_date, Some(date(2026, 6, 7)));
    }

    #[test]
    fn spending_yesterday_leaves_one_clean_day() {
        let stats = streak_stats(&[date(2026, 6, 6)], date(2026, 6, 1), date(2026, 6, 7));
        assert_eq!(stats.current_days, 1);
        assert_eq!(stats.best_days, 5); // 1..=5
    }

    #[test]
    fn finds_best_run_before_start_or_between_spends() {
        let stats = streak_stats(
            &[date(2026, 6, 3), date(2026, 6, 4), date(2026, 6, 8)],
            date(2026, 6, 1),
            date(2026, 6, 12),
        );
        assert_eq!(stats.current_days, 4); // 9..=12
        assert_eq!(stats.best_days, 4);
        assert_eq!(stats.last_spend_date, Some(date(2026, 6, 8)));
    }

    #[test]
    fn ignores_dates_before_start_and_duplicates() {
        let stats = streak_stats(
            &[date(2026, 5, 20), date(2026, 6, 2), date(2026, 6, 2)],
            date(2026, 6, 1),
            date(2026, 6, 3),
        );
        assert_eq!(stats.current_days, 1); // after 2 June
        assert_eq!(stats.best_days, 1); // 1 June and 3 June
        assert_eq!(stats.last_spend_date, Some(date(2026, 6, 2)));
    }

    #[test]
    fn future_start_has_no_streak_yet() {
        let stats = streak_stats(&[], date(2026, 6, 10), date(2026, 6, 7));
        assert_eq!(stats.current_days, 0);
        assert_eq!(stats.best_days, 0);
    }
}
