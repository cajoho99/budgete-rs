//! Household members, shared through context so any component can show who
//! paid or offer a "paid by" choice without fetching them again.

use api::models::HouseholdMember;
use dioxus::prelude::*;

/// Context value provided by the app shell.
pub type MembersContext = Signal<Vec<HouseholdMember>>;

/// The household's members (empty until loaded, or outside the app shell).
pub fn use_members() -> Vec<HouseholdMember> {
    try_use_context::<MembersContext>()
        .map(|s| s())
        .unwrap_or_default()
}

/// Short name of the member with `id`, if known.
pub fn member_name(members: &[HouseholdMember], id: Option<uuid::Uuid>) -> Option<String> {
    let id = id?;
    members.iter().find(|m| m.id == id).map(|m| m.short_name())
}

/// One-letter avatar text for a name.
pub fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_string())
}
