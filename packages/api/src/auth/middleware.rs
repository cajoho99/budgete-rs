use axum::{
    extract::Request,
    http::{header, StatusCode},
    middleware::Next,
    response::Response,
};

use super::session::session_token_from_headers;

/// Axum middleware that enforces authentication on every request except:
/// - `/api/*`    — server functions (auth via `current_household_id()`) + OAuth handlers
/// - `/login`    — the Dioxus login page
/// - `/assets/*` — static CSS / JS / images from the asset pipeline
/// - `/_dioxus/*` — Dioxus hot-reload and client bundle
/// - `/wasm/*`   — compiled Wasm + JS bundle served by dx
/// - PWA files from `public/` (`/manifest.webmanifest`, `/icon-*.png`) —
///   browsers fetch the manifest without cookies
///
/// Authenticated users without a household are redirected to `/household/setup`.
/// When `LOCAL_MODE=true`, all requests pass through unconditionally.
pub async fn require_auth(request: Request, next: Next) -> Response {
    if crate::config::config().local_mode {
        return next.run(request).await;
    }

    let path = request.uri().path().to_owned();

    let is_public = path.starts_with("/api/")
        || path.starts_with("/assets/")
        || path.starts_with("/_dioxus/")
        || path.starts_with("/wasm/")
        || path == "/login"
        || is_pwa_file(&path);

    if is_public {
        return next.run(request).await;
    }

    // This path needs a session but not a household.
    let needs_only_auth = path == "/household/setup";

    let session_state = {
        let headers = request.headers();
        match session_token_from_headers(headers) {
            None => None,
            Some(token) => get_session_state(token).await.ok().flatten(),
        }
    };

    match session_state {
        None => redirect("/login"),
        Some((_user_id, None)) if !needs_only_auth => redirect("/household/setup"),
        Some(_) => next.run(request).await,
    }
}

/// Returns `Some((user_id, household_id))` for a valid, unexpired session token.
async fn get_session_state(
    token: uuid::Uuid,
) -> Result<Option<(uuid::Uuid, Option<uuid::Uuid>)>, sqlx::Error> {
    use crate::db::pool;
    let row: Option<(uuid::Uuid, Option<uuid::Uuid>)> = sqlx::query_as(
        "SELECT u.id, u.household_id \
         FROM sessions s \
         JOIN users u ON u.id = s.user_id \
         WHERE s.token = $1 AND s.expires_at > NOW()",
    )
    .bind(token)
    .fetch_optional(pool())
    .await?;
    Ok(row)
}

/// Web-app manifest and home-screen icons served from `packages/web/public/`.
fn is_pwa_file(path: &str) -> bool {
    path == "/manifest.webmanifest"
        || (path.starts_with("/icon-") && path.ends_with(".png") && !path[1..].contains('/'))
}

fn redirect(location: &'static str) -> Response {
    axum::response::Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, location)
        .body(axum::body::Body::empty())
        .unwrap()
}

#[cfg(test)]
mod pwa_tests {
    use super::is_pwa_file;

    #[test]
    fn pwa_files_are_public() {
        assert!(is_pwa_file("/manifest.webmanifest"));
        assert!(is_pwa_file("/icon-192.png"));
        assert!(is_pwa_file("/icon-maskable-512.png"));
        assert!(!is_pwa_file("/icon-192.png/../transactions"));
        assert!(!is_pwa_file("/transactions"));
    }
}
