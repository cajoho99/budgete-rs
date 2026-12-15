use api::models::CreateTransactionRequest;
use dioxus::prelude::*;
use rust_decimal::Decimal;

use crate::i18n::use_lang;
use crate::Icon;

/// Form for entering a single transaction manually.
///
/// Submits a `CreateTransactionRequest` so the caller can persist it. The
/// transaction always enters the unprocessed queue; there is no category
/// selector.
#[component]
pub fn ManualTransactionForm(
    on_submit: EventHandler<CreateTransactionRequest>,
    loading: bool,
) -> Element {
    #[derive(Clone)]
    struct FormState {
        date: String,
        description: String,
        amount: String,
        currency: String,
        source: String,
    }

    let initial = FormState {
        date: String::new(),
        description: String::new(),
        amount: String::new(),
        currency: "SEK".to_string(),
        source: "manual".to_string(),
    };

    let l = use_lang();
    let mut state = use_signal(|| initial.clone());
    let mut error: Signal<Option<String>> = use_signal(|| None);
    // Who paid: `None` until changed = whoever enters it.
    let members = crate::use_members();
    let mut paid_by: Signal<Option<uuid::Uuid>> = use_signal(|| None);
    let chosen_payer = paid_by().or_else(|| members.iter().find(|m| m.is_me).map(|m| m.id));

    let submit = move |_| {
        error.set(None);

        let parsed_amount = match state().amount.replace(',', ".").parse::<Decimal>() {
            Ok(v) if !v.is_zero() => v,
            Ok(_) => {
                error.set(Some(
                    l.t("Amount cannot be zero", "Beloppet får inte vara noll")
                        .to_string(),
                ));
                return;
            }
            Err(_) => {
                error.set(Some(l.t("Invalid amount", "Ogiltigt belopp").to_string()));
                return;
            }
        };

        let date = if state().date.trim().is_empty() {
            None
        } else {
            match chrono::NaiveDate::parse_from_str(state().date.trim(), "%Y-%m-%d") {
                Ok(d) => Some(d),
                Err(_) => {
                    error.set(Some(
                        l.t(
                            "Invalid date format. Use YYYY-MM-DD",
                            "Ogiltigt datum. Använd ÅÅÅÅ-MM-DD",
                        )
                        .to_string(),
                    ));
                    return;
                }
            }
        };

        let description = state().description.trim().to_string();
        if description.is_empty() {
            error.set(Some(
                l.t(
                    "Description cannot be empty",
                    "Beskrivningen får inte vara tom",
                )
                .to_string(),
            ));
            return;
        }

        let source = state().source.trim().to_string();
        if source.is_empty() {
            error.set(Some(
                l.t("Source cannot be empty", "Källan får inte vara tom")
                    .to_string(),
            ));
            return;
        }

        let currency = state().currency.trim().to_ascii_uppercase().to_string();
        if currency.is_empty() {
            error.set(Some(
                l.t("Currency cannot be empty", "Valutan får inte vara tom")
                    .to_string(),
            ));
            return;
        }

        on_submit.call(CreateTransactionRequest {
            date,
            description,
            amount: parsed_amount,
            currency,
            source,
            paid_by: paid_by(),
        });

        // Reset after successful submit.
        state.set(FormState {
            date: String::new(),
            description: String::new(),
            amount: String::new(),
            currency: "SEK".to_string(),
            source: "manual".to_string(),
        });
    };

    rsx! {
        div {
            class: "manual-form",
            div {
                class: "form-field",
                label { class: "form-label", {l.t("Date", "Datum")} }
                input {
                    r#type: "date",
                    class: "input-std input-std--full",
                    disabled: loading,
                    value: state().date,
                    oninput: move |e| { state.write().date = e.value(); },
                }
                p { class: "field-hint", {l.t("Leave empty if the purchase hasn't gone through yet.", "Lämna tomt om köpet inte har dragits än.")} }
            }
            div {
                class: "form-field",
                label { class: "form-label", {l.t("Description", "Beskrivning")} }
                input {
                    r#type: "text",
                    class: "input-std input-std--full",
                    disabled: loading,
                    value: state().description,
                    placeholder: l.t("e.g. Grocery store", "t.ex. Matbutik"),
                    oninput: move |e| { state.write().description = e.value(); },
                }
            }
            div {
                class: "form-field",
                label { class: "form-label", {l.t("Amount", "Belopp")} }
                input {
                    r#type: "text",
                    inputmode: "decimal",
                    class: "input-std input-std--full",
                    disabled: loading,
                    value: state().amount,
                    placeholder: l.t("e.g. -123.45", "t.ex. -123,45"),
                    oninput: move |e| { state.write().amount = e.value(); },
                }
                p { class: "field-hint", {l.t("Negative for expenses, positive for income.", "Negativt för utgifter, positivt för inkomster.")} }
            }
            div {
                class: "form-row",
                div {
                    class: "form-field",
                    style: "flex: 1;",
                    label { class: "form-label", {l.t("Currency", "Valuta")} }
                    input {
                        r#type: "text",
                        class: "input-std input-std--full",
                        disabled: loading,
                        value: state().currency,
                        oninput: move |e| { state.write().currency = e.value().to_ascii_uppercase(); },
                    }
                }
                div {
                    class: "form-field",
                    style: "flex: 1;",
                    label { class: "form-label", {l.t("Source", "Källa")} }
                    input {
                        r#type: "text",
                        class: "input-std input-std--full",
                        disabled: loading,
                        value: state().source,
                        oninput: move |e| { state.write().source = e.value(); },
                    }
                }
            }
            if members.len() > 1 {
                div { class: "form-field",
                    label { class: "form-label", {l.t("Paid by", "Betalat av")} }
                    select {
                        class: "input-std input-std--full",
                        disabled: loading,
                        onchange: move |e| paid_by.set(uuid::Uuid::parse_str(&e.value()).ok()),
                        for m in members.iter() {
                            option { value: "{m.id}", selected: chosen_payer == Some(m.id), "{m.short_name()}" }
                        }
                    }
                }
            }
            if let Some(err) = error() {
                p { class: "form-error", "{err}" }
            }
            button {
                class: "btn-primary",
                disabled: loading,
                onclick: submit,
                Icon { name: "plus" }
                {l.t("Add purchase", "Lägg till köp")}
            }
        }
    }
}
