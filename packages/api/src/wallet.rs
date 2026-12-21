//! Live Apple Pay purchases from the iOS Shortcuts "Wallet transaction"
//! automation, and their month-end confirmation against the bank file.
//!
//! Flow:
//! 1. A household member creates a personal token (Household page).
//! 2. Their Shortcut posts `{ merchant, amount }` to
//!    `POST /api/wallet/transactions` with `Authorization: Bearer <token>`.
//! 3. The purchase is stored with `source = "wallet"`: a *preliminary* entry
//!    that counts in the budget and can be sorted right away.
//! 4. When a bank file is imported, each bank row first looks for a matching
//!    preliminary entry (same amount, date within a few days). A match is
//!    confirmed in place, keeping its category, instead of being inserted twice.

use crate::models::{BudgetKind, BudgetOverview};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Serialize;
use std::str::FromStr;
use uuid::Uuid;

/// `transactions.source` of a live purchase not yet confirmed by the bank.
pub const WALLET_SOURCE: &str = "wallet";

/// Prefix that makes tokens easy to recognise (and to grep for in logs).
pub const TOKEN_PREFIX: &str = "bgt_";

/// How far a bank booking date may be from the Apple Pay date and still match.
/// Banks book card purchases days later (longer over weekends, holidays and
/// for hotels or petrol), rarely earlier. The amount must match exactly and the
/// nearest date wins, so a wide window is safe.
pub const MATCH_DAYS_BEFORE: i64 = 1;
pub const MATCH_DAYS_AFTER: i64 = 10;

/// Parse the amount Shortcuts sends, which is a formatted currency string such
/// as `"123,45 kr"`, `"SEK 1 234,50"`, `"1,234.50"` or a plain number.
/// Returns the absolute value; purchases are stored as negative amounts.
pub fn parse_wallet_amount(raw: &str) -> Option<Decimal> {
    let kept: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    if kept.is_empty() {
        return None;
    }
    // The last separator is the decimal one if 1–2 digits follow it;
    // every other separator groups thousands.
    let last_sep = kept.rfind([',', '.']);
    let normalized = match last_sep {
        Some(i) if (1..=2).contains(&(kept.len() - i - 1)) => {
            let (int_part, frac) = kept.split_at(i);
            let int_digits: String = int_part.chars().filter(char::is_ascii_digit).collect();
            format!(
                "{}.{}",
                if int_digits.is_empty() {
                    "0"
                } else {
                    &int_digits
                },
                &frac[1..]
            )
        }
        _ => kept.chars().filter(char::is_ascii_digit).collect(),
    };
    Decimal::from_str(&normalized)
        .ok()
        .map(|d| d.abs().round_dp(2))
        .filter(|d| !d.is_zero())
}

/// Accept only a bare origin (`scheme://host[:port]`), as sent by the browser.
pub fn normalize_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let valid = !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    valid.then(|| trimmed.to_string())
}

/// Whether a bank row dated `bank_date` may be the same purchase as a live
/// entry dated `wallet_date`.
pub fn dates_match(wallet_date: NaiveDate, bank_date: NaiveDate) -> bool {
    let diff = (bank_date - wallet_date).num_days();
    (-MATCH_DAYS_BEFORE..=MATCH_DAYS_AFTER).contains(&diff)
}

#[cfg(feature = "server")]
pub use server::*;

/// One category line in the read-only iPhone widget summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidgetCategory {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    /// Parent category name when this is a subcategory.
    pub parent: Option<String>,
    /// Available budget for this period (`None` = no budget set).
    pub budget: Option<Decimal>,
    pub spent: Decimal,
    pub remaining: Decimal,
}

/// Everything the read-only iPhone widget needs, in one small JSON payload.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidgetSummary {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub today: NaiveDate,
    pub days_left: i64,
    /// Budget left on variable costs (same as the overview hero).
    pub total_budget: Decimal,
    pub total_spent: Decimal,
    pub total_remaining: Decimal,
    /// The categories picked in "Left to spend by category" on the overview.
    pub categories: Vec<WidgetCategory>,
    pub unsorted_count: i64,
    pub unsorted_spent: Decimal,
}

