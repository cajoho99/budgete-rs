//! Savings-goal SQL shared by the server functions and the DB integration
//! tests (no DB access here; compiles for client and server).

/// Every goal of household `$1` with its progress: minus the sum of booked
/// transactions from the goal's start date that are in the linked category
/// (or one of its subcategories) or tagged with the linked project. Putting
/// money aside is an expense (negative), so it counts up; taking money back
/// counts down.
pub const LIST_GOALS_SQL: &str = r#"
SELECT g.id, g.name, g.target_amount, g.target_date, g.start_date,
       g.category_id, c.name AS category_name, c.color AS category_color,
       c.parent_id AS category_parent_id, c.ignored AS category_ignored,
       g.group_id, gr.name AS group_name, gr.description AS group_description,
       COALESCE((
           SELECT -SUM(t.amount)
           FROM transactions t
           LEFT JOIN categories tc ON tc.id = t.category_id
           WHERE t.household_id = g.household_id
             AND t.is_pending = false
             AND NOT EXISTS (SELECT 1 FROM transaction_links l
                             WHERE l.incoming_id = t.id OR (NOT l.is_transfer AND l.outgoing_id = t.id))
             AND t.date >= g.start_date
             AND (
                 (g.category_id IS NOT NULL
                  AND (t.category_id = g.category_id OR tc.parent_id = g.category_id))
                 OR
                 (g.group_id IS NOT NULL
                  AND EXISTS (SELECT 1 FROM transaction_groups tg
                              WHERE tg.transaction_id = t.id AND tg.group_id = g.group_id))
             )
       ), 0) AS saved
FROM savings_goals g
LEFT JOIN categories c ON c.id = g.category_id
LEFT JOIN groups gr ON gr.id = g.group_id
WHERE g.household_id = $1
ORDER BY g.target_date NULLS LAST, g.created_at
"#;
