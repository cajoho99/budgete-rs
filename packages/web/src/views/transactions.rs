use api::models::{Category, Transaction, TransactionFilter, UpdateTransactionRequest};
use api::{
    classify_transaction, delete_transaction, get_transactions, list_categories, update_transaction,
};
use dioxus::prelude::*;
use ui::{use_lang, ClassifyAction, Icon, PageHeader, Panel, Tone, TransactionList, TxMenuAction};

use crate::Route;
use uuid::Uuid;

#[component]
pub fn Transactions() -> Element {
    let l = use_lang();
    let mut transactions_res =
        use_resource(|| async { get_transactions(TransactionFilter::default()).await });
    let mut categories_res = use_resource(list_categories);
    let mut splitting = use_signal(|| None::<Transaction>);
    // Filters: who paid ("" = everyone, "none" = unknown, or a user id) and
    // shared/personal ("" = both, "shared", "personal").
    let mut payer_filter = use_signal(String::new);
    let mut shared_filter = use_signal(String::new);
    let members = ui::use_members();

    let categories: Vec<Category> = categories_res().and_then(|r| r.ok()).unwrap_or_default();

    let on_classify = move |(tx, cat): (Transaction, Option<Category>)| async move {
        let _ = classify_transaction(tx.id, cat.map(|c| c.id)).await;
        transactions_res.restart();
    };

    let on_edit = move |req: UpdateTransactionRequest| async move {
        let _ = update_transaction(req).await;
        transactions_res.restart();
    };

    let on_delete = move |id: Uuid| async move {
        let _ = delete_transaction(id).await;
        transactions_res.restart();
    };

    rsx! {
        div {
            class: "view view--wide",
            PageHeader {
                eyebrow: l.t("All money in and out", "Alla pengar in och ut"),
                title: l.t("History", "Historik"),
                subtitle: l.t(
                    "Every purchase and payment, newest first. Change the category right in the list, or use ··· to edit or remove.",
                    "Alla köp och inbetalningar, nyast först. Byt kategori direkt i listan, eller använd ··· för att ändra eller ta bort.",
                ),
                Link { to: Route::Upload {}, class: "btn-ghost tx-head-action",
                    Icon { name: "upload" }
                    {l.t("Add", "Lägg till")}
                }
            }

            match transactions_res() {
                None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                Some(Ok(all_txs)) => {
                    let pf = payer_filter();
                    let sf = shared_filter();
                    let txs: Vec<Transaction> = all_txs
                        .into_iter()
                        .filter(|tx| !tx.is_pending)
                        .filter(|tx| match pf.as_str() {
                            "" => true,
                            "none" => tx.paid_by.is_none(),
                            id => tx.paid_by.map(|u| u.to_string()).as_deref() == Some(id),
                        })
                        .filter(|tx| match sf.as_str() {
                            "shared" => tx.shared,
                            "personal" => !tx.shared,
                            _ => true,
                        })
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
                                        option { value: "", selected: pf.is_empty(), {l.t("Everyone", "Alla")} }
                                        for m in members.iter() {
                                            option { value: "{m.id}", selected: pf == m.id.to_string(), "{m.short_name()}" }
                                        }
                                        option { value: "none", selected: pf == "none", {l.t("Unknown", "Okänt")} }
                                    }
                                    select {
                                        class: "input-std input-std--compact tx-filter",
                                        "aria-label": l.t("Shared or personal", "Gemensamt eller privat"),
                                        onchange: move |e| shared_filter.set(e.value()),
                                        option { value: "", selected: sf.is_empty(), {l.t("Shared & personal", "Gemensamt & privat")} }
                                        option { value: "shared", selected: sf == "shared", {l.t("Shared", "Gemensamt")} }
                                        option { value: "personal", selected: sf == "personal", {l.t("Personal", "Privat")} }
                                    }
                                }
                                span { class: "tx-panel__count",
                                    {l.s(format!("{count} in total"), format!("{count} totalt"))}
                                }
                            },
                            TransactionList {
                                transactions: txs,
                                classify_action: Some(ClassifyAction {
                                    categories: categories.clone(),
                                    on_classify: EventHandler::new(on_classify),
                                }),
                                menu_action: Some(TxMenuAction {
                                    on_edit: EventHandler::new(on_edit),
                                    on_delete: EventHandler::new(on_delete),
                                    on_split: Some(EventHandler::new(move |tx: Transaction| splitting.set(Some(tx)))),
                                }),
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
