use api::models::{Category, Transaction, TransactionFilter, UpdateTransactionRequest};
use api::{
    classify_transaction, delete_transaction, get_transactions, list_categories, update_transaction,
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use std::collections::BTreeSet;
use ui::{use_lang, ClassifyAction, Icon, PageHeader, Panel, Tone, TransactionList, TxMenuAction};

use crate::Route;
use uuid::Uuid;

#[component]
pub fn Transactions() -> Element {
    let l = use_lang();
    let mut transactions_res =
        use_resource(|| async { get_transactions(TransactionFilter::default()).await });
    let mut categories_res = use_resource(list_categories);
    let mut links_res = use_resource(api::list_transaction_links);
    let mut linking = use_signal(|| None::<Transaction>);
    let mut action_error = use_signal(|| None::<String>);
    let mut search = use_signal(String::new);
    let mut source_filter = use_signal(String::new);
    let mut category_filter = use_signal(String::new);
    let mut date_from = use_signal(String::new);
    let mut date_to = use_signal(String::new);
    let mut splitting = use_signal(|| None::<Transaction>);
    // Filters: who paid ("" = everyone, "none" = unknown, or a user id) and
    // who it was for ("" = everything, "shared", or a user id).
    let mut payer_filter = use_signal(String::new);
    let mut for_filter = use_signal(String::new);
    let members = ui::use_members();

    let categories: Vec<Category> = categories_res().and_then(|r| r.ok()).unwrap_or_default();

    let on_classify = move |(tx, cat): (Transaction, Option<Category>)| async move {
        action_error.set(
            classify_transaction(tx.id, cat.map(|c| c.id))
                .await
                .err()
                .map(|e| e.to_string()),
        );
        transactions_res.restart();
    };

    let on_edit = move |req: UpdateTransactionRequest| async move {
        action_error.set(update_transaction(req).await.err().map(|e| e.to_string()));
        transactions_res.restart();
    };

    let on_delete = move |id: Uuid| async move {
        action_error.set(delete_transaction(id).await.err().map(|e| e.to_string()));
        transactions_res.restart();
        links_res.restart();
    };

    rsx! {
        div {
            class: "view view--wide",
            PageHeader {
                eyebrow: l.t("All money in and out", "Alla pengar in och ut"),
                title: l.t("History", "Historik"),
                subtitle: l.t(
                    "Find purchases and payments, change categories, or use ··· to match a repayment or transfer.",
                    "Hitta köp och inbetalningar, byt kategori eller använd ··· för att matcha en återbetalning eller överföring.",
                ),
                Link { to: Route::Upload {}, class: "btn-ghost tx-head-action",
                    Icon { name: "upload" }
                    {l.t("Add", "Lägg till")}
                }
            }

            if let Some(message) = action_error() {
                p { class: "form-error", role: "alert", "{message}" }
            }
            match transactions_res() {
                None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                Some(Ok(all_txs)) => {
                    let pf = payer_filter();
                    let ff = for_filter();
                    let query = search().trim().to_lowercase();
                    let source = source_filter();
                    let category = category_filter();
                    let start = date_from().parse::<NaiveDate>().ok();
                    let end = date_to().parse::<NaiveDate>().ok();
                    let sources: BTreeSet<_> = all_txs.iter().map(|t| t.source.as_str()).collect();
                    let linked = links_res().and_then(Result::ok);
                    let total_count = all_txs.len();
                    let has_filters = !query.is_empty()
                        || !source.is_empty()
                        || !category.is_empty()
                        || start.is_some()
                        || end.is_some()
                        || !pf.is_empty()
                        || !ff.is_empty();
                    let txs: Vec<Transaction> = all_txs
                        .iter()
                        .filter(|tx| query.is_empty() || tx.description.to_lowercase().contains(&query))
                        .filter(|tx| source.is_empty() || tx.source == source)
                        .filter(|tx| start.is_none_or(|date| tx.date.is_some_and(|d| d >= date)))
                        .filter(|tx| end.is_none_or(|date| tx.date.is_some_and(|d| d <= date)))
                        .filter(|tx| match category.as_str() {
                            "" => true,
                            "none" => tx.category.is_none(),
                            id => tx.category.as_ref().is_some_and(|c| {
                                c.id.to_string() == id || c.parent_id.is_some_and(|p| p.to_string() == id)
                            }),
                        })
                        .filter(|tx| match pf.as_str() {
                            "" => true,
                            "none" => tx.paid_by.is_none(),
                            id => tx.paid_by.map(|u| u.to_string()).as_deref() == Some(id),
                        })
                        .filter(|tx| match ff.as_str() {
                            "" => true,
                            "shared" => tx.for_user.is_none(),
                            id => tx.for_user.map(|u| u.to_string()).as_deref() == Some(id),
                        })
                        .cloned()
                        .collect();
                    let count = txs.len();
                    rsx! {
                        Panel {
                            title: l.t("Purchases and income", "Köp och inbetalningar"),
                            icon: "list",
                            tone: Tone::Ice,
                            class: "panel--flush tx-panel",
                            actions: rsx! {
                                if !members.is_empty() {
                                    select {
                                        class: "input-std input-std--compact tx-filter",
                                        "aria-label": l.t("Paid by", "Betalat av"),
                                        onchange: move |e| payer_filter.set(e.value()),
                                        option { value: "", selected: pf.is_empty(), {l.t("Paid by anyone", "Betalat av alla")} }
                                        for m in members.iter() {
                                            option { value: "{m.id}", selected: pf == m.id.to_string(), "{m.short_name()}" }
                                        }
                                        option { value: "none", selected: pf == "none", {l.t("Unknown", "Okänt")} }
                                    }
                                    select {
                                        class: "input-std input-std--compact tx-filter",
                                        "aria-label": l.t("For whom", "För vem"),
                                        onchange: move |e| for_filter.set(e.value()),
                                        option { value: "", selected: ff.is_empty(), {l.t("For anyone", "För alla")} }
                                        option { value: "shared", selected: ff == "shared", {l.t("Shared", "Gemensamt")} }
                                        for m in members.iter() {
                                            option { value: "{m.id}", selected: ff == m.id.to_string(), {l.s(format!("For {}", m.short_name()), format!("För {}", m.short_name()))} }
                                        }
                                    }
                                }
                                if has_filters {
                                    button {
                                        class: "btn-text",
                                        onclick: move |_| {
                                            search.set(String::new());
                                            source_filter.set(String::new());
                                            category_filter.set(String::new());
                                            date_from.set(String::new());
                                            date_to.set(String::new());
                                            payer_filter.set(String::new());
                                            for_filter.set(String::new());
                                        },
                                        {l.t("Clear filters", "Rensa filter")}
                                    }
                                }
                                span { class: "tx-panel__count",
                                    {if has_filters {
                                        l.s(
                                            format!("{count} of {total_count}"),
                                            format!("{count} av {total_count}"),
                                        )
                                    } else {
                                        l.s(format!("{total_count} in total"), format!("{total_count} totalt"))
                                    }}
                                }
                            },
                            div { class: "history-filters",
                                label { class: "form-field history-filters__search",
                                    span { class: "form-label", {l.t("Search descriptions", "Sök beskrivningar")} }
                                    input {
                                        class: "input-std",
                                        r#type: "search",
                                        value: search(),
                                        oninput: move |e| search.set(e.value()),
                                    }
                                }
                                label { class: "form-field",
                                    span { class: "form-label", {l.t("Source", "Källa")} }
                                    select {
                                        class: "input-std",
                                        value: source,
                                        onchange: move |e| source_filter.set(e.value()),
                                        option { value: "", {l.t("All sources", "Alla källor")} }
                                        for bank in sources {
                                            option { value: bank, {ui::format::source_label(l, bank)} }
                                        }
                                    }
                                }
                                label { class: "form-field",
                                    span { class: "form-label", {l.t("Category", "Kategori")} }
                                    select {
                                        class: "input-std",
                                        value: category,
                                        onchange: move |e| category_filter.set(e.value()),
                                        option { value: "", {l.t("All categories", "Alla kategorier")} }
                                        option { value: "none", {l.t("Unsorted", "Osorterade")} }
                                        for c in &categories {
                                            option { key: "{c.id}", value: "{c.id}", "{c.name}" }
                                        }
                                    }
                                }
                                label { class: "form-field",
                                    span { class: "form-label", {l.t("From date", "Från datum")} }
                                    input {
                                        class: "input-std",
                                        r#type: "date",
                                        value: date_from(),
                                        max: date_to(),
                                        oninput: move |e| date_from.set(e.value()),
                                    }
                                }
                                label { class: "form-field",
                                    span { class: "form-label", {l.t("To date", "Till datum")} }
                                    input {
                                        class: "input-std",
                                        r#type: "date",
                                        value: date_to(),
                                        min: date_from(),
                                        oninput: move |e| date_to.set(e.value()),
                                    }
                                }
                            }
                            TransactionList {
                                transactions: txs,
                                links: linked.as_ref().map(|state| state.links.clone()).unwrap_or_default(),
                                classify_action: Some(ClassifyAction {
                                    categories: categories.clone(),
                                    on_classify: EventHandler::new(on_classify),
                                }),
                                menu_action: Some(TxMenuAction {
                                    on_edit: EventHandler::new(on_edit),
                                    on_delete: EventHandler::new(on_delete),
                                    on_link: Some(EventHandler::new(move |tx: Transaction| linking.set(Some(tx)))),
                                    on_split: Some(EventHandler::new(move |tx: Transaction| splitting.set(Some(tx)))),
                                }),
                            }
                        }
                        if let Some(transaction) = linking() {
                            match links_res() {
                                Some(Ok(state)) => rsx! {
                                    super::transaction_links::TransactionLinkDialog {
                                        transaction,
                                        transactions: all_txs.clone(),
                                        state,
                                        on_change: move |_| links_res.restart(),
                                        on_close: move |_| linking.set(None),
                                    }
                                },
                                Some(Err(e)) => rsx! {
                                    p { class: "form-error", role: "alert", "{e}" }
                                    button { class: "btn-ghost", onclick: move |_| links_res.restart(), {l.t("Retry", "Försök igen")} }
                                },
                                None => rsx! { p { role: "status", {l.t("Loading matches…", "Laddar matchningar…")} } },
                            }
                        }
                    }
                }
            }

            if let Some(tx) = splitting() {
                super::split::SplitDialog {
                    transaction: tx,
                    categories: categories.clone(),
                    on_done: move |_| {
                        splitting.set(None);
                        transactions_res.restart();
                        categories_res.restart();
                    },
                    on_cancel: move |_| splitting.set(None),
                }
            }
        }
    }
}
