//! Spending-pattern aggregation for the home page (pure; no DB).
//!
//! Turns booked expense transactions into a category breakdown, common places,
//! repeated spending over recent budget periods, and a per-day calendar.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::models::{
    CategoryInsight, CategoryPurchaseGroup, CategoryPurchaseItem, DayPurchase, DaySpending,
    MerchantSpend, RepeatedSpend, SpendingInsights, SubcategoryInsight,
};
use crate::recurring::normalize_description;

/// Fallback colour for purchases that do not have a category yet.
pub const UNSORTED_COLOR: &str = "#9b9486";
/// How many common places to return for the current period.
pub const COMMON_SPENDS_LIMIT: usize = 8;
/// How many repeated places to return.
pub const REPEATED_SPENDS_LIMIT: usize = 8;

/// One booked expense transaction, ready for aggregation.
#[derive(Debug, Clone, PartialEq)]
pub struct SpendItem {
    pub date: NaiveDate,
    pub description: String,
    /// Money out, as a positive value.
    pub amount: Decimal,
    /// Leaf category (subcategory when `parent_id` is set), or `None` if unsorted.
    pub category_id: Option<Uuid>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub parent_id: Option<Uuid>,
    pub parent_name: Option<String>,
    pub parent_color: Option<String>,
    /// `budget_kind` stored on the category (fixed/variable/savings/income).
    pub category_budget_kind: Option<String>,
    /// `budget_kind` stored on the parent category, when this is a subcategory.
    pub parent_budget_kind: Option<String>,
}

/// The budget section an item belongs to, preferring the parent when it is a
/// subcategory.
fn budget_kind(item: &SpendItem) -> Option<&str> {
    if item.parent_id.is_some() {
        item.parent_budget_kind
            .as_deref()
            .or(item.category_budget_kind.as_deref())
    } else {
        item.category_budget_kind.as_deref()
    }
}

/// One simple purchase input for the category drill-down.
#[derive(Debug, Clone, PartialEq)]
pub struct PurchaseItem {
    pub date: NaiveDate,
    pub description: String,
    /// Positive expense amount.
    pub amount: Decimal,
    pub paid_by_name: Option<String>,
    /// `None` means shared by the household.
    pub for_user_name: Option<String>,
}

/// A place/description we are aggregating together.
#[derive(Debug)]
struct MerchantAcc {
    name: String,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    category_color: Option<String>,
    total: Decimal,
    purchases: i64,
    first_date: NaiveDate,
    last_date: NaiveDate,
}

impl MerchantAcc {
    fn average(&self) -> Decimal {
        if self.purchases <= 0 {
            return Decimal::ZERO;
        }
        (self.total / Decimal::from(self.purchases)).round_dp(2)
    }
}

/// Top-level key and display details for one item's category.
fn top_category(item: &SpendItem) -> (Option<Uuid>, String, String) {
    match item.category_id {
        Some(leaf_id) => {
            if let Some(parent_id) = item.parent_id {
                (
                    Some(parent_id),
                    item.parent_name.clone().unwrap_or_default(),
                    item.parent_color
                        .clone()
                        .or_else(|| item.category_color.clone())
                        .unwrap_or_else(|| UNSORTED_COLOR.to_string()),
                )
            } else {
                (
                    Some(leaf_id),
                    item.category_name.clone().unwrap_or_default(),
                    item.category_color
                        .clone()
                        .unwrap_or_else(|| UNSORTED_COLOR.to_string()),
                )
            }
        }
        None => (None, String::new(), UNSORTED_COLOR.to_string()),
    }
}

