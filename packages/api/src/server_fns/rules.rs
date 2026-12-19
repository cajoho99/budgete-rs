//! Auto-categorization rules: "always sort `<pattern>` as `<category>`".
//! The matching itself lives in [`crate::rules`].

use crate::models::CategoryRule;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool, crate::models::Category};

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

#[cfg(feature = "server")]
type LoadedRule = (String, Uuid, Option<Uuid>);

/// All of a household's rules as `(pattern, category_id, for_user)`, ready for
/// [`crate::rules::match_rule`]. Loaded once per import.
#[cfg(feature = "server")]
pub(crate) async fn load_rules(household_id: Uuid) -> Result<Vec<LoadedRule>, ServerFnError> {
    sqlx::query_as(
        "SELECT r.pattern, r.category_id, member.id FROM category_rules r
         LEFT JOIN users member ON member.id = r.for_user AND member.household_id = r.household_id
         WHERE r.household_id = $1",
    )
    .bind(household_id)
    .fetch_all(pool())
    .await
    .map_err(db_err)
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
struct RuleRow {
    id: Uuid,
    pattern: String,
    for_user: Option<Uuid>,
    cat_id: Uuid,
    cat_name: String,
    cat_color: String,
    cat_parent_id: Option<Uuid>,
    cat_ignored: bool,
}

#[cfg(feature = "server")]
impl From<RuleRow> for CategoryRule {
    fn from(r: RuleRow) -> Self {
        CategoryRule {
            id: r.id,
            pattern: r.pattern,
            for_user: r.for_user,
            category: Category {
                id: r.cat_id,
                name: r.cat_name,
                color: r.cat_color,
                parent_id: r.cat_parent_id,
                ignored: r.cat_ignored,
            },
        }
    }
}

/// The household's rules, alphabetically by pattern.
#[server]
pub async fn list_rules() -> Result<Vec<CategoryRule>, ServerFnError> {
    let household_id = current_household_id().await?;
    let rows: Vec<RuleRow> = sqlx::query_as(
        r#"
        SELECT r.id, r.pattern, member.id AS for_user, c.id AS cat_id, c.name AS cat_name, c.color AS cat_color,
               c.parent_id AS cat_parent_id, c.ignored AS cat_ignored
        FROM category_rules r
        JOIN categories c ON c.id = r.category_id
        LEFT JOIN users member ON member.id = r.for_user AND member.household_id = r.household_id
        WHERE r.household_id = $1
        ORDER BY lower(r.pattern)
        "#,
    )
    .bind(household_id)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Create a rule, or point an existing rule with the same text (any case) at
/// a new category. The category must belong to the household.
#[server]
pub async fn create_rule(
    pattern: String,
    category_id: Uuid,
    for_user: Option<Uuid>,
) -> Result<CategoryRule, ServerFnError> {
    let household_id = current_household_id().await?;
    let pattern = pattern.trim().to_string();
    if pattern.is_empty() {
        return Err(ServerFnError::new("Write some text to match."));
    }
    let owned: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND household_id = $2)",
    )
    .bind(category_id)
    .bind(household_id)
    .fetch_one(pool())
    .await
    .map_err(db_err)?;
    if !owned {
        return Err(ServerFnError::new("unknown category"));
    }

    if let Some(user) = for_user {
        super::transactions::ensure_member(household_id, user).await?;
    }

    let row: RuleRow = sqlx::query_as(crate::rules::UPSERT_RULE_SQL)
        .bind(household_id)
        .bind(&pattern)
        .bind(category_id)
        .bind(for_user)
        .fetch_one(pool())
        .await
        .map_err(db_err)?;
    Ok(row.into())
}

/// Delete one of the household's rules. Purchases it already sorted keep
/// their category.
#[server]
pub async fn delete_rule(id: Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    sqlx::query("DELETE FROM category_rules WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Sort every booked, unsorted purchase a rule matches. Returns how many
/// purchases were sorted.
#[server]
pub async fn apply_rules_to_unsorted() -> Result<u32, ServerFnError> {
    let household_id = current_household_id().await?;
    let result = sqlx::query(crate::rules::APPLY_RULES_SQL)
        .bind(household_id)
        .execute(pool())
        .await
        .map_err(db_err)?;
    Ok(result.rows_affected() as u32)
}
