use api::models::{Category, Transaction, UpdateTransactionRequest};
use dioxus::prelude::*;
use uuid::Uuid;

use crate::category_badge::{CategoryBadge, UnprocessedBadge};
use crate::format::{fmt_date_lang, fmt_tx_amount, tx_amount_color};
use crate::i18n::use_lang;

/// Props for an optional classify / reclassify action rendered inside the row.
/// Pass `None` as the category to remove the classification.
#[derive(Clone, PartialEq)]
pub struct ClassifyAction {
    pub categories: Vec<Category>,
    pub on_classify: EventHandler<(Transaction, Option<Category>)>,
}

/// Props for edit / delete actions available via the kebab menu.
#[derive(Clone, PartialEq)]
pub struct TxMenuAction {
    pub on_edit: EventHandler<UpdateTransactionRequest>,
    pub on_delete: EventHandler<Uuid>,
    /// Opens "Split purchase" for this row, when the view supports it.
    pub on_split: Option<EventHandler<Transaction>>,
    pub on_link: Option<EventHandler<Transaction>>,
}

// ── Edit modal ────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct EditForm {
    date: String,
    description: String,
    amount: String,
    currency: String,
    source: String,
    /// Payer's user id as a string ("" = unknown).
    paid_by: String,
    /// Who it was for, as a user id string ("" = shared).
    for_user: String,
    error: String,
}

impl EditForm {
    fn from_tx(tx: &Transaction) -> Self {
        Self {
            date: tx.date.map(|d| d.to_string()).unwrap_or_default(),
            description: tx.description.clone(),
            amount: tx.amount.to_string(),
            currency: tx.currency.clone(),
            source: tx.source.clone(),
            paid_by: tx.paid_by.map(|u| u.to_string()).unwrap_or_default(),
            for_user: tx.for_user.map(|u| u.to_string()).unwrap_or_default(),
            error: String::new(),
        }
    }
}

