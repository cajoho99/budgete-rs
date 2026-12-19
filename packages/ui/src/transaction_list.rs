use api::models::{Transaction, TransactionLink};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::i18n::use_lang;
use crate::transaction_row::{ClassifyAction, TransactionRow, TxMenuAction};

/// A scrollable list of transactions.
#[component]
pub fn TransactionList(
    transactions: Vec<Transaction>,
    /// If provided, each row will show a classification dropdown.
    classify_action: Option<ClassifyAction>,
    /// If provided, each row will show a kebab menu with Edit / Delete actions.
    menu_action: Option<TxMenuAction>,
    #[props(default)] links: Vec<TransactionLink>,
) -> Element {
    let l = use_lang();
    if transactions.is_empty() {
        return rsx! {
            p { class: "tx-empty", {l.t("Nothing here yet.", "Inget här än.")} }
        };
    }

    let linked: HashMap<_, _> = links
        .iter()
        .flat_map(|link| {
            [
                (link.incoming_id, link.is_transfer),
                (link.outgoing_id, link.is_transfer),
            ]
        })
        .collect();
    rsx! {
        div {
            class: "tx-list",

            // Header row — must use the same grid template as TransactionRow
            div {
                class: "tx-list__header",
                span { {l.t("Date", "Datum")} }
                span { {l.t("Description", "Beskrivning")} }
                span { {l.t("Source", "Källa")} }
                span { {l.t("Category", "Kategori")} }
                span { class: "tx-list__header-amount", {l.t("Amount", "Belopp")} }
            }

            for tx in transactions.iter() {
                TransactionRow {
                    key: "{tx.id}",
                    transaction: tx.clone(),
                    classify_action: classify_action.clone(),
                    link_label: linked.get(&tx.id).map(|transfer| {
                        if *transfer { l.t("Transfer", "Överföring") } else { l.t("Repayment", "Återbetalning") }.to_string()
                    }),
                    menu_action: menu_action.clone(),
                }
            }
        }
    }
}
