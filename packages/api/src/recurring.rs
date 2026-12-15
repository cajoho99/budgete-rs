//! Subscription / recurring-charge detection (pure; no DB).
//!
//! Charges are grouped by a normalised description (lowercase, without
//! numbers and reference codes). A group is recurring when the gaps between
//! charges settle on a known cadence and the amounts stay about the same,
//! which filters out shops you merely visit often (groceries vary in amount).

use std::collections::HashMap;

use chrono::{Duration, Months, NaiveDate};
use rust_decimal::Decimal;

use crate::models::{Cadence, Category, RecurringCharge};

/// One booked expense to look at.
#[derive(Debug, Clone, PartialEq)]
pub struct Charge {
    pub date: NaiveDate,
    pub description: String,
    /// Money out, as a positive value.
    pub amount: Decimal,
    pub category: Option<Category>,
}

/// Share of gaps (and of amounts) that must agree for a group to count.
const AGREEMENT: f64 = 0.7;
/// How far an amount may stray from the usual one: ±15 %.
const AMOUNT_TOLERANCE_PCT: i64 = 15;

impl Cadence {
    /// Gap range in days that counts as this cadence.
    fn gap_range(self) -> (i64, i64) {
        match self {
            Cadence::Weekly => (6, 8),
            Cadence::Monthly => (26, 35),
            Cadence::Quarterly => (85, 100),
            Cadence::Yearly => (350, 380),
        }
    }

    /// The nominal interval in days (used for "possibly stopped").
    fn days(self) -> i64 {
        match self {
            Cadence::Weekly => 7,
            Cadence::Monthly => 30,
            Cadence::Quarterly => 91,
            Cadence::Yearly => 365,
        }
    }

    fn from_gap(gap: i64) -> Option<Self> {
        [
            Cadence::Weekly,
            Cadence::Monthly,
            Cadence::Quarterly,
            Cadence::Yearly,
        ]
        .into_iter()
        .find(|c| {
            let (lo, hi) = c.gap_range();
            (lo..=hi).contains(&gap)
        })
    }

    fn min_occurrences(self) -> usize {
        if self == Cadence::Yearly {
            2
        } else {
            3
        }
    }

    /// The date one interval after `date`.
    pub fn next_after(self, date: NaiveDate) -> NaiveDate {
        let months = match self {
            Cadence::Weekly => return date + Duration::days(7),
            Cadence::Monthly => 1,
            Cadence::Quarterly => 3,
            Cadence::Yearly => 12,
        };
        date.checked_add_months(Months::new(months))
            .unwrap_or(date + Duration::days(self.days()))
    }

    /// Average cost per month of one charge of `amount` at this cadence.
    pub fn monthly_cost(self, amount: Decimal) -> Decimal {
        let per_month = match self {
            Cadence::Weekly => amount * Decimal::from(52) / Decimal::from(12),
            Cadence::Monthly => amount,
            Cadence::Quarterly => amount / Decimal::from(3),
            Cadence::Yearly => amount / Decimal::from(12),
        };
        per_month.round_dp(2)
    }
}

/// Grouping key for a description: lowercase, tokens with digits (dates,
/// phone numbers, reference codes) dropped, punctuation trimmed off token
/// edges, whitespace collapsed. Falls back to the plain lowercase text when
/// nothing is left.
pub fn normalize_description(description: &str) -> String {
    let lower = description.to_lowercase();
    let key = lower
        .split_whitespace()
        .filter(|t| !t.chars().any(|c| c.is_ascii_digit()))
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if key.is_empty() {
        lower.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        key
    }
}

fn median_i64(sorted: &[i64]) -> i64 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2
    }
}

fn median_decimal(sorted: &[Decimal]) -> Decimal {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / Decimal::TWO
    }
}

fn mostly(hits: usize, total: usize) -> bool {
    total > 0 && hits as f64 >= AGREEMENT * total as f64
}

