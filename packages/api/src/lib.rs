//! `api` — server-side logic: database access, CSV parsing, and server functions.
//!
//! Only the `server_fns` and `models` modules are public; consumers (the `web`
//! and `ui` crates) should only import models and call the generated server-fn
//! stubs — never touch `db` or `csv` directly.

pub mod models;

/// Pure budget/salary-period date math (no DB; compiles for client and server).
pub mod period;

/// Savings-goal SQL shared with the DB tests (no DB access).
pub mod goals;

/// Spending-pattern aggregation for the home page (no DB).
pub mod insights;

/// Subscription / recurring-charge detection (no DB).
pub mod recurring;

/// Auto-categorization rule matching (no DB; compiles for client and server).
pub mod rules;

/// No-spend streak calculations (no DB).
pub mod streaks;

/// Live Apple Pay purchases (Wallet Shortcut) and their bank confirmation.
pub mod wallet;

#[cfg(feature = "server")]
pub mod config;

#[cfg(feature = "server")]
pub mod db;

#[cfg(feature = "server")]
pub(crate) mod db_rows;

#[cfg(feature = "server")]
pub(crate) mod csv;

/// Auth: OAuth flow, session management, axum middleware.
#[cfg(feature = "server")]
pub mod auth;

#[cfg(feature = "server")]
pub use auth::current_household_id;
/// Convenience re-exports so web can call auth helpers directly.
#[cfg(feature = "server")]
pub use auth::current_user_id;
#[cfg(feature = "server")]
pub use auth::ensure_local_household;

pub mod server_fns;

// Re-export commonly used types and server function stubs at crate root.
pub use models::*;
pub use server_fns::analytics::*;
pub use server_fns::budget_period::*;
pub use server_fns::budgets::*;
pub use server_fns::categories::*;
pub use server_fns::category_purchases::*;
pub use server_fns::checkup::*;
pub use server_fns::dashboard::*;
pub use server_fns::goals::*;
pub use server_fns::groups::*;
pub use server_fns::household::*;
pub use server_fns::links::*;
pub use server_fns::local_mode::*;
pub use server_fns::overview::*;
pub use server_fns::planned::*;
pub use server_fns::recurring::*;
pub use server_fns::rules::*;
pub use server_fns::split::*;
pub use server_fns::streaks::*;
pub use server_fns::theme::*;
pub use server_fns::transactions::*;
pub use server_fns::wallet::*;
