//! Shared UI components for Budget.
//!
//! All components receive data via props — no server function calls or DB
//! access here. The `web` crate is responsible for fetching data and passing
//! it down.

mod account_owner;
pub use account_owner::AccountOwner;
pub mod budget;
mod bulk_tx_form;
mod bulk_tx_paste;
mod category_badge;
mod category_select;
pub mod format;
mod group_badge;
pub mod i18n;
mod icon;
mod manual_tx_form;
mod members;
mod moon_mood;
mod navbar;
mod page;
mod project_transaction_row;
mod recipient_select;
mod spending_chart;
mod stat_card;
mod transaction_list;
mod transaction_queue_card;
mod transaction_row;

pub use bulk_tx_form::BulkTransactionForm;
pub use bulk_tx_paste::BulkTransactionPaste;
pub use category_badge::{CategoryBadge, UnprocessedBadge};
pub use category_select::CategorySelect;
pub use format::{
    contrast_text, fmt_amount, fmt_date, fmt_date_lang, fmt_kr, fmt_tx_amount, hover_filter,
    tx_amount_color,
};
pub use group_badge::GroupBadge;
pub use i18n::{use_lang, Lang};
pub use icon::Icon;
pub use manual_tx_form::ManualTransactionForm;
pub use members::{initial, member_name, use_members, MembersContext};
pub use moon_mood::{Mood, MoonMood};
pub use navbar::{NavGroup, Navbar};
pub use page::{PageHeader, Panel, Tile, Tone};
pub use project_transaction_row::ProjectTransactionRow;
pub use recipient_select::RecipientSelect;
pub use spending_chart::{SpendingChart, SpendingSeries};
pub use stat_card::StatCard;
pub use transaction_list::TransactionList;
pub use transaction_queue_card::TransactionQueueCard;
pub use transaction_row::{ClassifyAction, TransactionRow, TxMenuAction};