/// Look at one group of charges (same normalised description).
fn detect_group(mut charges: Vec<Charge>, today: NaiveDate) -> Option<RecurringCharge> {
    if charges.len() < 2 {
        return None;
    }
    charges.sort_by_key(|c| c.date);

    let gaps: Vec<i64> = charges
        .windows(2)
        .map(|w| (w[1].date - w[0].date).num_days())
        .collect();
    let mut sorted_gaps = gaps.clone();
    sorted_gaps.sort_unstable();
    let cadence = Cadence::from_gap(median_i64(&sorted_gaps))?;
    if charges.len() < cadence.min_occurrences() {
        return None;
    }
    let (lo, hi) = cadence.gap_range();
    let steady = gaps.iter().filter(|g| (lo..=hi).contains(*g)).count();
    if !mostly(steady, gaps.len()) {
        return None;
    }

    let mut amounts: Vec<Decimal> = charges.iter().map(|c| c.amount).collect();
    amounts.sort();
    let typical = median_decimal(&amounts);
    if typical <= Decimal::ZERO {
        return None;
    }
    let tolerance = typical * Decimal::from(AMOUNT_TOLERANCE_PCT) / Decimal::ONE_HUNDRED;
    let stable = amounts
        .iter()
        .filter(|a| (**a - typical).abs() <= tolerance)
        .count();
    if !mostly(stable, amounts.len()) {
        return None;
    }

    let last = charges.last()?;
    let previous = &charges[charges.len() - 2];
    let price_change = (previous.amount > Decimal::ZERO
        && (last.amount - previous.amount).abs() * Decimal::ONE_HUNDRED > previous.amount)
        .then(|| last.amount - previous.amount);
    // Cost per month at the current price, unless the latest charge is an
    // outlier (e.g. a one-off prorated charge); then the usual amount.
    let current = if (last.amount - typical).abs() <= tolerance {
        last.amount
    } else {
        typical
    };
    let next_expected = cadence.next_after(last.date);
    let active = today <= next_expected + Duration::days(cadence.days() / 2);

    Some(RecurringCharge {
        name: last.description.clone(),
        category: last.category.clone(),
        cadence,
        typical_amount: typical,
        last_amount: last.amount,
        last_date: last.date,
        next_expected,
        monthly_cost: cadence.monthly_cost(current),
        occurrences: charges.len() as u32,
        price_change,
        active,
    })
}

