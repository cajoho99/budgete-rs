use api::{link_transactions, unlink_transaction, Transaction, TransactionLink, TransactionLinks};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use std::collections::{HashMap, HashSet};
use ui::{fmt_tx_amount, use_lang};
use uuid::Uuid;

#[component]
pub fn TransactionLinkDialog(
    transaction: Transaction,
    transactions: Vec<Transaction>,
    state: TransactionLinks,
    on_change: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let mut selected = use_signal(|| None::<Uuid>);
    let mut transfer = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let id = transaction.id;
    let incoming = transaction.amount > Decimal::ZERO;
    let by_id: HashMap<_, _> = transactions.iter().map(|t| (t.id, t)).collect();
    let is_outlay = |t: &Transaction| {
        t.category
            .as_ref()
            .is_some_and(|c| state.outlay_categories.contains(&c.id))
    };
    let mut used = HashSet::new();
    let mut transfers = HashSet::new();
    let mut repaid = HashMap::<Uuid, Decimal>::new();
    let mut current = Vec::new();
    for link in &state.links {
        used.insert(link.incoming_id);
        if link.is_transfer {
            transfers.insert(link.outgoing_id);
        } else if let Some(payment) = by_id.get(&link.incoming_id) {
            *repaid.entry(link.outgoing_id).or_default() += payment.amount;
        }
        if link.incoming_id == id || link.outgoing_id == id {
            current.push(*link);
        }
    }

    let split_parents: HashSet<_> = transactions.iter().filter_map(|t| t.split_of).collect();
    let is_transfer = transfer();
    let candidates: Vec<_> = transactions
        .iter()
        .filter(|t| t.currency == transaction.currency && !t.is_pending)
        .filter(|t| {
            let (credit, debit) = if incoming {
                (&transaction, *t)
            } else {
                (*t, &transaction)
            };
            if credit.amount <= Decimal::ZERO
                || debit.amount >= Decimal::ZERO
                || split_parents.contains(&credit.id)
                || split_parents.contains(&debit.id)
                || used.contains(&credit.id)
                || transfers.contains(&debit.id)
            {
                return false;
            }
            let paid = repaid.get(&debit.id).copied().unwrap_or_default();
            if is_transfer {
                !is_outlay(debit) && paid.is_zero() && credit.amount == -debit.amount
            } else {
                is_outlay(debit) && credit.amount <= -debit.amount - paid
            }
        })
        .collect();
    let choice = selected().filter(|id| candidates.iter().any(|t| t.id == *id));
    let balance = (!incoming && is_outlay(&transaction)).then(|| {
        fmt_tx_amount(
            -transaction.amount - repaid.get(&id).copied().unwrap_or_default(),
            &transaction.currency,
        )
    });
    let label = |t: &Transaction| {
        format!(
            "{} · {} · {} · {}",
            ui::format::fmt_date_lang(t.date, l),
            t.description,
            fmt_tx_amount(t.amount, &t.currency),
            ui::format::source_label(l, &t.source),
        )
    };
    let heading = label(&transaction);
    let can_link = !used.contains(&id) && !transfers.contains(&id);

    rsx! {
        div { class: "tx-modal-backdrop", onclick: move |_| { if !busy() { on_close.call(()); } },
            div {
                class: "tx-modal split-dialog",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "transaction-link-title",
                onclick: move |e| e.stop_propagation(),
                h2 { class: "tx-modal__title", id: "transaction-link-title",
                    {l.t("Match transaction", "Matcha transaktion")}
                }
                p { class: "split-dialog__what", "{heading}" }
                if let Some(left) = balance {
                    p { class: "split-dialog__left",
                        {l.s(format!("Remaining to repay: {left}"), format!("Kvar att betala tillbaka: {left}"))}
                    }
                }
                if !current.is_empty() {
                    ul { class: "tx-links",
                        for link in current {
                            li { key: "{link.incoming_id}",
                                div {
                                    strong {
                                        {if link.is_transfer { l.t("Internal transfer", "Intern överföring") } else { l.t("Repayment", "Återbetalning") }}
                                    }
                                    if let Some(other) = by_id.get(&if incoming { link.outgoing_id } else { link.incoming_id }) {
                                        span { {label(other)} }
                                    }
                                }
                                button {
                                    class: "btn-text",
                                    disabled: busy(),
                                    onclick: move |_| async move {
                                        busy.set(true);
                                        error.set(None);
                                        match unlink_transaction(link.incoming_id).await {
                                            Ok(()) => { selected.set(None); on_change.call(()); }
                                            Err(e) => error.set(Some(e.to_string())),
                                        }
                                        busy.set(false);
                                    },
                                    {l.t("Unlink", "Ta bort koppling")}
                                }
                            }
                        }
                    }
                }
                if can_link {
                    div { class: "form-field",
                        label { class: "form-label", r#for: "transaction-link-type", {l.t("Match type", "Typ av matchning")} }
                        select {
                            class: "input-std",
                            id: "transaction-link-type",
                            value: if is_transfer { "transfer" } else { "repayment" },
                            disabled: busy(),
                            onchange: move |e| { transfer.set(e.value() == "transfer"); selected.set(None); },
                            option { value: "repayment", {l.t("Repayment for an outlay", "Återbetalning för utlägg")} }
                            option { value: "transfer", {l.t("Transfer between my accounts", "Överföring mellan egna konton")} }
                        }
                    }
                    div { class: "form-field",
                        label { class: "form-label", r#for: "transaction-link-other", {l.t("Matching transaction", "Matchande transaktion")} }
                        select {
                            class: "input-std",
                            id: "transaction-link-other",
                            value: choice.map(|id| id.to_string()).unwrap_or_default(),
                            disabled: busy() || candidates.is_empty(),
                            onchange: move |e| selected.set(Uuid::parse_str(&e.value()).ok()),
                            option { value: "", {l.t("Choose a transaction", "Välj en transaktion")} }
                            for t in candidates.iter() {
                                option { key: "{t.id}", value: "{t.id}", {label(t)} }
                            }
                        }
                    }
                    if is_transfer && !candidates.is_empty() {
                        p { class: "field-hint",
                            {l.t(
                                "For savings goals, categorize the outgoing side under the linked savings category.",
                                "För sparmål, sortera den utgående överföringen i den kopplade sparkategorin.",
                            )}
                        }
                    }
                    if candidates.is_empty() {
                        p { class: "field-hint",
                            {if is_transfer {
                                l.t("A transfer needs two booked transactions with equal and opposite amounts in the same currency.", "En överföring kräver två bokförda transaktioner med lika stora, motsatta belopp i samma valuta.")
                            } else {
                                l.t("A repayment needs a booked outlay with enough left to repay.", "En återbetalning kräver ett bokfört utlägg med tillräckligt belopp kvar att återbetala.")
                            }}
                        }
                    }
                }
                if let Some(message) = error() {
                    p { class: "form-error", role: "alert", "{message}" }
                }
                div { class: "tx-modal__actions",
                    button { class: "btn-ghost", disabled: busy(), onclick: move |_| on_close.call(()), {l.t("Close", "Stäng")} }
                    if let Some(other) = choice {
                        button {
                            class: "btn-primary",
                            disabled: busy(),
                            onclick: move |_| async move {
                                busy.set(true);
                                error.set(None);
                                let (incoming_id, outgoing_id) = if incoming { (id, other) } else { (other, id) };
                                match link_transactions(TransactionLink { incoming_id, outgoing_id, is_transfer }).await {
                                    Ok(()) => { selected.set(None); on_change.call(()); }
                                    Err(e) => error.set(Some(e.to_string())),
                                }
                                busy.set(false);
                            },
                            {l.t("Match", "Matcha")}
                        }
                    }
                }
            }
        }
    }
}
