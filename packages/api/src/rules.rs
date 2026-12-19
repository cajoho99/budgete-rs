//! Auto-categorization rules: pure matching (no DB, compiles for client and server).
//!
//! A rule says "a purchase whose description contains `pattern` belongs in
//! `category`". Matching ignores case. When several rules match, the longest
//! pattern wins because it is the most specific ("ica maxi" beats "ica").
//! Ties are broken by the alphabetically first pattern so the result never
//! depends on the order rules were loaded in.

use uuid::Uuid;

/// Backfill: sort every booked, unsorted transaction of household `$1` that a
/// rule matches. Uses the same "longest pattern wins" order as [`match_rule`].
/// Shared by the server function and the DB integration tests.
pub const APPLY_RULES_SQL: &str = r#"
UPDATE transactions t
SET category_id = m.category_id
FROM (
    SELECT DISTINCT ON (tx.id) tx.id AS tx_id, r.category_id
    FROM transactions tx
    JOIN category_rules r
      ON r.household_id = tx.household_id
     AND strpos(lower(tx.description), lower(r.pattern)) > 0
    WHERE tx.household_id = $1
      AND tx.category_id IS NULL
      AND EXISTS (SELECT 1 FROM report_transactions r WHERE r.id = tx.id)
      AND (tx.split_total IS NULL OR tx.amount <> 0)
      AND tx.is_pending = false
    ORDER BY tx.id, length(r.pattern) DESC, lower(r.pattern) COLLATE "C"
) m
WHERE t.id = m.tx_id
"#;

/// Create the rule `($2 pattern, $3 category)` for household `$1`, or point
/// an existing rule with the same text (any case) at the new category.
/// Returns the rule joined with its category. Shared with the DB tests.
pub const UPSERT_RULE_SQL: &str = r#"
WITH upserted AS (
    INSERT INTO category_rules (household_id, pattern, category_id)
    VALUES ($1, $2, $3)
    ON CONFLICT (household_id, (lower(pattern)))
    DO UPDATE SET pattern = EXCLUDED.pattern, category_id = EXCLUDED.category_id
    RETURNING id, pattern, category_id
)
SELECT u.id, u.pattern, c.id AS cat_id, c.name AS cat_name, c.color AS cat_color,
       c.parent_id AS cat_parent_id, c.ignored AS cat_ignored
FROM upserted u
JOIN categories c ON c.id = u.category_id
"#;

/// The category of the most specific rule whose pattern occurs in
/// `description` (case-insensitive), or `None` when no rule matches.
pub fn match_rule(rules: &[(String, Uuid)], description: &str) -> Option<Uuid> {
    let haystack = description.to_lowercase();
    rules
        .iter()
        .filter_map(|(pattern, category)| {
            let needle = pattern.trim().to_lowercase();
            (!needle.is_empty() && haystack.contains(&needle)).then_some((needle, *category))
        })
        .min_by(|(a, _), (b, _)| {
            b.chars()
                .count()
                .cmp(&a.chars().count())
                .then_with(|| a.cmp(b))
        })
        .map(|(_, category)| category)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(pattern: &str) -> (String, Uuid) {
        (pattern.to_string(), Uuid::new_v4())
    }

    #[test]
    fn matches_substring_ignoring_case() {
        let rules = vec![rule("netflix")];
        assert_eq!(
            match_rule(&rules, "NETFLIX.COM 866-579-7172"),
            Some(rules[0].1)
        );
        assert_eq!(match_rule(&rules, "Spotify"), None);
    }

    #[test]
    fn matches_swedish_letters_ignoring_case() {
        let rules = vec![rule("Hemköp")];
        assert_eq!(match_rule(&rules, "HEMKÖP STOCKHOLM"), Some(rules[0].1));
    }

    #[test]
    fn longest_pattern_wins() {
        let ica = rule("ica");
        let maxi = rule("ICA Maxi");
        let rules = vec![ica.clone(), maxi.clone()];
        assert_eq!(match_rule(&rules, "ICA MAXI LINDHAGEN"), Some(maxi.1));
        assert_eq!(match_rule(&rules, "ICA NARA"), Some(ica.1));
        // Order of the rules doesn't matter.
        let reversed = vec![maxi.clone(), ica];
        assert_eq!(match_rule(&reversed, "ICA MAXI LINDHAGEN"), Some(maxi.1));
    }

    #[test]
    fn equal_length_ties_are_stable() {
        let a = rule("abc");
        let b = rule("bcd");
        let one = vec![a.clone(), b.clone()];
        let two = vec![b, a.clone()];
        assert_eq!(match_rule(&one, "xabcdx"), Some(a.1));
        assert_eq!(match_rule(&two, "xabcdx"), Some(a.1));
    }

    #[test]
    fn blank_patterns_never_match() {
        let rules = vec![rule("  ")];
        assert_eq!(match_rule(&rules, "anything"), None);
        assert_eq!(match_rule(&[], "anything"), None);
    }
}