/// Sum spending by top-level category, including a synthetic unsorted row when
/// there are uncategorised purchases. Sorted by spend, largest first.
fn build_categories(
    period_items: &[SpendItem],
    previous_items: &[SpendItem],
) -> Vec<CategoryInsight> {
    struct Acc {
        name: String,
        color: String,
        spent: Decimal,
        purchases: i64,
        subcategories: HashMap<Uuid, SubcategoryInsight>,
    }

    let mut map: HashMap<Option<Uuid>, Acc> = HashMap::new();
    for item in period_items {
        let (top_id, name, color) = top_category(item);
        let acc = map.entry(top_id).or_insert_with(|| Acc {
            name,
            color,
            spent: Decimal::ZERO,
            purchases: 0,
            subcategories: HashMap::new(),
        });
        acc.spent += item.amount;
        acc.purchases += 1;

        if let (Some(leaf_id), Some(_)) = (item.category_id, item.parent_id) {
            let sub = acc
                .subcategories
                .entry(leaf_id)
                .or_insert_with(|| SubcategoryInsight {
                    category_id: leaf_id,
                    name: item.category_name.clone().unwrap_or_default(),
                    color: item
                        .category_color
                        .clone()
                        .unwrap_or_else(|| UNSORTED_COLOR.to_string()),
                    spent: Decimal::ZERO,
                    purchases: 0,
                });
            sub.spent += item.amount;
            sub.purchases += 1;
        }
    }

    let mut previous: HashMap<Option<Uuid>, Decimal> = HashMap::new();
    for item in previous_items {
        let (top_id, _, _) = top_category(item);
        *previous.entry(top_id).or_default() += item.amount;
    }

    let mut categories: Vec<CategoryInsight> = map
        .into_iter()
        .map(|(id, acc)| {
            let mut subs: Vec<SubcategoryInsight> = acc.subcategories.into_values().collect();
            subs.sort_by(|a, b| b.spent.cmp(&a.spent).then_with(|| a.name.cmp(&b.name)));
            CategoryInsight {
                category_id: id,
                name: acc.name,
                color: acc.color,
                spent: acc.spent,
                purchases: acc.purchases,
                previous_spent: previous.get(&id).copied().unwrap_or_default(),
                subcategories: subs,
            }
        })
        .collect();
    categories.sort_by(|a, b| b.spent.cmp(&a.spent).then_with(|| a.name.cmp(&b.name)));
    categories
}

/// Group items by normalised description. The latest description is kept as
/// the display name, and the latest category attached to it is used.
fn group_merchants(items: &[SpendItem]) -> HashMap<String, MerchantAcc> {
    let mut map: HashMap<String, MerchantAcc> = HashMap::new();
    for item in items {
        let key = normalize_description(&item.description);
        let (top_id, top_name, top_color) = top_category(item);
        let category_id = item.category_id.and(top_id);
        let category_name = category_id.and_then(|_| {
            let name = top_name;
            (!name.is_empty()).then_some(name)
        });
        let category_color = category_id.map(|_| top_color.clone());

        let entry = map.entry(key).or_insert_with(|| MerchantAcc {
            name: item.description.trim().to_string(),
            category_id,
            category_name: category_name.clone(),
            category_color: category_color.clone(),
            total: Decimal::ZERO,
            purchases: 0,
            first_date: item.date,
            last_date: item.date,
        });
        entry.total += item.amount;
        entry.purchases += 1;
        if item.date < entry.first_date {
            entry.first_date = item.date;
        }
        if item.date >= entry.last_date {
            entry.last_date = item.date;
            if !item.description.trim().is_empty() {
                entry.name = item.description.trim().to_string();
            }
            if item.category_id.is_some() {
                entry.category_id = category_id;
                entry.category_name = category_name;
                entry.category_color = category_color;
            }
        }
    }
    map
}

fn build_common_spends(period_items: &[SpendItem]) -> Vec<MerchantSpend> {
    // Fixed costs (rent, insurance, …) are not "places" we choose to visit.
    let variable_items: Vec<SpendItem> = period_items
        .iter()
        .filter(|item| budget_kind(item) != Some("fixed"))
        .cloned()
        .collect();
    let mut spends: Vec<MerchantSpend> = group_merchants(&variable_items)
        .into_values()
        .map(|m| {
            let average = m.average();
            MerchantSpend {
                name: m.name,
                category_id: m.category_id,
                category_name: m.category_name,
                category_color: m.category_color,
                total: m.total,
                purchases: m.purchases,
                average,
                last_date: m.last_date,
            }
        })
        .collect();
    spends.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| b.purchases.cmp(&a.purchases))
            .then_with(|| a.name.cmp(&b.name))
    });
    spends.truncate(COMMON_SPENDS_LIMIT);
    spends
}

