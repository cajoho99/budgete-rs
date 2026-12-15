//! "Per person" on the Trends page: what each category cost per "for whom"
//! (shared, or one member), so one category like Hobbies can serve everyone.

use std::collections::BTreeMap;

use api::models::PersonSpend;
use dioxus::prelude::*;
use rust_decimal::Decimal;
use ui::{fmt_kr, use_lang, use_members, Panel, Tone};
use uuid::Uuid;

/// One table row: category name, colour, and an amount per column.
pub type PersonRow = (String, String, Vec<Decimal>);

/// Rows of [`PersonRow`], columns being "shared" followed by each member in
/// `member_ids` order, plus the column totals.
pub fn pivot(rows: &[PersonSpend], member_ids: &[Uuid]) -> (Vec<PersonRow>, Vec<Decimal>) {
    let columns = member_ids.len() + 1;
    let column_of = |who: Option<Uuid>| match who {
        None => Some(0),
        Some(id) => member_ids.iter().position(|m| *m == id).map(|i| i + 1),
    };
    let mut by_category: BTreeMap<(String, Uuid), (String, Vec<Decimal>)> = BTreeMap::new();
    for r in rows {
        let Some(col) = column_of(r.for_user) else {
            continue; // someone who has left the household
        };
        let entry = by_category
            .entry((r.category_name.clone(), r.category_id))
            .or_insert_with(|| (r.category_color.clone(), vec![Decimal::ZERO; columns]));
        entry.1[col] += r.spent;
    }
    let mut totals = vec![Decimal::ZERO; columns];
    let table = by_category
        .into_iter()
        .map(|((name, _), (color, amounts))| {
            for (t, a) in totals.iter_mut().zip(&amounts) {
                *t += *a;
            }
            (name, color, amounts)
        })
        .collect();
    (table, totals)
}

#[component]
pub fn PerPersonPanel(rows: Vec<PersonSpend>) -> Element {
    let l = use_lang();
    let members = use_members();
    let member_ids: Vec<Uuid> = members.iter().map(|m| m.id).collect();
    let (table, totals) = pivot(&rows, &member_ids);
    let any_personal = rows.iter().any(|r| r.for_user.is_some());

    rsx! {
        Panel {
            title: l.t("Per person", "Per person"),
            icon: "users",
            tone: Tone::Lilac,
            p { class: "per-person__hint",
                if any_personal {
                    {l.t(
                        "What each category cost, split by who it was for. Choose \u{201c}For whom?\u{201d} when sorting.",
                        "Vad varje kategori kostade, uppdelat på vem det var för. Välj \u{201d}För vem?\u{201d} när du sorterar.",
                    )}
                } else {
                    {l.t(
                        "Everything this period is shared. When sorting, choose \u{201c}For whom?\u{201d} for things that are one person's, like a hobby, and the split shows up here.",
                        "Allt under perioden är gemensamt. Välj \u{201d}För vem?\u{201d} när du sorterar för sådant som är en persons, till exempel en hobby, så syns fördelningen här.",
                    )}
                }
            }
            if !table.is_empty() {
                div { class: "per-person__scroll",
                    table { class: "per-person",
                        thead {
                            tr {
                                th { {l.t("Category", "Kategori")} }
                                th { class: "num", {l.t("Shared", "Gemensamt")} }
                                for m in members.iter() {
                                    th { key: "{m.id}", class: "num", "{m.short_name()}" }
                                }
                            }
                        }
                        tbody {
                            for (name, color, amounts) in table {
                                tr { key: "{name}",
                                    td {
                                        span { class: "envelope__dot", style: "background: {color};" }
                                        "{name}"
                                    }
                                    for (i, a) in amounts.into_iter().enumerate() {
                                        td { key: "{i}", class: if a.is_zero() { "num muted" } else { "num" },
                                            if a.is_zero() { "–" } else { "{fmt_kr(a)}" }
                                        }
                                    }
                                }
                            }
                        }
                        tfoot {
                            tr {
                                th { {l.t("Total", "Totalt")} }
                                for (i, t) in totals.into_iter().enumerate() {
                                    td { key: "{i}", class: "num", "{fmt_kr(t)}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cat: u128, name: &str, who: Option<Uuid>, spent: i64) -> PersonSpend {
        PersonSpend {
            category_id: Uuid::from_u128(cat),
            category_name: name.to_string(),
            category_color: "#000".to_string(),
            for_user: who,
            spent: Decimal::from(spent),
        }
    }

    #[test]
    fn pivots_by_person() {
        let carl = Uuid::from_u128(10);
        let karro = Uuid::from_u128(11);
        let rows = vec![
            row(1, "Hobbies", Some(karro), 1200),
            row(1, "Hobbies", Some(carl), 800),
            row(2, "Food", None, 3000),
            row(2, "Food", Some(carl), 100),
            row(3, "Old", Some(Uuid::from_u128(99)), 50), // left the household
        ];
        let (table, totals) = pivot(&rows, &[carl, karro]);
        assert_eq!(
            table,
            vec![
                (
                    "Food".into(),
                    "#000".into(),
                    vec![Decimal::from(3000), Decimal::from(100), Decimal::ZERO]
                ),
                (
                    "Hobbies".into(),
                    "#000".into(),
                    vec![Decimal::ZERO, Decimal::from(800), Decimal::from(1200)]
                ),
            ]
        );
        assert_eq!(
            totals,
            vec![Decimal::from(3000), Decimal::from(900), Decimal::from(1200)]
        );
    }
}
