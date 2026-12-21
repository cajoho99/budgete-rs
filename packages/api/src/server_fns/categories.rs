use crate::models::Category;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool, crate::db_rows::CategoryRow};

/// List all categories for the current household, ordered so each parent is
/// immediately followed by its subcategories.
#[server]
pub async fn list_categories() -> Result<Vec<Category>, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    let rows: Vec<CategoryRow> = sqlx::query_as(
        "SELECT id, name, color, parent_id, ignored FROM categories \
         WHERE household_id = $1 \
         ORDER BY COALESCE(parent_id, id), parent_id NULLS FIRST, name",
    )
    .bind(household_id)
    .fetch_all(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows.into_iter().map(Into::into).collect())
}

/// Create a new category for the current household. Pass `parent_id = Some(…)` to
/// create a subcategory.
#[server]
pub async fn create_category(
    name: String,
    color: String,
    parent_id: Option<Uuid>,
    ignored: bool,
) -> Result<Category, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    // Subcategories always inherit their parent's color.
    let color = if let Some(parent_id) = parent_id {
        let parent_color: Option<String> =
            sqlx::query_scalar("SELECT color FROM categories WHERE id = $1 AND household_id = $2")
                .bind(parent_id)
                .bind(household_id)
                .fetch_optional(db)
                .await
                .map_err(|e| ServerFnError::new(e.to_string()))?;
        parent_color.ok_or_else(|| ServerFnError::new("unknown parent category"))?
    } else {
        color
    };
    let row: CategoryRow = sqlx::query_as(
        "INSERT INTO categories (name, color, parent_id, ignored, household_id) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, name, color, parent_id, ignored",
    )
    .bind(&name)
    .bind(&color)
    .bind(parent_id)
    .bind(ignored)
    .bind(household_id)
    .fetch_one(db)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(row.into())
}

/// Rename and/or recolor an existing category owned by the current household.
/// Recoloring a parent updates all its subcategories to the same color.
#[server]
pub async fn update_category(
    id: Uuid,
    name: String,
    color: String,
    ignored: bool,
) -> Result<Category, ServerFnError> {
    let household_id = current_household_id().await?;
    let mut tx = pool()
        .begin()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let current: Option<(Option<Uuid>, String)> = sqlx::query_as(
        "SELECT c.parent_id, COALESCE(p.color, c.color) \
         FROM categories c LEFT JOIN categories p ON p.id = c.parent_id \
         WHERE c.id = $1 AND c.household_id = $2",
    )
    .bind(id)
    .bind(household_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((parent_id, effective_color)) = current else {
        return Err(ServerFnError::new("unknown category"));
    };
    let color = if parent_id.is_some() {
        effective_color
    } else {
        color
    };
    let row: CategoryRow = sqlx::query_as(
        "UPDATE categories SET name = $1, color = $2, ignored = $3 \
         WHERE id = $4 AND household_id = $5 \
         RETURNING id, name, color, parent_id, ignored",
    )
    .bind(&name)
    .bind(&color)
    .bind(ignored)
    .bind(id)
    .bind(household_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    if row.parent_id.is_none() {
        sqlx::query(
            "UPDATE categories SET color = $1 \
             WHERE parent_id = $2 AND household_id = $3",
        )
        .bind(&row.color)
        .bind(row.id)
        .bind(household_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    }
    tx.commit()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(row.into())
}

/// Delete a category owned by the current household. Deleting a top-level category
/// cascades to its subcategories; ON DELETE SET NULL then unclassifies any
/// transactions that were in those subcategories.
#[server]
pub async fn delete_category(id: Uuid) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    sqlx::query("DELETE FROM categories WHERE id = $1 AND household_id = $2")
        .bind(id)
        .bind(household_id)
        .execute(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Assign a category to a transaction owned by the current household (pass `None`
/// to un-classify).
#[server]
pub async fn classify_transaction(
    tx_id: Uuid,
    category_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    sqlx::query("UPDATE transactions SET category_id = $1 WHERE id = $2 AND household_id = $3")
        .bind(category_id)
        .bind(tx_id)
        .bind(household_id)
        .execute(db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}