fn default_overview_category_ids(overview: &BudgetOverview) -> Vec<Uuid> {
    overview
        .envelopes
        .iter()
        .filter(|e| {
            e.kind == BudgetKind::Variable && (e.budget.is_some() || e.spent > Decimal::ZERO)
        })
        .map(|e| e.category_id)
        .collect()
}

/// Build the widget payload from the same `BudgetOverview` the web overview
/// uses, so the widget always agrees with what is shown in the app.
pub fn build_widget_summary(overview: &BudgetOverview) -> WidgetSummary {
    let budgeted: Vec<_> = overview
        .envelopes
        .iter()
        .filter(|e| e.budget.is_some() && e.kind == BudgetKind::Variable)
        .collect();
    let total_budget: Decimal = budgeted.iter().map(|e| e.available()).sum();
    let total_spent: Decimal = budgeted.iter().map(|e| e.spent).sum();

    let selected_ids = overview
        .overview_category_ids
        .clone()
        .unwrap_or_else(|| default_overview_category_ids(overview));

    let mut categories = Vec::new();
    for id in selected_ids {
        if let Some(e) = overview.envelopes.iter().find(|e| e.category_id == id) {
            let budget = e.budget.map(|_| e.available());
            categories.push(WidgetCategory {
                id: e.category_id,
                name: e.name.clone(),
                color: e.color.clone(),
                parent: None,
                budget,
                spent: e.spent,
                remaining: budget.unwrap_or_default() - e.spent,
            });
        } else if let Some((parent, sub)) = overview.envelopes.iter().find_map(|e| {
            e.subcategories
                .iter()
                .find(|s| s.category_id == id)
                .map(|s| (e, s))
        }) {
            categories.push(WidgetCategory {
                id: sub.category_id,
                name: sub.name.clone(),
                color: sub.color.clone(),
                parent: Some(parent.name.clone()),
                budget: sub.budget,
                spent: sub.spent,
                remaining: sub.budget.unwrap_or_default() - sub.spent,
            });
        }
    }

    let days_left = if overview.today > overview.period_end {
        0
    } else {
        (overview.period_end - overview.today).num_days() + 1
    };

    WidgetSummary {
        period_start: overview.period_start,
        period_end: overview.period_end,
        today: overview.today,
        days_left,
        total_budget,
        total_spent,
        total_remaining: total_budget - total_spent,
        categories,
        unsorted_count: overview.unsorted_count,
        unsorted_spent: overview.unsorted_spent,
    }
}

/// Candidate for bank confirmation, scoped by household, currency and known payer.
pub const BANK_CONFIRMATION_CANDIDATE_SQL: &str = "SELECT id FROM transactions \
             WHERE household_id = $1 AND source = $2 AND split_of IS NULL \
               AND COALESCE(split_total, amount) = $3 \
               AND date BETWEEN $4 - $5::int AND $4 + $6::int \
               AND currency = $7 AND ($8::uuid IS NULL OR paid_by = $8) \
             ORDER BY ABS(date - $4), created_at \
             LIMIT 1 FOR UPDATE";

