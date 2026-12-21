//! The Overview page (home): a decluttered dashboard with the budget in brief,
//! upcoming payments, spending patterns, checkup shortcut and goals.

use api::get_budget_overview;
use api::models::BudgetOverview;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{use_lang, Icon, PageHeader};

use crate::Route;

#[component]
pub fn Overview() -> Element {
    let l = use_lang();
    let overview = use_server_future(get_budget_overview)?;

    match overview() {
        None => rsx! {
            div { class: "view overview-view",
                PageHeader {
                    title: l.t("Overview", "Översikt"),
                    subtitle: l.t("Loading…", "Laddar…"),
                }
            }
        },
        Some(Err(e)) => rsx! {
            div { class: "view overview-view",
                PageHeader { title: l.t("Overview", "Översikt") }
                p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
            }
        },
        Some(Ok(overview)) => rsx! { OverviewContent { overview } },
    }
}

#[component]
fn OverviewContent(overview: BudgetOverview) -> Element {
    let l = use_lang();
    let period = super::budget::period_label(l, overview.period_start, overview.period_end);

    rsx! {
        div { class: "view overview-view",
            PageHeader {
                eyebrow: period,
                title: l.t("Overview", "Översikt"),
                subtitle: l.t(
                    "A quick look at the economy right now, what's coming up and how the week is going.",
                    "En snabb titt på ekonomin just nu, vad som är på gång och hur veckan går.",
                ),
                Link { to: Route::Budget {}, class: "btn-ghost btn-ghost--sm",
                    Icon { name: "wallet" }
                    {l.t("Open budget", "Öppna budgeten")}
                }
            }

            if overview.unsorted_count > 0 {
                super::budget::UnsortedNudge { count: overview.unsorted_count }
            }
            if overview.outlay_balance.abs() >= Decimal::ONE {
                super::budget::OutlayCard { balance: overview.outlay_balance }
            }

            super::budget::BudgetOverviewPanel { envelopes: overview.envelopes.clone() }
            super::checkup::CheckupNudge {}
            super::upcoming::UpcomingPaymentsPanel {}
            super::insights::SpendingInsightsSection { overview: overview.clone() }
            div { class: "home-goals-grid",
                super::goals::GoalsSummary {}
                super::streaks::StreaksSummary {}
            }
        }
    }
}
