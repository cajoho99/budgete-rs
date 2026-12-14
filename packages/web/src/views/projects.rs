use api::models::{Group, Transaction, TransactionFilter};
use api::{
    add_to_group, create_group, delete_group, get_transactions, list_groups, remove_from_group,
};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use std::collections::HashSet;
use ui::{
    fmt_amount, use_lang, Icon, PageHeader, Panel, ProjectTransactionRow, StatCard, Tile, Tone,
};
use uuid::Uuid;

#[component]
pub fn Projects() -> Element {
    let mut projects_res = use_resource(list_groups);
    let mut selected_id: Signal<Option<Uuid>> = use_signal(|| None);
    let mut show_add = use_signal(|| false);
    let mut add_search = use_signal(String::new);
    let l = use_lang();

    // New project form
    let mut new_name = use_signal(String::new);
    let mut new_desc = use_signal(String::new);
    let mut create_error: Signal<Option<String>> = use_signal(|| None);

    // Transactions in the selected project — re-runs when selected_id changes.
    let mut project_txs_res = use_resource(move || {
        let gid = selected_id();
        async move {
            match gid {
                Some(id) => {
                    get_transactions(TransactionFilter {
                        group_id: Some(id),
                        ..Default::default()
                    })
                    .await
                }
                None => Ok(vec![]),
            }
        }
    });

    // All non-pending transactions — used by the "add" panel.
    let all_txs_res =
        use_resource(|| async { get_transactions(TransactionFilter::default()).await });

    let create_project = move |_| async move {
        create_error.set(None);
        let name = new_name().trim().to_string();
        if name.is_empty() {
            create_error.set(Some(l.t("Name is required.", "Namn krävs.").to_string()));
            return;
        }
        match create_group(name, new_desc()).await {
            Ok(_) => {
                new_name.set(String::new());
                new_desc.set(String::new());
                projects_res.restart();
            }
            Err(e) => create_error.set(Some(e.to_string())),
        }
    };

    // ── Derived state ─────────────────────────────────────────────────────────

    let projects: Vec<Group> = projects_res().and_then(|r| r.ok()).unwrap_or_default();

    let selected_project: Option<Group> = projects
        .iter()
        .find(|g| Some(g.id) == selected_id())
        .cloned();

    let project_txs: Vec<Transaction> = project_txs_res().and_then(|r| r.ok()).unwrap_or_default();

    let project_tx_ids: HashSet<Uuid> = project_txs.iter().map(|t| t.id).collect();

    let available_txs: Vec<Transaction> = all_txs_res()
        .and_then(|r| r.ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !t.is_pending && !project_tx_ids.contains(&t.id))
        .collect();

    let search_q = add_search().to_lowercase();
    let filtered_available: Vec<&Transaction> = available_txs
        .iter()
        .filter(|t| {
            if search_q.is_empty() {
                return true;
            }
            t.description.to_lowercase().contains(&search_q)
                || t.date
                    .map(|d| d.to_string())
                    .unwrap_or_default()
                    .contains(&search_q)
        })
        .collect();

    // Stats for the selected project — exclude transactions whose category is
    // marked as ignored, consistent with dashboard and analytics aggregations.
    let total_expense: Decimal = project_txs
        .iter()
        .filter(|t| !t.is_ignored())
        .filter(|t| t.amount < Decimal::ZERO)
        .map(|t| -t.amount)
        .sum();
    let total_income: Decimal = project_txs
        .iter()
        .filter(|t| !t.is_ignored())
        .filter(|t| t.amount > Decimal::ZERO)
        .map(|t| t.amount)
        .sum();
    let tx_count = project_txs.len();

    rsx! {
        div {
            class: "view",
            PageHeader {
                eyebrow: l.t("Groups", "Grupper"),
                title: l.t("Projects", "Projekt"),
                subtitle: l.t(
                    "Collect the transactions behind a trip, a renovation or an event.",
                    "Samla transaktionerna bakom en resa, en renovering eller ett evenemang.",
                ),
            }

            div {
                class: "projects-layout",

                // ── Side column: create + project list ────────────────────────
                div {
                    class: "projects-side",

                    Panel {
                        title: l.t("New project", "Nytt projekt"),
                        icon: "plus",
                        tone: Tone::Green,
                        input {
                            r#type: "text",
                            value: new_name(),
                            oninput: move |e| new_name.set(e.value()),
                            placeholder: l.t("Name", "Namn"),
                            "aria-label": l.t("Name", "Namn"),
                            class: "input-std input-std--full input-std--mb",
                        }
                        input {
                            r#type: "text",
                            value: new_desc(),
                            oninput: move |e| new_desc.set(e.value()),
                            placeholder: l.t("Description (optional)", "Beskrivning (valfritt)"),
                            "aria-label": l.t("Description", "Beskrivning"),
                            class: "input-std input-std--full input-std--mb",
                        }
                        button {
                            onclick: create_project,
                            class: "btn-primary btn-primary--full",
                            {l.t("Create", "Skapa")}
                        }
                        if let Some(err) = create_error() {
                            p { class: "form-error", "{err}" }
                        }
                    }

                    Panel {
                        title: l.t("Your projects", "Dina projekt"),
                        icon: "folder",
                        tone: Tone::Butter,
                        div {
                            class: "project-cards",
                            match projects_res() {
                                None => rsx! {
                                    p { class: "empty-state", {l.t("Loading…", "Laddar…")} }
                                },
                                Some(Err(e)) => rsx! {
                                    p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
                                },
                                Some(Ok(_)) if projects.is_empty() => rsx! {
                                    p { class: "empty-state", {l.t("No projects yet.", "Inga projekt än.")} }
                                },
                                Some(Ok(_)) => rsx! {
                                    for project in projects.iter() {
                                        {
                                            let pid = project.id;
                                            let pname = project.name.clone();
                                            let pdesc = project.description.clone();
                                            let is_selected = selected_id() == Some(pid);
                                            let card_class = if is_selected {
                                                "project-card project-card--selected"
                                            } else {
                                                "project-card"
                                            };
                                            rsx! {
                                                div {
                                                    key: "{pid}",
                                                    class: "{card_class}",
                                                    div {
                                                        class: "project-card__body",
                                                        onclick: move |_| {
                                                            selected_id.set(Some(pid));
                                                            show_add.set(false);
                                                            add_search.set(String::new());
                                                        },
                                                        span { class: "project-card__name", "{pname}" }
                                                        if !pdesc.is_empty() {
                                                            span { class: "project-card__desc", "{pdesc}" }
                                                        }
                                                    }
                                                    button {
                                                        onclick: move |_| async move {
                                                            let _ = delete_group(pid).await;
                                                            if selected_id() == Some(pid) {
                                                                selected_id.set(None);
                                                            }
                                                            projects_res.restart();
                                                        },
                                                        class: "project-card__delete",
                                                        title: l.t("Delete project", "Ta bort projekt"),
                                                        "aria-label": l.t("Delete project", "Ta bort projekt"),
                                                        Icon { name: "x" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                },
                            }
                        }
                    }
                }

                // ── Main column: selected project ─────────────────────────────
                div {
                    class: "projects-main",

                    match selected_project.clone() {
                        None => rsx! {
                            div { class: "projects-empty",
                                Tile { icon: "folder", tone: Tone::Pink }
                                p {
                                    {l.t(
                                        "Select a project to manage its transactions.",
                                        "Välj ett projekt för att hantera dess transaktioner.",
                                    )}
                                }
                            }
                        },
                        Some(project) => rsx! {

                            // Project header + stats
                            div { class: "project-head",
                                h2 { class: "project-head__title", "{project.name}" }
                                if !project.description.is_empty() {
                                    p { class: "project-head__desc", "{project.description}" }
                                }
                            }
                            div { class: "project-stats",
                                StatCard {
                                    label: l.t("Transactions", "Transaktioner").to_string(),
                                    value: tx_count.to_string(),
                                    sub_label: None,
                                    icon: "list",
                                    tone: Tone::Ice,
                                }
                                StatCard {
                                    label: l.t("Spent", "Utgifter").to_string(),
                                    value: if total_expense > Decimal::ZERO {
                                        format!("−{}", fmt_amount(total_expense))
                                    } else {
                                        fmt_amount(Decimal::ZERO)
                                    },
                                    sub_label: None,
                                    value_color: "var(--expense)".to_string(),
                                    icon: "trending-down",
                                    tone: Tone::Pink,
                                }
                                StatCard {
                                    label: l.t("Received", "Inkomster").to_string(),
                                    value: if total_income > Decimal::ZERO {
                                        format!("+{}", fmt_amount(total_income))
                                    } else {
                                        fmt_amount(Decimal::ZERO)
                                    },
                                    sub_label: None,
                                    value_color: "var(--income)".to_string(),
                                    icon: "trending-up",
                                    tone: Tone::Green,
                                }
                            }

                            // Transactions already in the project
                            Panel {
                                title: l.t("In this project", "I projektet"),
                                icon: "list",
                                tone: Tone::Butter,
                                match project_txs_res() {
                                    None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                                    Some(Err(e)) => rsx! {
                                        p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" }
                                    },
                                    Some(Ok(_)) if project_txs.is_empty() => rsx! {
                                        p { class: "empty-state",
                                            {l.t(
                                                "No transactions yet — add some below.",
                                                "Inga transaktioner än — lägg till några nedan.",
                                            )}
                                        }
                                    },
                                    Some(Ok(_)) => rsx! {
                                        div {
                                            class: "project-tx-list",
                                            for tx in project_txs.iter() {
                                                {
                                                    let project_id = project.id;
                                                    rsx! {
                                                        ProjectTransactionRow {
                                                            transaction: tx.clone(),
                                                            action_label: l.t("Remove", "Ta bort").to_string(),
                                                            on_action: move |tid| async move {
                                                                let _ = remove_from_group(tid, project_id).await;
                                                                project_txs_res.restart();
                                                            },
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    },
                                }
                            }

                            // Add transactions panel
                            Panel {
                                title: l.t("Add transactions", "Lägg till transaktioner"),
                                icon: "plus",
                                tone: Tone::Green,
                                actions: rsx! {
                                    button {
                                        onclick: move |_| {
                                            show_add.set(!show_add());
                                            add_search.set(String::new());
                                        },
                                        class: "btn-ghost",
                                        if show_add() {
                                            {l.t("Hide", "Dölj")}
                                        } else {
                                            {l.t("Show", "Visa")}
                                        }
                                    }
                                },

                                if show_add() {
                                    input {
                                        r#type: "text",
                                        value: add_search(),
                                        oninput: move |e| add_search.set(e.value()),
                                        placeholder: l.t(
                                            "Search by description or date…",
                                            "Sök på beskrivning eller datum…",
                                        ),
                                        "aria-label": l.t("Search transactions", "Sök transaktioner"),
                                        class: "input-std project-search",
                                    }
                                    if filtered_available.is_empty() {
                                        p { class: "empty-state",
                                            if available_txs.is_empty() {
                                                {l.t(
                                                    "All transactions are already in this project.",
                                                    "Alla transaktioner finns redan i projektet.",
                                                )}
                                            } else {
                                                {l.t(
                                                    "No transactions match your search.",
                                                    "Inga transaktioner matchar sökningen.",
                                                )}
                                            }
                                        }
                                    } else {
                                        div {
                                            class: "project-available",
                                            for tx in filtered_available.iter() {
                                                {
                                                    let project_id = project.id;
                                                    rsx! {
                                                        ProjectTransactionRow {
                                                            transaction: (*tx).clone(),
                                                            action_label: l.t("Add", "Lägg till").to_string(),
                                                            on_action: move |tid| async move {
                                                                let _ = add_to_group(tid, project_id).await;
                                                                project_txs_res.restart();
                                                            },
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    p { class: "empty-state",
                                        {l.t(
                                            "Show the list to pick transactions to add.",
                                            "Visa listan för att välja transaktioner att lägga till.",
                                        )}
                                    }
                                }
                            }
                        },
                    }
                }
            }
        }
    }
}
