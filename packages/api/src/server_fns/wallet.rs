//! Managing personal tokens for the Apple Pay (Wallet) Shortcut.

use crate::models::WalletToken;
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {
    crate::auth::session::{current_household_id, current_user_id},
    crate::db::pool,
    crate::server_fns::transactions::ensure_member,
    crate::wallet::{generate_token, hash_token},
};

/// (id, payer, name, created_at, last_used_at)
#[cfg(feature = "server")]
type TokenRow = (
    Uuid,
    Uuid,
    String,
    chrono::DateTime<chrono::Utc>,
    Option<chrono::DateTime<chrono::Utc>>,
);

/// The signed-in user's tokens, newest first.
#[server]
pub async fn list_wallet_tokens() -> Result<Vec<WalletToken>, ServerFnError> {
    let user_id = current_user_id().await?;
    let rows: Vec<TokenRow> = sqlx::query_as(
        "SELECT id, COALESCE(paid_by, user_id), name, created_at, last_used_at FROM api_tokens \
         WHERE user_id = $1 ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool())
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(
            |(id, paid_by, name, created_at, last_used_at)| WalletToken {
                id,
                paid_by,
                name,
                created_at,
                last_used_at,
            },
        )
        .collect())
}

/// Create a token for the signed-in user and return the secret. This is the
/// only time it is ever available; only its hash is stored.
#[server]
pub async fn create_wallet_token(
    name: String,
    base_url: Option<String>,
    paid_by: Option<Uuid>,
) -> Result<String, ServerFnError> {
    let user_id = current_user_id().await?;
    if let Some(payer) = paid_by {
        ensure_member(current_household_id().await?, payer).await?;
    }
    let name = name.trim();
    let name = if name.is_empty() { "iPhone" } else { name };
    let base_url = base_url
        .as_deref()
        .and_then(crate::wallet::normalize_origin);
    let token = generate_token();
    sqlx::query(
        "INSERT INTO api_tokens (user_id, name, token_hash, base_url, paid_by) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(name)
    .bind(hash_token(&token))
    .bind(base_url)
    .bind(paid_by)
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

/// Change the payer of a key owned by the signed-in user.
#[server]
pub async fn set_wallet_token_payer(id: Uuid, paid_by: Uuid) -> Result<(), ServerFnError> {
    ensure_member(current_household_id().await?, paid_by).await?;
    let result = sqlx::query("UPDATE api_tokens SET paid_by = $1 WHERE id = $2 AND user_id = $3")
        .bind(paid_by)
        .bind(id)
        .bind(current_user_id().await?)
        .execute(pool())
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    if result.rows_affected() == 0 {
        return Err(ServerFnError::new("Key not found."));
    }
    Ok(())
}
