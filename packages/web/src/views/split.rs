//! "Dela upp köp": split a purchase into parts, either money laid out for
//! others (Utlägg) or several categories (one big receipt, many things).

use api::models::{Category, SplitPart, Transaction};
use api::{ensure_outlay_category, split_transaction};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_kr, use_lang, Icon};
use uuid::Uuid;

use super::budget::parse_amount;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Others,
    Categories,
}

/// Your share when `total` is shared equally by `people` (you included),
/// rounded to whole kronor; the rest is laid out for the others.
pub fn equal_share(total: Decimal, people: u32) -> (Decimal, Decimal) {
    if people <= 1 {
        return (total, Decimal::ZERO);
    }
    let own = (total / Decimal::from(people)).round();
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
    let mut back = use_signal(String::new);
    let mut rows: Signal<Vec<(Option<Uuid>, String)>> = use_signal(|| vec![(None, String::new())]);
    let mut error = use_signal(|| None::<String>);
    let mut saving = use_signal(|| false);

    // ── Pay for others ──────────────────────────────────────────────────
    let n: u32 = people().trim().parse().unwrap_or(0);
    let custom_back = parse_amount(&back()).filter(|d| *d > Decimal::ZERO);
    let (own, outlay) = match custom_back {
        Some(b) => (total - b, b),
        None => equal_share(total, n.max(1)),
    };

    // ── Several categories ──────────────────────────────────────────────
    let split_sum: Decimal = rows
        .read()
        .iter()
        .filter_map(|(_, a)| parse_amount(a))
        .sum();
    let remaining = total - split_sum;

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
                    if outlay <= Decimal::ZERO || outlay >= total {
                        error.set(Some(
                            l.t(
                                "The part for others must be more than 0 and less than the whole purchase.",
                                "Delen för andra måste vara mer än 0 och mindre än hela köpet.",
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
                    "{fmt_kr(total)}"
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
                                oninput: move |e| { people.set(e.value()); back.set(String::new()); },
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
                                oninput: move |e| back.set(e.value()),
                            }
                        }
                    }
                    dl { class: "split-dialog__summary",
                        div {
                            dt { {l.t("Your share", "Din del")} }
                            dd { "{fmt_kr(own)}" small { {l.t("stays on the purchase", "stannar på köpet")} } }
                        }
                        div { class: "split-dialog__outlay",
                            dt { {l.t("Outlay for others", "Utlägg för andra")} }
                            dd { "{fmt_kr(outlay)}" small { {l.t("doesn't count in the budget", "räknas inte i budgeten")} } }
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
                            }
                        }
                    }
                    button { class: "btn-text", onclick: move |_| rows.write().push((None, String::new())),
                        {l.t("+ Add row", "+ Lägg till rad")}
                    }
                    p {
                        class: if remaining <= Decimal::ZERO { "split-dialog__left diff-neg" } else { "split-dialog__left" },
                        {l.s(
                            format!("Left on the purchase: {}", fmt_kr(remaining.max(Decimal::ZERO))),
                            format!("Kvar på köpet: {}", fmt_kr(remaining.max(Decimal::ZERO))),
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
        // 23 000 kr shared by 12: your share 1 917 kr, 21 083 kr laid out.
        assert_eq!(
            equal_share(Decimal::from(23000), 12),
            (Decimal::from(1917), Decimal::from(21083))
        );
        assert_eq!(
            equal_share(Decimal::from(500), 2),
            (Decimal::from(250), Decimal::from(250))
        );
        assert_eq!(
            equal_share(Decimal::from(500), 1),
            (Decimal::from(500), Decimal::ZERO)
        );
    }
}
