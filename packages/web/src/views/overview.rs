//! The Overview page (home): a decluttered dashboard laid out like a weekly
//! household briefing — budget status, quick actions, overview/savings,
//! calendar and repeated spending.

use api::get_budget_overview;
use api::models::BudgetOverview;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{use_lang, Icon, PageHeader};

use crate::Route;

#[component]
pub fn Overview() -> Element {
    let l = use_lang();
    let overview = use_server_future(move || get_budget_overview(0))?;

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
    let has_budget = overview.envelopes.iter().any(|e| e.budget.is_some());
    let insights = overview.insights.clone();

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

            if has_budget {
                super::budget::BudgetHero { overview: overview.clone() }
            }

            div { class: "overview-quick-row",
                super::checkup::CheckupNudge {}
                super::upcoming::UpcomingPaymentsPanel {}
            }

            div { class: "overview-main-grid",
                super::budget::BudgetOverviewPanel { envelopes: overview.envelopes.clone() }
                super::insights::WaysToSavePanel { overview: overview.clone() }
            }

            div { class: "overview-bottom-grid",
                super::calendar::PurchaseCalendar {
                    period_start: insights.period_start,
                    period_end: insights.period_end,
                    today: overview.today,
                    days: insights.calendar.clone(),
                }
                super::insights::RepeatedSpendsPanel {
                    repeated: insights.repeated_spends.clone(),
                    lookback_start: insights.lookback_start,
                    lookback_periods: insights.lookback_periods,
                }
            }

            if !insights.common_spends.is_empty() {
                details { class: "home-more",
                    summary { class: "home-more__summary",
                        span { class: "home-more__title",
                            Icon { name: "tag" }
                            {l.t("More: common places", "Mer: vanligaste ställen")}
                        }
                        span { class: "home-more__hint",
                            {l.t(
                                "Where the most money went this period",
                                "Där mest pengar gick den här perioden",
                            )}
                        }
                        span { class: "home-more__chevron", Icon { name: "chevron-right" } }
                    }
                    div { class: "home-more__body",
                        super::insights::CommonSpendsPanel { spends: insights.common_spends.clone() }
                    }
                }
            }

            div { class: "home-goals-grid",
                super::goals::GoalsSummary {}
                super::streaks::StreaksSummary {}
            }
        }
    }
}
