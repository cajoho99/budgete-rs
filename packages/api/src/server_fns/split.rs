//! "Dela upp köp": split one purchase into parts with different categories,
//! and "Utlägg": money laid out for others, kept outside the budget.

use crate::models::{Category, SplitPart};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool};

/// `categories.budget_kind` of the Utlägg section.
pub const OUTLAY_KIND: &str = "outlay";

/// Check that positive, cent-precision parts fit within the purchase.
pub fn validate_split(total: Decimal, parts: &[SplitPart]) -> Result<Decimal, &'static str> {
    if parts.is_empty() {
        return Err("Add at least one part.");
    }
    if parts.iter().any(|p| p.amount <= Decimal::ZERO) {
        return Err("Every part needs an amount above zero.");
    }
    if parts.iter().any(|p| p.amount != p.amount.round_dp(2)) {
        return Err("Each part can have at most two decimal places.");
    }
    let sum: Decimal = parts.iter().map(|p| p.amount).sum();
    if sum > total.abs() {
        return Err("The parts must add up to no more than the whole purchase.");
    }
    Ok(sum)
}

#[cfg(feature = "server")]
fn db_err(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(e.to_string())
}

/// Split parts off a purchase. Each part becomes its own row (same date and
/// source) in its category; the original keeps the rest.
#[server]
pub async fn split_transaction(id: Uuid, parts: Vec<SplitPart>) -> Result<(), ServerFnError> {
    let household_id = current_household_id().await?;
    let mut tx = pool().begin().await.map_err(db_err)?;

    #[allow(clippy::type_complexity)] // one-off row shape, read straight into locals
    let parent: Option<(
        Decimal,
        Option<chrono::NaiveDate>,
        String,
        String,
        String,
        bool,
        String,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
    )> = sqlx::query_as(
        "SELECT amount, date, description, source, currency, is_pending, dedup_hash, split_of, \
                paid_by, for_user \
         FROM transactions WHERE id = $1 AND household_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(household_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let Some((
        amount,
        date,
        description,
        source,
        currency,
        is_pending,
        dedup_hash,
        split_of,
        paid_by,
        for_user,
    )) = parent
    else {
        return Err(ServerFnError::new("Purchase not found"));
    };
    if split_of.is_some() {
        return Err(ServerFnError::new(
            "This is already a part of a split purchase; split the original instead.",
        ));
    }
    let sum = validate_split(amount, &parts).map_err(ServerFnError::new)?;
    let sign = if amount < Decimal::ZERO {
        -Decimal::ONE
    } else {
        Decimal::ONE
    };

    for part in &parts {
        let owned: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND household_id = $2)",
        )
        .bind(part.category_id)
        .bind(household_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        if !owned {
            return Err(ServerFnError::new("unknown category"));
        }
        sqlx::query(
            "INSERT INTO transactions \
             (date, description, amount, source, currency, dedup_hash, is_pending, \
              category_id, household_id, split_of, paid_by, for_user) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(date)
        .bind(&description)
        .bind(sign * part.amount)
        .bind(&source)
        .bind(&currency)
        .bind(format!("{dedup_hash}#part#{}", Uuid::new_v4().simple()))
        .bind(is_pending)
        .bind(part.category_id)
        .bind(household_id)
        .bind(id)
        .bind(paid_by)
        .bind(for_user)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    // Right-hand sides read the old row, so split_total keeps the first total.
    sqlx::query(
        "UPDATE transactions SET amount = amount - $2, split_total = COALESCE(split_total, amount) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(sign * sum)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;
    Ok(())
}

/// The category to put money laid out for others in ("Utlägg › Vänner"),
/// created the first time it is needed. It never counts in the budget.
#[server]
pub async fn ensure_outlay_category(swedish: bool) -> Result<Category, ServerFnError> {
    let household_id = current_household_id().await?;
    let db = pool();
    let (parent_name, child_name) = if swedish {
        ("Utlägg", "Vänner")
    } else {
        ("Outlays", "Friends")
    };

    // The section: an existing outlay category, or one already named Utlägg/Outlays.
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM categories WHERE household_id = $1 AND parent_id IS NULL \
           AND (budget_kind = $2 OR name IN ('Utlägg', 'Outlays')) \
         ORDER BY (budget_kind = $2) DESC NULLS LAST LIMIT 1",
    )
    .bind(household_id)
    .bind(OUTLAY_KIND)
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    let parent_id = match existing {
        Some(id) => {
            sqlx::query("UPDATE categories SET budget_kind = $2, ignored = true WHERE id = $1")
                .bind(id)
                .bind(OUTLAY_KIND)
                .execute(db)
                .await
                .map_err(db_err)?;
            id
        }
        None => sqlx::query_scalar(
            "INSERT INTO categories (name, color, household_id, ignored, budget_kind) \
             VALUES ($1, '#a68bb2', $2, true, $3) RETURNING id",
        )
        .bind(parent_name)
        .bind(household_id)
        .bind(OUTLAY_KIND)
        .fetch_one(db)
        .await
        .map_err(db_err)?,
    };

    // The pickable subcategory (the sort queue chooses among subcategories).
    let child: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, color FROM categories WHERE parent_id = $1 ORDER BY created_at LIMIT 1",
    )
    .bind(parent_id)
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    let (id, name, color) = match child {
        Some(c) => c,
        None => sqlx::query_as(
            "INSERT INTO categories (name, color, household_id, parent_id, ignored) \
             VALUES ($1, '#a68bb2', $2, $3, true) RETURNING id, name, color",
        )
        .bind(child_name)
        .bind(household_id)
        .bind(parent_id)
        .fetch_one(db)
        .await
        .map_err(db_err)?,
    };
    sqlx::query("UPDATE categories SET ignored = true WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .map_err(db_err)?;

    Ok(Category {
        id,
        name,
        color,
        parent_id: Some(parent_id),
        ignored: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }
    fn part(a: &str) -> SplitPart {
        SplitPart {
            category_id: Uuid::nil(),
            amount: d(a),
        }
    }

    #[test]
    fn validates_splits() {
        assert_eq!(
            validate_split(d("-23000"), &[part("21083")]),
            Ok(d("21083"))
        );
        assert_eq!(
            validate_split(d("-800"), &[part("200"), part("150")]),
            Ok(d("350"))
        );
        assert!(validate_split(d("-800"), &[]).is_err());
        assert!(validate_split(d("-800"), &[part("0")]).is_err());
        assert_eq!(
            validate_split(d("-800"), &[part("500.25"), part("299.75")]),
            Ok(d("800"))
        );
        assert!(validate_split(d("-800"), &[part("0.001")]).is_err());
        assert!(validate_split(d("-800"), &[part("500"), part("400")]).is_err());
    }
}