#[component]
fn EditModal(
    transaction: Transaction,
    on_save: EventHandler<UpdateTransactionRequest>,
    on_cancel: EventHandler<()>,
) -> Element {
    let mut form = use_signal(|| EditForm::from_tx(&transaction));
    let l = use_lang();
    let members = crate::use_members();
    let original_payer = (transaction.paid_by, transaction.for_user);

    let tx_id = transaction.id;

    rsx! {
        // Backdrop
        div {
            class: "tx-modal-backdrop",
            onclick: move |_| on_cancel.call(()),

            div {
                class: "tx-modal",
                // Stop clicks inside the modal from closing it
                onclick: move |e| e.stop_propagation(),

                h3 { class: "tx-modal__title", {l.t("Edit purchase", "Ändra köp")} }

                div { class: "form-field",
                    label { class: "form-label", {l.t("Date", "Datum")} }
                    input {
                        class: "input-std input-std--full",
                        r#type: "date",
                        value: form.read().date.clone(),
                        oninput: move |e| form.write().date = e.value(),
                    }
                }

                div { class: "form-field",
                    label { class: "form-label", {l.t("Description", "Beskrivning")} }
                    input {
                        class: "input-std input-std--full",
                        r#type: "text",
                        value: form.read().description.clone(),
                        oninput: move |e| form.write().description = e.value(),
                    }
                }

                div { class: "form-row",
                    div { class: "form-field",
                        label { class: "form-label", {l.t("Amount", "Belopp")} }
                        input {
                            class: "input-std",
                            r#type: "text",
                            value: form.read().amount.clone(),
                            oninput: move |e| form.write().amount = e.value(),
                        }
                    }
                    div { class: "form-field",
                        label { class: "form-label", {l.t("Currency", "Valuta")} }
                        input {
                            class: "input-std",
                            r#type: "text",
                            value: form.read().currency.clone(),
                            oninput: move |e| form.write().currency = e.value(),
                        }
                    }
                }

                div { class: "form-field",
                    label { class: "form-label", {l.t("Source", "Källa")} }
                    input {
                        class: "input-std input-std--full",
                        r#type: "text",
                        value: form.read().source.clone(),
                        oninput: move |e| form.write().source = e.value(),
                    }
                }

                if !members.is_empty() {
                    div { class: "form-row form-row--center",
                        div { class: "form-field",
                            label { class: "form-label", {l.t("Paid by", "Betalat av")} }
                            select {
                                class: "input-std",
                                onchange: move |e| form.write().paid_by = e.value(),
                                option { value: "", selected: form.read().paid_by.is_empty(), {l.t("Unknown", "Okänt")} }
                                for m in members.iter() {
                                    option {
                                        value: "{m.id}",
                                        selected: form.read().paid_by == m.id.to_string(),
                                        "{m.short_name()}"
                                    }
                                }
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", {l.t("For whom", "För vem")} }
                            select {
                                class: "input-std",
                                onchange: move |e| form.write().for_user = e.value(),
                                option { value: "", selected: form.read().for_user.is_empty(), {l.t("Shared", "Gemensamt")} }
                                for m in members.iter() {
                                    option {
                                        value: "{m.id}",
                                        selected: form.read().for_user == m.id.to_string(),
                                        "{m.short_name()}"
                                    }
                                }
                            }
                        }
                    }
                }

                if !form.read().error.is_empty() {
                    p { class: "form-error", "{form.read().error}" }
                }

                div { class: "tx-modal__actions",
                    button {
                        class: "btn-ghost",
                        onclick: move |_| on_cancel.call(()),
                        {l.t("Cancel", "Avbryt")}
                    }
                    button {
                        class: "btn-primary",
                        onclick: move |_| {
                            let f = form.read().clone();
                            // Parse amount — accept both comma and dot decimals
                            let amount_str = f.amount.replace(',', ".");
                            match amount_str.parse::<rust_decimal::Decimal>() {
                                Err(_) => form.write().error = l.t("Amount must be a number", "Beloppet måste vara ett tal").to_string(),
                                Ok(amount) => {
                                    let date = if f.date.is_empty() {
                                        None
                                    } else {
                                        match chrono::NaiveDate::parse_from_str(&f.date, "%Y-%m-%d") {
                                            Ok(d) => Some(d),
                                            Err(_) => {
                                                form.write().error = l
                                                    .t("Date must be YYYY-MM-DD", "Datum måste vara ÅÅÅÅ-MM-DD")
                                                    .to_string();
                                                return;
                                            }
                                        }
                                    };
                                    on_save.call(UpdateTransactionRequest {
                                        id: tx_id,
                                        date,
                                        description: Some(f.description),
                                        amount: Some(amount),
                                        currency: Some(f.currency),
                                        source: Some(f.source),
                                        payer: {
                                            let paid_by = uuid::Uuid::parse_str(&f.paid_by).ok();
                                            let for_user = uuid::Uuid::parse_str(&f.for_user).ok();
                                            ((paid_by, for_user) != original_payer)
                                                .then_some(api::models::PayerUpdate { paid_by, for_user })
                                        },
                                    });
                                }
                            }
                        },
                        {l.t("Save", "Spara")}
                    }
                }
            }
        }
    }
}

// ── TransactionRow ────────────────────────────────────────────────────────────

/// A single transaction row.
#[component]
pub fn TransactionRow(
    transaction: Transaction,
    classify_action: Option<ClassifyAction>,
    menu_action: Option<TxMenuAction>,
    link_label: Option<String>,
) -> Element {
    let amount = transaction.amount;
    let amount_color = tx_amount_color(amount);
    let amount_str = fmt_tx_amount(amount, &transaction.currency);

    let l = use_lang();
    let date_str = fmt_date_lang(transaction.date, l);

    let cat = transaction.category.clone();

    // Kebab menu open state
    let mut menu_open = use_signal(|| false);
    // Edit modal open state
    let mut editing = use_signal(|| false);

    rsx! {
        div {
            class: "tx-row",

            // Date
            span { class: "tx-row__date", "{date_str}" }

            // Description
            span { class: "tx-row__desc",
                "{transaction.description}"
                if let Some(label) = link_label {
                    span { class: "tx-row__part", "{label}" }
                }
                if transaction.split_of.is_some() {
                    span { class: "tx-row__part", {l.t("part", "del")} }
                }
                if let Some(name) = transaction.for_user_name.as_deref().and_then(|n| n.split_whitespace().next()) {
                    span { class: "tx-row__private", {l.s(format!("for {name}"), format!("för {name}"))} }
                }
            }

            // Source badge
            span { class: "tx-row__who",
                if let Some(name) = transaction.paid_by_name.as_deref().and_then(|n| n.split_whitespace().next()) {
                    span { class: "tx-row__payer", title: "{name}", "{crate::initial(name)}" }
                }
                span { class: if transaction.source == api::wallet::WALLET_SOURCE { "tx-row__source tx-row__source--live" } else { "tx-row__source" },
                title: if transaction.source == api::wallet::WALLET_SOURCE { l.t("Added live with Apple Pay – confirmed when the bank file is uploaded", "Tillagd direkt med Apple Pay – bekräftas när bankfilen laddas upp") } else { "" },
                {if transaction.source == api::wallet::WALLET_SOURCE { "Apple Pay".to_string() } else { crate::format::source_label(l, &transaction.source) }}
            }
            }

            // Category badge / classify dropdown
            if let Some(ref action) = classify_action {
                select {
                    class: "tx-row__classify",
                    "aria-label": l.t("Category", "Kategori"),
                    onchange: {
                        let tx = transaction.clone();
                        let cats = action.categories.clone();
                        let handler = action.on_classify;
                        move |evt: Event<FormData>| {
                            let val = evt.value();
                            if val.is_empty() {
                                handler.call((tx.clone(), None));
                            } else if let Some(cat) =
                                cats.iter().find(|c| c.id.to_string() == val)
                            {
                                handler.call((tx.clone(), Some(cat.clone())));
                            }
                        }
                    },
                    option { value: "", selected: cat.is_none(), {l.t("— not sorted —", "— ej sorterad —")} }
                    for c in action.categories.iter() {
                        option {
                            value: "{c.id}",
                            selected: cat.as_ref().map(|x| x.id) == Some(c.id),
                            "{c.name}"
                        }
                    }
                }
            } else {
                if let Some(c) = cat {
                    CategoryBadge { category: c }
                } else {
                    UnprocessedBadge {}
                }
            }

            // Amount + optional kebab menu
            div { class: "tx-row__amount-cell",
                span {
                    class: "tx-row__amount",
                    style: "color: {amount_color};",
                    "{amount_str}"
                }

                if let Some(ref action) = menu_action {
                    div { class: "tx-kebab",
                        button {
                            class: "tx-kebab__btn",
                            r#type: "button",
                            title: l.t("More actions", "Fler åtgärder"),
                            "aria-label": l.t("More actions", "Fler åtgärder"),
                            onclick: move |e| {
                                e.stop_propagation();
                                let was_open = *menu_open.read();
                                *menu_open.write() = !was_open;
                            },
                            "\u{22EF}"
                        }

                        if *menu_open.read() {
                            // Click-outside layer
                            div {
                                class: "tx-kebab__backdrop",
                                onclick: move |_| *menu_open.write() = false,
                            }
                            div { class: "tx-kebab__menu",
                                button {
                                    class: "tx-kebab__item",
                                    r#type: "button",
                                    onclick: {
                                        move |_| {
                                            *menu_open.write() = false;
                                            *editing.write() = true;
                                        }
                                    },
                                    {l.t("Edit", "Redigera")}
                                }
                                if let (Some(split), None) = (action.on_split, transaction.split_of) {
                                    button {
                                        class: "tx-kebab__item",
                                        r#type: "button",
                                        onclick: {
                                            let tx = transaction.clone();
                                            move |_| {
                                                *menu_open.write() = false;
                                                split.call(tx.clone());
                                            }
                                        },
                                        {l.t("Split purchase", "Dela upp köp")}
                                    }
                                }
                                if let Some(link) = action.on_link.filter(|_| !transaction.amount.is_zero()) {
                                    button {
                                        class: "tx-kebab__item",
                                        r#type: "button",
                                        onclick: {
                                            let tx = transaction.clone();
                                            move |_| {
                                                *menu_open.write() = false;
                                                link.call(tx.clone());
                                            }
                                        },
                                        {l.t("Match transaction", "Matcha transaktion")}
                                    }
                                }
                                button {
                                    class: if transaction.split_of.is_some() { "tx-kebab__item" } else { "tx-kebab__item tx-kebab__item--danger" },
                                    r#type: "button",
                                    onclick: {
                                        let tx_id = transaction.id;
                                        let handler = action.on_delete;
                                        move |_| {
                                            *menu_open.write() = false;
                                            handler.call(tx_id);
                                        }
                                    },
                                    if transaction.split_of.is_some() {
                                        {l.t("Undo split", "Ångra uppdelning")}
                                    } else {
                                        {l.t("Delete", "Ta bort")}
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Edit modal (rendered outside the grid cell so it overlays everything)
            if *editing.read() {
                if let Some(ref action) = menu_action {
                    EditModal {
                        transaction: transaction.clone(),
                        on_save: {
                            let handler = action.on_edit;
                            move |req| {
                                *editing.write() = false;
                                handler.call(req);
                            }
                        },
                        on_cancel: move |_| *editing.write() = false,
                    }
                }
            }
        }
    }
}
