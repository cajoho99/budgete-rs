//! Managing personal tokens for the Apple Pay (Wallet) Shortcut.

use crate::models::WalletToken;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use {
    crate::auth::session::current_user_id,
    crate::db::pool,
    crate::wallet::{generate_token, hash_token},
};

/// (id, name, created_at, last_used_at)
#[cfg(feature = "server")]
type TokenRow = (
    uuid::Uuid,
    String,
    chrono::DateTime<chrono::Utc>,
    Option<chrono::DateTime<chrono::Utc>>,
);

/// The signed-in user's tokens, newest first.
#[server]
pub async fn list_wallet_tokens() -> Result<Vec<WalletToken>, ServerFnError> {
    let user_id = current_user_id().await?;
    let rows: Vec<TokenRow> = sqlx::query_as(
        "SELECT id, name, created_at, last_used_at FROM api_tokens \
         WHERE user_id = $1 ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(id, name, created_at, last_used_at)| WalletToken {
            id,
            name,
            created_at,
            last_used_at,
        })
        .collect())
}

/// Create a token for the signed-in user and return the secret. This is the
/// only time it is ever available; only its hash is stored.
#[server]
pub async fn create_wallet_token(
    name: String,
    base_url: Option<String>,
) -> Result<String, ServerFnError> {
    let user_id = current_user_id().await?;
    let name = name.trim();
    let name = if name.is_empty() { "iPhone" } else { name };
    let base_url = base_url
        .as_deref()
        .and_then(crate::wallet::normalize_origin);
    let token = generate_token();
    sqlx::query(
        "INSERT INTO api_tokens (user_id, name, token_hash, base_url) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(name)
    .bind(hash_token(&token))
    .bind(base_url)
    .execute(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(token)
}

/// Revoke one of the signed-in user's tokens.
#[server]
pub async fn revoke_wallet_token(id: uuid::Uuid) -> Result<(), ServerFnError> {
    let user_id = current_user_id().await?;
    sqlx::query("DELETE FROM api_tokens WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(pool())
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}
