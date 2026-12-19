use crate::models::{Category, Group, Transaction};

// ---------------------------------------------------------------------------
// Row types for sqlx::query_as — used to avoid needing offline query data.
// These are server-only and live in this module.
// ---------------------------------------------------------------------------

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct CategoryRow {
    pub id: uuid::Uuid,
    pub name: String,
    pub color: String,
    pub parent_id: Option<uuid::Uuid>,
    pub ignored: bool,
}

#[cfg(feature = "server")]
impl From<CategoryRow> for Category {
    fn from(r: CategoryRow) -> Self {
        Category {
            id: r.id,
            name: r.name,
            color: r.color,
            parent_id: r.parent_id,
            ignored: r.ignored,
        }
    }
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct GroupRow {
    pub id: uuid::Uuid,
    pub name: String,
    pub description: String,
}

#[cfg(feature = "server")]
impl From<GroupRow> for Group {
    fn from(r: GroupRow) -> Self {
        Group {
            id: r.id,
            name: r.name,
            description: r.description,
        }
    }
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct TransactionRow {
    pub id: uuid::Uuid,
    pub date: Option<chrono::NaiveDate>,
    pub description: String,
    pub amount: rust_decimal::Decimal,
    pub source: String,
    pub currency: String,
    pub is_pending: bool,
    pub split_of: Option<uuid::Uuid>,
    pub paid_by: Option<uuid::Uuid>,
    pub paid_by_name: Option<String>,
    pub for_user: Option<uuid::Uuid>,
    pub for_user_name: Option<String>,
    pub category_id: Option<uuid::Uuid>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub category_parent_id: Option<uuid::Uuid>,
    pub category_ignored: Option<bool>,
    #[sqlx(default)]
    pub is_linked: bool,
}

#[cfg(feature = "server")]
impl From<TransactionRow> for Transaction {
    fn from(r: TransactionRow) -> Self {
        let category = r.category_id.map(|id| crate::models::Category {
            id,
            name: r.category_name.unwrap_or_default(),
            color: r.category_color.unwrap_or_default(),
            parent_id: r.category_parent_id,
            ignored: r.category_ignored.unwrap_or(false),
        });
        Transaction {
            id: r.id,
            date: r.date,
            description: r.description,
            amount: r.amount,
            source: r.source,
            currency: r.currency,
            is_pending: r.is_pending,
            category,
            split_of: r.split_of,
            paid_by: r.paid_by,
            paid_by_name: r.paid_by_name,
            for_user: r.for_user,
            for_user_name: r.for_user_name,
            is_linked: r.is_linked,
        }
    }
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct TotalsRow {
    pub expenses: rust_decimal::Decimal,
    pub income: rust_decimal::Decimal,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct PrevTotalsRow {
    pub expenses: rust_decimal::Decimal,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct CountRow {
    pub count: i64,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct CategorySpendRow {
    pub id: uuid::Uuid,
    pub name: String,
    pub color: String,
    pub parent_id: Option<uuid::Uuid>,
    pub parent_name: Option<String>,
    pub parent_color: Option<String>,
    pub expenses: rust_decimal::Decimal,
    pub income: rust_decimal::Decimal,
}

#[cfg(feature = "server")]
#[derive(sqlx::FromRow)]
pub(crate) struct OverTimeRow {
    pub period_start: chrono::NaiveDate,
    pub expenses: rust_decimal::Decimal,
    pub income: rust_decimal::Decimal,
}