/// Find recurring charges among `charges`, most expensive per month first.
pub fn detect_recurring(charges: Vec<Charge>, today: NaiveDate) -> Vec<RecurringCharge> {
    let mut groups: HashMap<String, Vec<Charge>> = HashMap::new();
    for c in charges {
        groups
            .entry(normalize_description(&c.description))
            .or_default()
            .push(c);
    }
    let mut found: Vec<RecurringCharge> = groups
        .into_values()
        .filter_map(|g| detect_group(g, today))
        .collect();
    found.sort_by(|a, b| {
        b.monthly_cost
            .cmp(&a.monthly_cost)
            .then_with(|| a.name.cmp(&b.name))
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }
    fn date(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn charge(on: NaiveDate, description: &str, amount: &str) -> Charge {
        Charge {
            date: on,
            description: description.to_string(),
            amount: d(amount),
            category: None,
        }
    }

    #[test]
    fn normalizes_away_numbers_and_references() {
        assert_eq!(
            normalize_description("NETFLIX.COM 866-579-7172"),
            "netflix.com"
        );
        assert_eq!(
            normalize_description("Kortköp 260312  PAYPAL *SPOTIFY"),
            "kortköp paypal spotify"
        );
        assert_eq!(normalize_description("12345"), "12345");
    }

    #[test]
    fn finds_monthly_netflix() {
        let charges: Vec<Charge> = (1..=6)
            .map(|m| charge(date(2026, m, 3), &format!("NETFLIX.COM REF{m}9X"), "129"))
            .collect();
        let found = detect_recurring(charges, date(2026, 6, 20));
        assert_eq!(found.len(), 1);
        let n = &found[0];
        assert_eq!(n.cadence, Cadence::Monthly);
        assert_eq!(n.typical_amount, d("129"));
        assert_eq!(n.monthly_cost, d("129"));
        assert_eq!(n.occurrences, 6);
        assert_eq!(n.last_date, date(2026, 6, 3));
        assert_eq!(n.next_expected, date(2026, 7, 3));
        assert_eq!(n.price_change, None);
        assert!(n.active);
    }

    #[test]
    fn finds_yearly_insurance_from_two_charges() {
        let charges = vec![
            charge(date(2025, 3, 1), "IF SKADEFÖRSÄKRING", "2400"),
            charge(date(2026, 3, 2), "IF SKADEFÖRSÄKRING", "2400"),
        ];
        let found = detect_recurring(charges, date(2026, 12, 15));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].cadence, Cadence::Yearly);
        assert_eq!(found[0].monthly_cost, d("200"));
        assert_eq!(found[0].next_expected, date(2027, 3, 2));
    }

    #[test]
    fn two_monthly_charges_are_not_enough() {
        let charges = vec![
            charge(date(2026, 1, 3), "SPOTIFY", "119"),
            charge(date(2026, 2, 3), "SPOTIFY", "119"),
        ];
        assert!(detect_recurring(charges, date(2026, 2, 10)).is_empty());
    }

    #[test]
    fn flags_a_price_increase() {
        let charges = vec![
            charge(date(2026, 1, 5), "SPOTIFY", "119"),
            charge(date(2026, 2, 5), "SPOTIFY", "119"),
            charge(date(2026, 3, 5), "SPOTIFY", "119"),
            charge(date(2026, 4, 5), "SPOTIFY", "129"),
        ];
        let found = detect_recurring(charges, date(2026, 4, 10));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].price_change, Some(d("10")));
        assert_eq!(found[0].last_amount, d("129"));
        assert_eq!(found[0].typical_amount, d("119"));
        // The monthly cost follows the new price.
        assert_eq!(found[0].monthly_cost, d("129"));
    }

    #[test]
    fn an_outlier_last_charge_does_not_set_the_monthly_cost() {
        let charges = vec![
            charge(date(2026, 1, 5), "GYM", "400"),
            charge(date(2026, 2, 5), "GYM", "400"),
            charge(date(2026, 3, 5), "GYM", "400"),
            charge(date(2026, 4, 5), "GYM", "400"),
            charge(date(2026, 5, 5), "GYM", "150"),
        ];
        let found = detect_recurring(charges, date(2026, 5, 10));
        assert_eq!(found[0].monthly_cost, d("400"));
    }

    #[test]
    fn rejects_groceries_with_varying_amounts() {
        let amounts = ["412", "1290", "87", "655", "230", "940"];
        let charges: Vec<Charge> = amounts
            .iter()
            .enumerate()
            .map(|(i, a)| charge(date(2026, i as u32 + 1, 10), "ICA MAXI", a))
            .collect();
        assert!(detect_recurring(charges, date(2026, 6, 20)).is_empty());
    }

    #[test]
    fn rejects_irregular_gaps() {
        let charges = vec![
            charge(date(2026, 1, 1), "PARKING", "50"),
            charge(date(2026, 1, 4), "PARKING", "50"),
            charge(date(2026, 2, 20), "PARKING", "50"),
            charge(date(2026, 2, 23), "PARKING", "50"),
        ];
        assert!(detect_recurring(charges, date(2026, 3, 1)).is_empty());
    }

    #[test]
    fn marks_a_stopped_subscription_inactive() {
        let charges: Vec<Charge> = (1..=4)
            .map(|m| charge(date(2026, m, 15), "HBO MAX", "99"))
            .collect();
        // Next was due 15 May; well past that plus half a month.
        let found = detect_recurring(charges, date(2026, 8, 1));
        assert_eq!(found.len(), 1);
        assert!(!found[0].active);
        // Still active within half an interval of the due date.
        let charges: Vec<Charge> = (1..=4)
            .map(|m| charge(date(2026, m, 15), "HBO MAX", "99"))
            .collect();
        assert!(detect_recurring(charges, date(2026, 5, 25))[0].active);
    }

    #[test]
    fn weekly_and_sorting_by_monthly_cost() {
        let mut charges: Vec<Charge> = (0..5)
            .map(|w| charge(date(2026, 3, 2) + Duration::weeks(w), "GYM CLASS", "60"))
            .collect();
        charges.extend((1..=3).map(|m| charge(date(2026, m, 1), "ICLOUD", "29")));
        let found = detect_recurring(charges, date(2026, 3, 31));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].cadence, Cadence::Weekly);
        assert_eq!(found[0].monthly_cost, d("260"));
        assert_eq!(found[1].cadence, Cadence::Monthly);
    }
}
