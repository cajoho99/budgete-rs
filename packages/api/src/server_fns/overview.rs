//! Household settings for the Overview page.

use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool};

/// Save which categories should be shown in the overview's "left to spend"
/// strip. An empty list explicitly hides all categories.
#[server]
pub async fn set_overview_categories(category_ids: Vec<Uuid>) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let mut ids = category_ids;
    ids.sort();
    ids.dedup();
    for id in &ids {
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND household_id = $2)",
        )
        .bind(id)
        .bind(household_id)
        .fetch_one(pool())
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        if !owned {
            return Err(ServerFnError::new("unknown category"));
        }
    }
    sqlx::query(
        "INSERT INTO overview_settings (household_id, category_ids) VALUES ($1, $2) \
         ON CONFLICT (household_id) DO UPDATE SET category_ids = EXCLUDED.category_ids",
    )
    .bind(household_id)
    .bind(&ids)
    .execute(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}