fn build_repeated_spends(
    lookback_items: &[SpendItem],
    lookback_periods: i32,
) -> Vec<RepeatedSpend> {
    let periods = Decimal::from(lookback_periods.max(1));
    // Savings transfers are not purchases we keep repeating.
    let purchase_items: Vec<SpendItem> = lookback_items
        .iter()
        .filter(|item| budget_kind(item) != Some("savings"))
        .cloned()
        .collect();
    let mut repeated: Vec<RepeatedSpend> = group_merchants(&purchase_items)
        .into_values()
        .filter(|m| m.purchases >= 2)
        .map(|m| {
            let average = m.average();
            let per_period = (m.total / periods).round_dp(2);
            RepeatedSpend {
                name: m.name,
                category_id: m.category_id,
                category_name: m.category_name,
                category_color: m.category_color,
                total: m.total,
                purchases: m.purchases,
                average,
                per_period,
                first_date: m.first_date,
                last_date: m.last_date,
            }
        })
        .collect();
    repeated.sort_by(|a, b| {
        b.purchases
            .cmp(&a.purchases)
            .then_with(|| b.total.cmp(&a.total))
            .then_with(|| a.name.cmp(&b.name))
    });
    repeated.truncate(REPEATED_SPENDS_LIMIT);
    repeated
}

fn build_calendar(period_items: &[SpendItem]) -> Vec<DaySpending> {
    let mut days: BTreeMap<NaiveDate, DaySpending> = BTreeMap::new();
    for item in period_items {
        let (_, category_name, category_color) = top_category(item);
        let day = days.entry(item.date).or_insert_with(|| DaySpending {
            date: item.date,
            total: Decimal::ZERO,
            purchases: Vec::new(),
        });
        day.total += item.amount;
        day.purchases.push(DayPurchase {
            description: item.description.trim().to_string(),
            amount: item.amount,
            category_id: item.category_id,
            category_name: item.category_name.clone().or_else(|| {
                if item.category_id.is_some() {
                    Some(category_name.clone())
                } else {
                    None
                }
            }),
            category_color: if item.category_id.is_some() {
                Some(category_color)
            } else {
                None
            },
        });
    }
    let mut calendar: Vec<DaySpending> = days.into_values().collect();
    for day in &mut calendar {
        day.purchases.sort_by(|a, b| {
            b.amount
                .cmp(&a.amount)
                .then_with(|| a.description.cmp(&b.description))
        });
    }
    calendar
}

/// Group a category's purchases by repeated description, sorted largest total
/// first; purchases inside each group are sorted by size (largest amount first).
pub fn group_purchases(items: &[PurchaseItem]) -> Vec<CategoryPurchaseGroup> {
    struct Acc {
        name: String,
        total: Decimal,
        purchases: i64,
        items: Vec<CategoryPurchaseItem>,
    }

    let mut map: HashMap<String, Acc> = HashMap::new();
    for item in items {
        let key = normalize_description(&item.description);
        let entry = map.entry(key).or_insert_with(|| Acc {
            name: item.description.trim().to_string(),
            total: Decimal::ZERO,
            purchases: 0,
            items: Vec::new(),
        });
        entry.total += item.amount;
        entry.purchases += 1;
        entry.items.push(CategoryPurchaseItem {
            date: item.date,
            description: item.description.trim().to_string(),
            amount: item.amount,
            paid_by_name: item.paid_by_name.clone(),
            for_user_name: item.for_user_name.clone(),
        });
    }

    let mut groups: Vec<CategoryPurchaseGroup> = map
        .into_values()
        .map(|mut acc| {
            acc.items.sort_by(|a, b| {
                b.amount
                    .cmp(&a.amount)
                    .then_with(|| b.date.cmp(&a.date))
                    .then_with(|| a.description.cmp(&b.description))
            });
            let average = if acc.purchases > 0 {
                (acc.total / Decimal::from(acc.purchases)).round_dp(2)
            } else {
                Decimal::ZERO
            };
            CategoryPurchaseGroup {
                name: acc.name,
                total: acc.total,
                purchases: acc.purchases,
                average,
                items: acc.items,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| b.purchases.cmp(&a.purchases))
            .then_with(|| a.name.cmp(&b.name))
    });
    groups
}

