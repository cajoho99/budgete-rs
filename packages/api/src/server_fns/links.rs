use crate::models::{TransactionLink, TransactionLinks};
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use {crate::auth::session::current_household_id, crate::db::pool, rust_decimal::Decimal};

#[server]
pub async fn list_transaction_links() -> Result<TransactionLinks, ServerFnError> {
    let household = current_household_id().await?;
    let rows = sqlx::query_as::<_, (Uuid, Uuid, bool)>(
        "SELECT l.incoming_id, l.outgoing_id, l.is_transfer FROM transaction_links l
         JOIN transactions t ON t.id = l.incoming_id WHERE t.household_id = $1",
    )
    .bind(household)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    let outlay_categories = sqlx::query_scalar(
        "SELECT c.id FROM categories c LEFT JOIN categories p ON p.id = c.parent_id
         WHERE c.household_id = $1 AND (c.budget_kind = 'outlay' OR p.budget_kind = 'outlay')",
    )
    .bind(household)
    .fetch_all(pool())
    .await
    .map_err(db_err)?;
    Ok(TransactionLinks {
        links: rows
            .into_iter()
            .map(|(incoming_id, outgoing_id, is_transfer)| TransactionLink {
                incoming_id,
                outgoing_id,
                is_transfer,
            })
            .collect(),
        outlay_categories,
    })
}

#[cfg(feature = "server")]
fn db_err(error: sqlx::Error) -> ServerFnError {
    ServerFnError::new(error.to_string())
}

#[server]
pub async fn link_transactions(link: TransactionLink) -> Result<(), ServerFnError> {
    save_transaction_link(pool(), current_household_id().await?, link).await
}

#[cfg(feature = "server")]
pub async fn save_transaction_link(
    db: &sqlx::PgPool,
    household: Uuid,
    link: TransactionLink,
) -> Result<(), ServerFnError> {
    let mut tx = db.begin().await.map_err(db_err)?;

    // Lock both rows in stable order. Links sharing an outlay are serialized.
    let rows = sqlx::query_as::<_, (Uuid, Decimal, String, bool)>(
        "SELECT t.id, t.amount, t.currency,
                COALESCE(c.budget_kind = 'outlay' OR p.budget_kind = 'outlay', false)
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         LEFT JOIN categories p ON p.id = c.parent_id
         WHERE t.household_id = $1 AND t.id IN ($2, $3) AND NOT t.is_pending
           AND t.split_total IS NULL
         ORDER BY t.id FOR UPDATE OF t",
    )
    .bind(household)
    .bind(link.incoming_id)
    .bind(link.outgoing_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;

    let (Some((_, incoming, currency, _)), Some((_, outgoing, outgoing_currency, outlay))) = (
        rows.iter().find(|row| row.0 == link.incoming_id),
        rows.iter().find(|row| row.0 == link.outgoing_id),
    ) else {
        return Err(ServerFnError::new("Choose two booked transactions."));
    };
    if *incoming <= Decimal::ZERO || *outgoing >= Decimal::ZERO || currency != outgoing_currency {
        return Err(ServerFnError::new(
            "Choose an incoming and an outgoing transaction in the same currency.",
        ));
    }
    let (repaid, already_linked, incoming_used) = sqlx::query_as::<_, (Decimal, bool, bool)>(
        "SELECT COALESCE(SUM(t.amount) FILTER (WHERE l.outgoing_id = $1), 0),
                COALESCE(bool_or(l.outgoing_id = $1 AND l.is_transfer), false),
                COALESCE(bool_or(l.incoming_id = $2), false)
         FROM transaction_links l JOIN transactions t ON t.id = l.incoming_id
         WHERE l.outgoing_id = $1 OR l.incoming_id = $2",
    )
    .bind(link.outgoing_id)
    .bind(link.incoming_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    if incoming_used || already_linked {
        return Err(ServerFnError::new("A transaction is already linked."));
    }
    if link.is_transfer {
        if *outlay || *incoming != -*outgoing || repaid != Decimal::ZERO {
            return Err(ServerFnError::new(
                "A transfer needs equal amounts and an outgoing transaction outside Outlays.",
            ));
        }
    } else if !outlay || repaid + *incoming > -*outgoing {
        return Err(ServerFnError::new(
            "Choose an outlay with enough remaining to cover this repayment.",
        ));
    }
    sqlx::query("INSERT INTO transaction_links VALUES ($1, $2, $3)")
        .bind(link.incoming_id)
        .bind(link.outgoing_id)
        .bind(link.is_transfer)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

#[server]
pub async fn unlink_transaction(incoming_id: Uuid) -> Result<(), ServerFnError> {
    sqlx::query(
        "DELETE FROM transaction_links l USING transactions t
         WHERE l.incoming_id = t.id AND t.id = $1 AND t.household_id = $2",
    )
    .bind(incoming_id)
    .bind(current_household_id().await?)
    .execute(pool())
    .await
    .map_err(db_err)?;
    Ok(())
}