#[cfg(feature = "server")]
mod server {
    use super::*;
    use crate::db::pool;
    use axum::{
        http::{header, HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        Json,
    };
    use serde::Deserialize;
    use sha2::{Digest, Sha256};
    use uuid::Uuid;

    /// SHA-256 hex of a token; only this is stored.
    pub fn hash_token(token: &str) -> String {
        Sha256::digest(token.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A new random token (two v4 UUIDs = 244 random bits).
    pub fn generate_token() -> String {
        format!(
            "{TOKEN_PREFIX}{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        )
    }

    /// Body sent by the Shortcut. Every field is optional on purpose: the
    /// Wallet trigger sometimes passes blanks, and we answer with a readable
    /// message instead of a parse error.
    #[derive(Debug, Deserialize, Default)]
    pub struct WalletPayload {
        #[serde(default)]
        pub merchant: Option<String>,
        #[serde(default)]
        pub amount: Option<serde_json::Value>,
        #[serde(default)]
        pub card: Option<String>,
        #[serde(default)]
        pub name: Option<String>,
    }

    fn reply(status: StatusCode, ok: bool, message: impl Into<String>) -> Response {
        (
            status,
            Json(serde_json::json!({ "ok": ok, "message": message.into() })),
        )
            .into_response()
    }

    /// The household of the user owning `token` and the address the key was
    /// created from, marking the token as used.
    pub(crate) async fn household_for_token(
        token: &str,
    ) -> Result<Option<(Uuid, Option<String>, Uuid)>, sqlx::Error> {
        sqlx::query_as(
            "UPDATE api_tokens t SET last_used_at = NOW() \
             FROM users u, users payer \
             WHERE t.token_hash = $1 AND u.id = t.user_id \
               AND payer.id = COALESCE(t.paid_by, u.id) AND payer.household_id = u.household_id \
             RETURNING u.household_id, t.base_url, payer.id",
        )
        .bind(hash_token(token))
        .fetch_optional(pool())
        .await
    }

    /// `base` + `path`, where `base` is an origin like `https://budget.tail1234.ts.net`.
    pub fn join_url(base: &str, path: &str) -> String {
        format!("{}{path}", base.trim_end_matches('/'))
    }

    /// Extract the personal API token from `Authorization: Bearer …` (or a bare
    /// value, for convenience when testing with curl).
    fn auth_token(headers: &HeaderMap) -> &str {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer ").or(Some(v)))
            .map(str::trim)
            .unwrap_or_default()
    }

    async fn authenticate(
        headers: &HeaderMap,
    ) -> Result<(Uuid, Option<String>, Uuid), Box<Response>> {
        let token = auth_token(headers);
        if !token.starts_with(TOKEN_PREFIX) {
            return Err(Box::new(reply(
                StatusCode::UNAUTHORIZED,
                false,
                "Budget: missing or invalid token",
            )));
        }
        match household_for_token(token).await {
            Ok(Some(found)) => Ok(found),
            Ok(None) => Err(Box::new(reply(
                StatusCode::UNAUTHORIZED,
                false,
                "Budget: unknown token",
            ))),
            Err(e) => {
                tracing::error!("wallet token lookup failed: {e}");
                Err(Box::new(reply(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    false,
                    "Budget: server error",
                )))
            }
        }
    }

    /// `GET /api/widget/summary`: read-only budget snapshot for an iPhone
    /// widget, authenticated with the same personal token as the Apple Pay
    /// Shortcut.
    pub async fn widget_summary_handler(headers: HeaderMap) -> Response {
        let (household_id, _base_url, _payer) = match authenticate(&headers).await {
            Ok(found) => found,
            Err(response) => return *response,
        };
        match crate::server_fns::budgets::build_budget_overview(household_id, 0).await {
            Ok(overview) => Json(build_widget_summary(&overview)).into_response(),
            Err(e) => {
                tracing::error!("widget summary failed: {e}");
                reply(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    false,
                    "Budget: could not load summary",
                )
            }
        }
    }

    /// `POST /api/wallet/transactions`: store one live Apple Pay purchase.
    /// The JSON reply's `message` is meant to be shown as a notification.
    pub async fn wallet_transaction_handler(
        headers: HeaderMap,
        body: Option<Json<WalletPayload>>,
    ) -> Response {
        let (household_id, base_url, payer) = match authenticate(&headers).await {
            Ok(found) => found,
            Err(response) => return *response,
        };

        let Json(payload) = body.unwrap_or_default();
        let raw_amount = match &payload.amount {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let Some(amount) = parse_wallet_amount(&raw_amount) else {
            return reply(
                StatusCode::BAD_REQUEST,
                false,
                format!("Budget: could not read the amount \u{201c}{raw_amount}\u{201d}"),
            );
        };
        let merchant = payload
            .merchant
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .or(payload
                .name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty()))
            .unwrap_or("Apple Pay")
            .to_string();
        let card = payload.card.unwrap_or_default();

        let today = chrono::Local::now().date_naive();
        // Unique per purchase: two identical coffees on the same day are two rows.
        let dedup_hash = hash_token(&format!(
            "{WALLET_SOURCE}|{}|{merchant}|{amount}|{card}",
            Uuid::new_v4()
        ));

        let result: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
            "INSERT INTO transactions \
             (date, description, amount, source, currency, dedup_hash, is_pending, household_id, paid_by) \
             VALUES ($1, $2, $3, $4, 'SEK', $5, false, $6, $7) RETURNING id",
        )
        .bind(today)
        .bind(&merchant)
        .bind(-amount)
        .bind(WALLET_SOURCE)
        .bind(&dedup_hash)
        .bind(household_id)
        .bind(payer)
        .fetch_one(pool())
        .await;

        match result {
            Ok(id) => {
                // A link straight to sorting this purchase, for the Shortcut's
                // optional "Sort now?" step. Built from the address the phone
                // used (honouring a proxy such as `tailscale serve`).
                // Prefer the address saved with the key; fall back to the
                // request's own address for keys made before that existed.
                let path = format!("/sort/{id}");
                let url = match base_url.filter(|b| !b.is_empty()) {
                    Some(base) => join_url(&base, &path),
                    None => {
                        let header = |name: &str| {
                            headers
                                .get(name)
                                .and_then(|v| v.to_str().ok())
                                .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
                        };
                        let host = header("x-forwarded-host").or_else(|| header("host"));
                        let proto =
                            header("x-forwarded-proto").unwrap_or_else(|| "http".to_string());
                        host.map(|h| join_url(&format!("{proto}://{h}"), &path))
                            .unwrap_or(path)
                    }
                };
                (
                    StatusCode::CREATED,
                    Json(serde_json::json!({
                        "ok": true,
                        "message": format!("{merchant} – {} kr", format!("{amount:.2}").replace('.', ",")),
                        "id": id,
                        "url": url,
                    })),
                )
                    .into_response()
            }
            Err(e) => {
                tracing::error!("wallet insert failed: {e}");
                reply(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    false,
                    "Budget: could not save",
                )
            }
        }
    }

    /// Confirm a live purchase with a bank row: if a preliminary entry with the
    /// same amount and a nearby date exists, give it the bank's date, source and
    /// dedup hash and return `true`. Its description (the store name Apple Pay
    /// reported, usually clearer than the bank's text), category and projects
    /// are kept.
    pub async fn confirm_with_bank_row(
        household_id: Uuid,
        date: NaiveDate,
        amount: Decimal,
        source: &str,
        currency: &str,
        dedup_hash: &str,
        paid_by: Option<Uuid>,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = pool().begin().await?;
        let candidate: Option<Uuid> = sqlx::query_scalar(super::BANK_CONFIRMATION_CANDIDATE_SQL)
            .bind(household_id)
            .bind(WALLET_SOURCE)
            .bind(amount)
            .bind(date)
            .bind(MATCH_DAYS_AFTER as i32)
            .bind(MATCH_DAYS_BEFORE as i32)
            .bind(currency)
            .bind(paid_by)
            .fetch_optional(&mut *tx)
            .await?;

        let Some(id) = candidate else {
            return Ok(false);
        };
        sqlx::query(
            "UPDATE transactions \
             SET date = $2, source = $3, currency = $4, dedup_hash = $5, is_pending = false \
             WHERE id = $1",
        )
        .bind(id)
        .bind(date)
        .bind(source)
        .bind(currency)
        .bind(dedup_hash)
        .execute(&mut *tx)
        .await?;
        // Parts split off a live purchase follow it to the bank's date and source.
        sqlx::query(
            "UPDATE transactions SET date = $2, source = $3, currency = $4 WHERE split_of = $1",
        )
        .bind(id)
        .bind(date)
        .bind(source)
        .bind(currency)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Live purchases older than a week that no bank file has confirmed yet.
    pub async fn count_unconfirmed(household_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM transactions \
             WHERE household_id = $1 AND source = $2 AND split_of IS NULL \
               AND date < CURRENT_DATE - 7",
        )
        .bind(household_id)
        .bind(WALLET_SOURCE)
        .fetch_one(pool())
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn parses_shortcut_amounts() {
        assert_eq!(parse_wallet_amount("123,45 kr"), Some(d("123.45")));
        assert_eq!(parse_wallet_amount("SEK 1 234,50"), Some(d("1234.50")));
        assert_eq!(parse_wallet_amount("1,234.50"), Some(d("1234.50")));
        assert_eq!(parse_wallet_amount("1.234,5"), Some(d("1234.5")));
        assert_eq!(parse_wallet_amount("49"), Some(d("49")));
        assert_eq!(parse_wallet_amount("-79,00 kr"), Some(d("79.00")));
        assert_eq!(parse_wallet_amount("1 299 kr"), Some(d("1299")));
        assert_eq!(parse_wallet_amount("0,00 kr"), None);
        assert_eq!(parse_wallet_amount(""), None);
        assert_eq!(parse_wallet_amount("kr"), None);
    }

    #[test]
    fn origins() {
        assert_eq!(
            normalize_origin("https://budget.tail1234.ts.net/"),
            Some("https://budget.tail1234.ts.net".to_string())
        );
        assert_eq!(
            normalize_origin("http://100.64.1.2:8080"),
            Some("http://100.64.1.2:8080".to_string())
        );
        assert_eq!(normalize_origin("http://"), None);
        assert_eq!(normalize_origin("https://x.com/evil"), None);
        assert_eq!(normalize_origin("javascript:alert(1)"), None);
    }

    #[test]
    fn matching_window() {
        let day = |n| NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
        assert!(dates_match(day(10), day(10)));
        assert!(dates_match(day(10), day(13)));
        assert!(dates_match(day(10), day(20)));
        assert!(!dates_match(day(10), day(21)));
        assert!(dates_match(day(10), day(9)));
        assert!(!dates_match(day(10), day(8)));
    }

    fn envelope(
        id: Uuid,
        name: &str,
        kind: BudgetKind,
        budget: Option<&str>,
        spent: &str,
    ) -> crate::models::Envelope {
        crate::models::Envelope {
            category_id: id,
            name: name.to_string(),
            color: "#8ba56b".to_string(),
            kind,
            kind_chosen: true,
            budget: budget.map(d),
            monthly_budget: budget.map(d),
            own_monthly_budget: budget.map(d),
            spent: d(spent),
            suggested: Decimal::ZERO,
            rollover: false,
            carried: Decimal::ZERO,
            subcategories: Vec::new(),
        }
    }

    #[test]
    fn widget_summary_matches_overview_selection() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let food_id = Uuid::new_v4();
        let rent_id = Uuid::new_v4();
        let sub_id = Uuid::new_v4();
        let mut food = envelope(food_id, "Mat", BudgetKind::Variable, Some("6000"), "3000");
        food.subcategories.push(crate::models::SubcategoryEnvelope {
            category_id: sub_id,
            name: "Lunch".to_string(),
            color: "#8ba56b".to_string(),
            spent: d("500"),
            budget: Some(d("1000")),
            monthly_budget: Some(d("1000")),
            suggested: Decimal::ZERO,
        });
        let overview = BudgetOverview {
            period_start: start,
            period_end: end,
            today,
            envelopes: vec![
                food,
                envelope(rent_id, "Hyra", BudgetKind::Fixed, Some("9000"), "9000"),
            ],
            income: d("25000"),
            unsorted_count: 1,
            unsorted_spent: d("100"),
            outlay_balance: Decimal::ZERO,
            insights: crate::models::SpendingInsights {
                period_start: start,
                period_end: end,
                total_spent: Decimal::ZERO,
                purchase_count: 0,
                categories: Vec::new(),
                common_spends: Vec::new(),
                repeated_spends: Vec::new(),
                calendar: Vec::new(),
                lookback_start: start,
                lookback_periods: 1,
            },
            overview_category_ids: Some(vec![sub_id]),
        };

        let summary = build_widget_summary(&overview);
        assert_eq!(summary.days_left, 10);
        assert_eq!(summary.total_budget, d("6000"));
        assert_eq!(summary.total_remaining, d("3000"));
        assert_eq!(summary.categories.len(), 1);
        assert_eq!(summary.categories[0].name, "Lunch");
        assert_eq!(summary.categories[0].parent.as_deref(), Some("Mat"));
        assert_eq!(summary.categories[0].remaining, d("500"));
    }
}
