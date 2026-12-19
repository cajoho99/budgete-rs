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
SET category_id = m.category_id, for_user = m.for_user
FROM (
    SELECT DISTINCT ON (tx.id) tx.id AS tx_id, r.category_id, member.id AS for_user
    FROM transactions tx
    JOIN category_rules r
      ON r.household_id = tx.household_id
     AND strpos(lower(tx.description), lower(r.pattern)) > 0
    LEFT JOIN users member ON member.id = r.for_user AND member.household_id = r.household_id
    WHERE tx.household_id = $1
      AND tx.category_id IS NULL
      AND EXISTS (SELECT 1 FROM report_transactions r WHERE r.id = tx.id)
      AND (tx.split_total IS NULL OR tx.amount <> 0)
      AND tx.is_pending = false
    ORDER BY tx.id, length(r.pattern) DESC, lower(r.pattern) COLLATE "C"
) m
WHERE t.id = m.tx_id AND t.category_id IS NULL
"#;

/// Create the rule `($2 pattern, $3 category, $4 recipient)` for household `$1`, or point
/// an existing rule with the same text (any case) at the new category and recipient.
/// Returns the rule joined with its category. Shared with the DB tests.
pub const UPSERT_RULE_SQL: &str = r#"
WITH upserted AS (
    INSERT INTO category_rules (household_id, pattern, category_id, for_user)
    VALUES ($1, $2, $3, $4)
    ON CONFLICT (household_id, (lower(pattern)))
    DO UPDATE SET pattern = EXCLUDED.pattern, category_id = EXCLUDED.category_id,
                  for_user = EXCLUDED.for_user
    RETURNING id, pattern, category_id, for_user
)
SELECT u.id, u.pattern, u.for_user, c.id AS cat_id, c.name AS cat_name, c.color AS cat_color,
       c.parent_id AS cat_parent_id, c.ignored AS cat_ignored
FROM upserted u
JOIN categories c ON c.id = u.category_id
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleAssignment {
    pub category_id: Uuid,
    pub for_user: Option<Uuid>,
}

/// The assignment of the most specific rule whose pattern occurs in
/// `description` (case-insensitive), or `None` when no rule matches.
pub fn match_rule(
    rules: &[(String, Uuid, Option<Uuid>)],
    description: &str,
) -> Option<RuleAssignment> {
    let haystack = description.to_lowercase();
    rules
        .iter()
        .filter_map(|(pattern, category, for_user)| {
            let needle = pattern.trim().to_lowercase();
            (!needle.is_empty() && haystack.contains(&needle)).then_some((
                needle,
                RuleAssignment {
                    category_id: *category,
                    for_user: *for_user,
                },
            ))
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

    fn rule(pattern: &str) -> (String, Uuid, Option<Uuid>) {
        (pattern.to_string(), Uuid::new_v4(), None)
    }

    #[test]
    fn matches_substring_ignoring_case() {
        let rules = vec![rule("netflix")];
        assert_eq!(
            match_rule(&rules, "NETFLIX.COM 866-579-7172"),
            Some(RuleAssignment {
                category_id: rules[0].1,
                for_user: None
            })
        );
        assert_eq!(match_rule(&rules, "Spotify"), None);
    }

    #[test]
    fn matches_swedish_letters_ignoring_case() {
        let rules = vec![rule("Hemköp")];
        assert_eq!(
            match_rule(&rules, "HEMKÖP STOCKHOLM"),
            Some(RuleAssignment {
                category_id: rules[0].1,
                for_user: None
            })
        );
    }

    #[test]
    fn longest_pattern_wins() {
        let ica = rule("ica");
        let mut maxi = rule("ICA Maxi");
        maxi.2 = Some(Uuid::new_v4());
        let rules = vec![ica.clone(), maxi.clone()];
        assert_eq!(
            match_rule(&rules, "ICA MAXI LINDHAGEN"),
            Some(RuleAssignment {
                category_id: maxi.1,
                for_user: maxi.2
            })
        );
        assert_eq!(
            match_rule(&rules, "ICA NARA"),
            Some(RuleAssignment {
                category_id: ica.1,
                for_user: None
            })
        );
        // Order of the rules doesn't matter.
        let reversed = vec![maxi.clone(), ica];
        assert_eq!(
            match_rule(&reversed, "ICA MAXI LINDHAGEN"),
            Some(RuleAssignment {
                category_id: maxi.1,
                for_user: maxi.2
            })
        );
    }

    #[test]
    fn equal_length_ties_are_stable() {
        let a = rule("abc");
        let b = rule("bcd");
        let one = vec![a.clone(), b.clone()];
        let two = vec![b, a.clone()];
        assert_eq!(
            match_rule(&one, "xabcdx"),
            Some(RuleAssignment {
                category_id: a.1,
                for_user: None
            })
        );
        assert_eq!(
            match_rule(&two, "xabcdx"),
            Some(RuleAssignment {
                category_id: a.1,
                for_user: None
            })
        );
    }

    #[test]
    fn blank_patterns_never_match() {
        let rules = vec![rule("  ")];
        assert_eq!(match_rule(&rules, "anything"), None);
        assert_eq!(match_rule(&[], "anything"), None);
    }
}