/// Build the home-page patterns from all expenses in the lookback window.
/// `items` should cover `lookback_start..=period_end`; the current period and
/// the previous period are filtered out of it here.
pub fn build_insights(
    items: &[SpendItem],
    period_start: NaiveDate,
    period_end: NaiveDate,
    previous_start: NaiveDate,
    previous_end: NaiveDate,
    lookback_start: NaiveDate,
    lookback_periods: i32,
) -> SpendingInsights {
    let period_items: Vec<SpendItem> = items
        .iter()
        .filter(|i| i.date >= period_start && i.date <= period_end)
        .cloned()
        .collect();
    let previous_items: Vec<SpendItem> = items
        .iter()
        .filter(|i| i.date >= previous_start && i.date <= previous_end)
        .cloned()
        .collect();
    let lookback_items: Vec<SpendItem> = items
        .iter()
        .filter(|i| i.date >= lookback_start && i.date <= period_end)
        .cloned()
        .collect();

    let total_spent: Decimal = period_items.iter().map(|i| i.amount).sum();
    let purchase_count = period_items.len() as i64;

    SpendingInsights {
        period_start,
        period_end,
        total_spent,
        purchase_count,
        categories: build_categories(&period_items, &previous_items),
        common_spends: build_common_spends(&period_items),
        repeated_spends: build_repeated_spends(&lookback_items, lookback_periods),
        calendar: build_calendar(&period_items),
        lookback_start,
        lookback_periods,
    }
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

    fn item(
        on: NaiveDate,
        description: &str,
        amount: &str,
        cat: Option<(u128, &str, &str)>,
        parent: Option<(u128, &str, &str)>,
    ) -> SpendItem {
        SpendItem {
            date: on,
            description: description.to_string(),
            amount: d(amount),
            category_id: cat.map(|(id, _, _)| Uuid::from_u128(id)),
            category_name: cat.map(|(_, name, _)| name.to_string()),
            category_color: cat.map(|(_, _, color)| color.to_string()),
            parent_id: parent.map(|(id, _, _)| Uuid::from_u128(id)),
            parent_name: parent.map(|(_, name, _)| name.to_string()),
            parent_color: parent.map(|(_, _, color)| color.to_string()),
            category_budget_kind: None,
            parent_budget_kind: None,
        }
    }

    #[test]
    fn groups_subcategories_into_parent_and_keeps_unsorted() {
        let period = date(2026, 6, 1);
        let end = date(2026, 6, 30);
        let items = vec![
            item(
                date(2026, 6, 2),
                "ICA",
                "200",
                Some((11, "Groceries", "#111111")),
                Some((1, "Food", "#aa0000")),
            ),
            item(
                date(2026, 6, 3),
                "Pizza",
                "300",
                Some((12, "Eating out", "#222222")),
                Some((1, "Food", "#aa0000")),
            ),
            item(date(2026, 6, 4), "Rent", "900", None, None),
        ];
        let out = build_insights(
            &items,
            period,
            end,
            date(2026, 5, 1),
            date(2026, 5, 31),
            date(2026, 5, 1),
            2,
        );
        assert_eq!(out.total_spent, d("1400"));
        assert_eq!(out.purchase_count, 3);
        assert_eq!(out.categories.len(), 2);
        // Rent (unsorted) is the largest; Food has two subcategories.
        let food = out
            .categories
            .iter()
            .find(|c| c.category_id == Some(Uuid::from_u128(1)))
            .unwrap();
        assert_eq!(food.spent, d("500"));
        assert_eq!(food.purchases, 2);
        assert_eq!(food.subcategories.len(), 2);
        assert_eq!(food.subcategories[0].name, "Eating out");
        assert_eq!(food.subcategories[0].spent, d("300"));
        let unsorted = out
            .categories
            .iter()
            .find(|c| c.category_id.is_none())
            .unwrap();
        assert_eq!(unsorted.spent, d("900"));
    }

    #[test]
    fn compares_with_previous_period() {
        let items = vec![
            item(date(2026, 5, 10), "ICA", "100", None, None),
            item(date(2026, 6, 10), "ICA", "150", None, None),
        ];
        let out = build_insights(
            &items,
            date(2026, 6, 1),
            date(2026, 6, 30),
            date(2026, 5, 1),
            date(2026, 5, 31),
            date(2026, 5, 1),
            2,
        );
        assert_eq!(out.categories[0].spent, d("150"));
        assert_eq!(out.categories[0].previous_spent, d("100"));
    }

    #[test]
    fn normalises_descriptions_for_common_and_repeated_spends() {
        let items = vec![
            item(date(2026, 5, 1), "MAXI ICA STORMARKNAD", "100", None, None),
            item(
                date(2026, 6, 1),
                "Maxi ICA Stormarknad 1234",
                "200",
                None,
                None,
            ),
            item(date(2026, 6, 2), "Only once", "50", None, None),
        ];
        let out = build_insights(
            &items,
            date(2026, 6, 1),
            date(2026, 6, 30),
            date(2026, 5, 1),
            date(2026, 5, 31),
            date(2026, 5, 1),
            2,
        );
        // Common spends only use the current period, so the May purchase is
        // excluded and the latest description is used as the display name.
        assert_eq!(out.common_spends.len(), 2);
        let maxi_common = out
            .common_spends
            .iter()
            .find(|m| m.name.contains("Maxi"))
            .unwrap();
        assert_eq!(maxi_common.total, d("200"));
        // Repeated spends span both periods and combine both descriptions.
        let maxi = out
            .repeated_spends
            .iter()
            .find(|r| r.name.contains("Maxi"))
            .unwrap();
        assert_eq!(maxi.purchases, 2);
        assert_eq!(maxi.total, d("300"));
        assert_eq!(maxi.per_period, d("150"));
        let once = out.repeated_spends.iter().find(|r| r.name == "Only once");
        assert!(once.is_none());
    }

    #[test]
    fn common_spends_exclude_fixed_and_repeated_exclude_savings() {
        let mut rent = item(
            date(2026, 6, 1),
            "Rent",
            "9000",
            Some((20, "Home", "#111111")),
            None,
        );
        rent.category_budget_kind = Some("fixed".to_string());
        let mut savings = item(
            date(2026, 5, 10),
            "Savings transfer",
            "2000",
            Some((21, "Savings", "#222222")),
            None,
        );
        savings.category_budget_kind = Some("savings".to_string());
        let mut savings_june = savings.clone();
        savings_june.date = date(2026, 6, 10);
        let coffee = item(date(2026, 6, 2), "Cafe", "50", None, None);
        let items = vec![rent, savings, savings_june, coffee.clone(), coffee];
        let out = build_insights(
            &items,
            date(2026, 6, 1),
            date(2026, 6, 30),
            date(2026, 5, 1),
            date(2026, 5, 31),
            date(2026, 5, 1),
            2,
        );
        assert!(out.common_spends.iter().all(|m| m.name != "Rent"));
        assert!(out.common_spends.iter().any(|m| m.name == "Cafe"));
        assert!(out
            .repeated_spends
            .iter()
            .all(|r| r.name != "Savings transfer"));
        assert!(out.repeated_spends.iter().any(|r| r.name == "Cafe"));
    }

    #[test]
    fn groups_purchases_by_description_sorted_by_size() {
        let items = vec![
            PurchaseItem {
                date: date(2026, 6, 1),
                description: "ICA 123".to_string(),
                amount: d("200"),
                paid_by_name: None,
                for_user_name: None,
            },
            PurchaseItem {
                date: date(2026, 6, 2),
                description: "ICA 456".to_string(),
                amount: d("400"),
                paid_by_name: None,
                for_user_name: None,
            },
            PurchaseItem {
                date: date(2026, 6, 3),
                description: "Coffee".to_string(),
                amount: d("100"),
                paid_by_name: None,
                for_user_name: None,
            },
        ];
        let groups = group_purchases(&items);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].purchases, 2);
        assert_eq!(groups[0].total, d("600"));
        // Within the repeated group, the largest purchase comes first.
        assert_eq!(groups[0].items[0].amount, d("400"));
        assert_eq!(groups[1].name, "Coffee");
    }

    #[test]
    fn calendar_lists_purchases_by_day() {
        let items = vec![
            item(date(2026, 6, 2), "B", "50", None, None),
            item(date(2026, 6, 1), "A", "100", None, None),
            item(date(2026, 6, 2), "C", "200", None, None),
        ];
        let out = build_insights(
            &items,
            date(2026, 6, 1),
            date(2026, 6, 30),
            date(2026, 5, 1),
            date(2026, 5, 31),
            date(2026, 5, 1),
            2,
        );
        assert_eq!(out.calendar.len(), 2);
        assert_eq!(out.calendar[0].date, date(2026, 6, 1));
        assert_eq!(out.calendar[1].total, d("250"));
        assert_eq!(out.calendar[1].purchases[0].description, "C");
    }
}
