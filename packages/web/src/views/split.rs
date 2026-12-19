//! "Dela upp köp": split a purchase into parts, either money laid out for
//! others (Utlägg) or several categories (one big receipt, many things).

use api::models::{Category, SplitPart, Transaction};
use api::{ensure_outlay_category, split_transaction};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_tx_amount, use_lang, Icon};
use uuid::Uuid;

use super::budget::parse_amount;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Others,
    Categories,
}

/// Split a bill in proportion to the seats covered by the household.
fn equal_share(total: Decimal, people: u32, household: u32) -> (Decimal, Decimal) {
    if people <= household {
        return (total, Decimal::ZERO);
    }
    let own = (total * Decimal::from(household) / Decimal::from(people)).round_dp(2);
    (own, total - own)
}

#[component]
pub fn SplitDialog(
    transaction: Transaction,
    categories: Vec<Category>,
    on_done: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let l = use_lang();
    let total = transaction.amount.abs();
    let mut mode = use_signal(|| Mode::Others);
    let mut people = use_signal(|| "2".to_string());
    let mut household = use_signal(|| "1".to_string());
    let mut own_input = use_signal(String::new);
    let mut back = use_signal(String::new);
    let mut rows: Signal<Vec<(Option<Uuid>, String)>> = use_signal(|| vec![(None, String::new())]);
    let mut error = use_signal(|| None::<String>);
    let mut saving = use_signal(|| false);

    // ── Pay for others ──────────────────────────────────────────────────
    let n: u32 = people().trim().parse().unwrap_or(0);
    let seats: u32 = household().trim().parse().unwrap_or(0);
    let own_text = own_input();
    let back_text = back();
    let shares = if !back_text.trim().is_empty() {
        parse_amount(&back_text).map(|amount| (total - amount, amount))
    } else if !own_text.trim().is_empty() {
        parse_amount(&own_text).map(|amount| (amount, total - amount))
    } else {
        (seats > 0 && seats < n).then(|| equal_share(total, n, seats))
    };
    let (own, outlay) = shares.unwrap_or_default();

    // ── Several categories ──────────────────────────────────────────────
    let split_sum: Decimal = rows
        .read()
        .iter()
        .filter_map(|(_, a)| parse_amount(a))
        .sum();
    let remaining = total - split_sum;
    let format_amount = |amount: Decimal| fmt_tx_amount(amount, &transaction.currency);
    let total_label = format_amount(total);
    let own_label = format_amount(own);
    let outlay_label = format_amount(outlay);
    let remaining_label = format_amount(remaining);

    // Choices: subcategories grouped under their parent; parents without
    // subcategories are choosable themselves. Utlägg has its own tab.
    let parents: Vec<Category> = categories
        .iter()
        .filter(|c| c.parent_id.is_none() && !(c.ignored && c.name == "Utlägg"))
        .cloned()
        .collect();

    let save = move |_| {
        let id = transaction.id;
        let current_mode = mode();
        let parts_by_cat: Result<Vec<SplitPart>, String> = if current_mode == Mode::Categories {
            rows.read()
                .iter()
                .filter(|(c, a)| c.is_some() || !a.trim().is_empty())
                .map(|(c, a)| match (c, parse_amount(a)) {
                    (Some(cat), Some(amount)) if amount > Decimal::ZERO => Ok(SplitPart {
                        category_id: *cat,
                        amount,
                    }),
                    (None, _) => Err(l
                        .t(
                            "Choose a category on every row.",
                            "Välj en kategori på varje rad.",
                        )
                        .to_string()),
                    _ => Err(l
                        .t(
                            "Write an amount on every row.",
                            "Skriv ett belopp på varje rad.",
                        )
                        .to_string()),
                })
                .collect()
        } else {
            Ok(Vec::new())
        };
        spawn(async move {
            error.set(None);
            let parts = match current_mode {
                Mode::Others => {
                    if shares.is_none()
                        || outlay <= Decimal::ZERO
                        || outlay >= total
                        || outlay != outlay.round_dp(2)
                    {
                        error.set(Some(
                            l.t(
                                "Enter valid shares or an amount for others between zero and the purchase total, with at most two decimals.",
                                "Ange giltiga andelar eller ett belopp för andra mellan noll och hela köpet, med högst två decimaler.",
                            )
                            .to_string(),
                        ));
                        return;
                    }
                    saving.set(true);
                    match ensure_outlay_category(l.is_sv()).await {
                        Ok(cat) => vec![SplitPart {
                            category_id: cat.id,
                            amount: outlay,
                        }],
                        Err(e) => {
                            error.set(Some(e.to_string()));
                            saving.set(false);
                            return;
                        }
                    }
                }
                Mode::Categories => match parts_by_cat {
                    Ok(p) if p.is_empty() => {
                        error.set(Some(
                            l.t("Add at least one row.", "Lägg till minst en rad.")
                                .to_string(),
                        ));
                        return;
                    }
                    Ok(p) => p,
                    Err(msg) => {
                        error.set(Some(msg));
                        return;
                    }
                },
            };
            saving.set(true);
            match split_transaction(id, parts).await {
                Ok(()) => on_done.call(()),
                Err(e) => error.set(Some(e.to_string())),
            }
            saving.set(false);
        });
    };

    rsx! {
        div {
            class: "tx-modal-backdrop",
            onclick: move |_| on_cancel.call(()),
            div {
                class: "tx-modal split-dialog",
                role: "dialog",
                "aria-modal": "true",
                onclick: move |e| e.stop_propagation(),

                h2 { class: "tx-modal__title", {l.t("Split purchase", "Dela upp köp")} }
                p { class: "split-dialog__what",
                    strong { "{transaction.description}" }
                    " · "
                    "{total_label}"
                }

                div { class: "split-dialog__tabs", role: "tablist",
                    button {
                        class: if mode() == Mode::Others { "split-dialog__tab split-dialog__tab--active" } else { "split-dialog__tab" },
                        role: "tab",
                        onclick: move |_| mode.set(Mode::Others),
                        {l.t("Paid for others", "Lägg ut för andra")}
                    }
                    button {
                        class: if mode() == Mode::Categories { "split-dialog__tab split-dialog__tab--active" } else { "split-dialog__tab" },
                        role: "tab",
                        onclick: move |_| mode.set(Mode::Categories),
                        {l.t("Several categories", "Flera kategorier")}
                    }
                }

                if mode() == Mode::Others {
                    p { class: "split-dialog__hint",
                        {l.t(
                            "You paid for others who will pay you back. Their part goes to Outlays, which doesn't count in the budget, and Swish payments from them go there too.",
                            "Du betalade för andra som ska betala tillbaka. Deras del hamnar under Utlägg, som inte räknas i budgeten, och deras Swish sorterar du dit också.",
                        )}
                    }
                    div { class: "form-row",
                        div { class: "form-field",
                            label { class: "form-label", r#for: "split-people",
                                {l.t("How many were you, you included?", "Hur många var ni, du inräknad?")}
                            }
                            input {
                                id: "split-people",
                                class: "input-std",
                                r#type: "number",
                                inputmode: "numeric",
                                min: "2",
                                value: people(),
                                oninput: move |e| { people.set(e.value()); back.set(String::new()); own_input.set(String::new()); },
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", r#for: "split-household",
                                {l.t("People in your share", "Personer i er andel")}
                            }
                            input {
                                id: "split-household",
                                class: "input-std",
                                r#type: "number",
                                min: "1",
                                value: household(),
                                oninput: move |e| { household.set(e.value()); back.set(String::new()); own_input.set(String::new()); },
                            }
                        }
                    }
                    div { class: "form-row",
                        div { class: "form-field",
                            label { class: "form-label", r#for: "split-own",
                                {l.t("Your share (optional override)", "Er andel (valfritt belopp)")}
                            }
                            input {
                                id: "split-own",
                                class: "input-std",
                                inputmode: "decimal",
                                value: own_input(),
                                oninput: move |e| { own_input.set(e.value()); back.set(String::new()); },
                            }
                            button {
                                class: "btn-text",
                                disabled: shares.is_none() || own <= Decimal::ZERO || own >= total,
                                onclick: move |_| { own_input.set(own.to_string()); back.set(String::new()); },
                                {l.t("Fill your share", "Fyll i er andel")}
                            }
                        }
                        div { class: "form-field",
                            label { class: "form-label", r#for: "split-back",
                                {l.t("…or the amount you'll get back", "…eller beloppet du ska få tillbaka")}
                            }
                            input {
                                id: "split-back",
                                class: "input-std",
                                r#type: "text",
                                inputmode: "decimal",
                                placeholder: "kr",
                                value: back(),
                                oninput: move |e| { back.set(e.value()); own_input.set(String::new()); },
                            }
                            button {
                                class: "btn-text",
                                disabled: shares.is_none() || outlay <= Decimal::ZERO || outlay >= total,
                                onclick: move |_| { back.set(outlay.to_string()); own_input.set(String::new()); },
                                {l.t("Fill repayment", "Fyll i återbetalning")}
                            }
                        }
                    }
                    dl { class: "split-dialog__summary",
                        div {
                            dt { {l.t("Your share", "Din del")} }
                            dd { "{own_label}" small { {l.t("stays on the purchase", "stannar på köpet")} } }
                        }
                        div { class: "split-dialog__outlay",
                            dt { {l.t("Outlay for others", "Utlägg för andra")} }
                            dd { "{outlay_label}" small { {l.t("doesn't count in the budget", "räknas inte i budgeten")} } }
                        }
                    }
                } else {
                    p { class: "split-dialog__hint",
                        {l.t(
                            "One receipt, many things? Move parts to other categories. Whatever is left stays on the purchase.",
                            "Ett kvitto, många saker? Flytta delar till andra kategorier. Det som blir kvar stannar på köpet.",
                        )}
                    }
                    ul { class: "split-dialog__rows",
                        for (i, (cat, amount)) in rows.read().iter().cloned().enumerate() {
                            {
                                let fill = remaining + parse_amount(&amount).unwrap_or_default();
                                rsx! {
                                    li { key: "{i}",
                                        select {
                                            class: "input-std input-std--compact",
                                            "aria-label": l.t("Category", "Kategori"),
                                            onchange: move |e| {
                                                let v = e.value();
                                                rows.write()[i].0 = Uuid::parse_str(&v).ok();
                                            },
                                            option { value: "", selected: cat.is_none(), {l.t("Choose category…", "Välj kategori…")} }
                                            for p in parents.iter() {
                                                {
                                                    let subs: Vec<&Category> = categories.iter().filter(|c| c.parent_id == Some(p.id)).collect();
                                                    if subs.is_empty() {
                                                        rsx! { option { value: "{p.id}", selected: cat == Some(p.id), "{p.name}" } }
                                                    } else {
                                                        rsx! {
                                                            optgroup { label: "{p.name}",
                                                                for s in subs {
                                                                    option { value: "{s.id}", selected: cat == Some(s.id), "{s.name}" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        input {
                                            class: "input-std input-std--compact split-dialog__amount",
                                            r#type: "text",
                                            inputmode: "decimal",
                                            placeholder: "kr",
                                            value: amount,
                                            oninput: move |e| rows.write()[i].1 = e.value(),
                                        }
                                        button {
                                            class: "btn-text",
                                            title: l.t("Remove row", "Ta bort rad"),
                                            "aria-label": l.t("Remove row", "Ta bort rad"),
                                            onclick: move |_| {
                                                let mut r = rows.write();
                                                if r.len() > 1 { r.remove(i); } else { r[0] = (None, String::new()); }
                                            },
                                            Icon { name: "x" }
                                        }
                                        button {
                                            class: "btn-text split-dialog__fill",
                                            disabled: fill <= Decimal::ZERO,
                                            onclick: move |_| rows.write()[i].1 = fill.to_string(),
                                            {l.t("Fill remainder", "Fyll i resten")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button { class: "btn-text", onclick: move |_| rows.write().push((None, String::new())),
                        {l.t("+ Add row", "+ Lägg till rad")}
                    }
                    p {
                        class: if remaining < Decimal::ZERO { "split-dialog__left diff-neg" } else { "split-dialog__left" },
                        {l.s(
                            format!("Left on the purchase: {remaining_label}"),
                            format!("Kvar på köpet: {remaining_label}"),
                        )}
                    }
                }

                if let Some(err) = error() {
                    p { class: "form-error", "{err}" }
                }
                p { class: "field-hint",
                    {l.t(
                        "Changed your mind? Delete a part under History and it goes back to the purchase.",
                        "Ångrar du dig? Ta bort en del under Historik så går den tillbaka till köpet.",
                    )}
                }
                div { class: "tx-modal__actions",
                    button { class: "btn-ghost", onclick: move |_| on_cancel.call(()), {l.t("Cancel", "Avbryt")} }
                    button { class: "btn-primary", disabled: saving(), onclick: save,
                        {if saving() { l.t("Saving…", "Sparar…") } else { l.t("Split", "Dela upp") }}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_the_bill() {
        // Keep the full amount across both shares, including öre.
        assert_eq!(
            equal_share(Decimal::from(23000), 12, 1),
            (Decimal::new(191667, 2), Decimal::new(2108333, 2))
        );
        assert_eq!(
            equal_share(Decimal::from(500), 4, 2),
            (Decimal::from(250), Decimal::from(250))
        );
        assert_eq!(
            equal_share(Decimal::from(500), 2, 2),
            (Decimal::from(500), Decimal::ZERO)
        );
    }
}
