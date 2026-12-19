use api::models::Category;
use api::{
    apply_rules_to_unsorted, classify_transaction, create_category, create_rule, delete_category,
    get_queue_state, list_categories, update_category,
};
use dioxus::prelude::*;
use ui::{
    fmt_date_lang, fmt_tx_amount, tx_amount_color, use_lang, CategoryBadge, Icon, PageHeader,
    Panel, Tone, TransactionQueueCard,
};

use crate::Route;
use uuid::Uuid;

/// The sort queue (oldest first).
#[component]
pub fn Classify() -> Element {
    rsx! { ClassifyView { focus: None } }
}

/// The sort queue with one purchase first, opened from the Apple Pay Shortcut.
#[component]
pub fn SortPurchase(id: String) -> Element {
    rsx! { ClassifyView { focus: Uuid::parse_str(&id).ok() } }
}

#[component]
fn ClassifyView(focus: Option<Uuid>) -> Element {
    let l = use_lang();
    let mut categories_res = use_resource(list_categories);
    // "Only my purchases" (remembered on this device).
    let mut only_mine = use_signal(|| false);
    use_effect(move || {
        spawn(async move {
            if let Ok(v) = document::eval(
                "try { return localStorage.getItem('budgete.sort.onlyMine') === '1'; } catch (e) { return false; }",
            )
            .join::<bool>()
            .await
            {
                only_mine.set(v);
            }
        });
    });
    let mut set_only_mine = move |v: bool| {
        only_mine.set(v);
        let _ = document::eval(&format!(
            "try {{ localStorage.setItem('budgete.sort.onlyMine', '{}'); }} catch (e) {{}}",
            if v { "1" } else { "0" }
        ));
    };
    let mut queue_res = use_resource(move || get_queue_state(focus, only_mine()));

    // ── Inline-edit state ─────────────────────────────────────────────────
    let mut editing_id: Signal<Option<Uuid>> = use_signal(|| None);
    let mut edit_name = use_signal(String::new);
    let mut edit_color = use_signal(|| "#8ba56b".to_string());
    let mut editing_is_top_level = use_signal(|| false);
    let mut edit_error: Signal<Option<String>> = use_signal(|| None);

    let mut adding_sub_for: Signal<Option<Uuid>> = use_signal(|| None);
    let mut new_sub_name = use_signal(String::new);
    let mut new_sub_color = use_signal(|| "#8ba56b".to_string());
    let mut new_sub_ignored = use_signal(|| false);
    let mut sub_error: Signal<Option<String>> = use_signal(|| None);

    // ── New top-level category form ────────────────────────────────────────
    let mut new_cat_name = use_signal(String::new);
    let mut new_cat_color = use_signal(|| "#8ba56b".to_string());
    let mut new_cat_ignored = use_signal(|| false);
    let mut cat_error: Signal<Option<String>> = use_signal(|| None);

    // ── Undo state ────────────────────────────────────────────────────────
    let mut last_classified: Signal<Option<Uuid>> = use_signal(|| None);

    let mut edit_ignored = use_signal(|| false);

    // ── Event handlers ─────────────────────────────────────────────────────

    let create_cat = move |_| async move {
        cat_error.set(None);
        let name = new_cat_name().trim().to_string();
        if name.is_empty() {
            cat_error.set(Some(
                l.t("Name cannot be empty", "Namnet får inte vara tomt")
                    .to_string(),
            ));
            return;
        }
        match create_category(name, new_cat_color(), None, new_cat_ignored()).await {
            Ok(_) => {
                new_cat_name.set(String::new());
                new_cat_color.set("#8ba56b".to_string());
                new_cat_ignored.set(false);
                categories_res.restart();
            }
            Err(e) => cat_error.set(Some(e.to_string())),
        }
    };

    let save_edit = move |_| async move {
        let id = match editing_id() {
            Some(id) => id,
            None => return,
        };
        let name = edit_name().trim().to_string();
        if name.is_empty() {
            edit_error.set(Some(
                l.t("Name cannot be empty", "Namnet får inte vara tomt")
                    .to_string(),
            ));
            return;
        }
        let color = edit_color();
        match update_category(id, name, color, edit_ignored()).await {
            Ok(_) => {
                editing_id.set(None);
                edit_error.set(None);
                categories_res.restart();
                queue_res.restart();
            }
            Err(e) => edit_error.set(Some(e.to_string())),
        }
    };

    let create_sub = move |_| async move {
        let parent_id = match adding_sub_for() {
            Some(id) => id,
            None => return,
        };
        let name = new_sub_name().trim().to_string();
        if name.is_empty() {
            sub_error.set(Some(
                l.t("Name cannot be empty", "Namnet får inte vara tomt")
                    .to_string(),
            ));
            return;
        }
        match create_category(name, new_sub_color(), Some(parent_id), new_sub_ignored()).await {
            Ok(_) => {
                new_sub_name.set(String::new());
                new_sub_ignored.set(false);
                adding_sub_for.set(None);
                sub_error.set(None);
                categories_res.restart();
                queue_res.restart();
            }
            Err(e) => sub_error.set(Some(e.to_string())),
        }
    };

    let mut splitting = use_signal(|| None::<api::models::Transaction>);

    // ── "Always sort this as …?" prompt ────────────────────────────────────
    let mut rule_prompt: Signal<Option<Category>> = use_signal(|| None);
    let mut rule_pattern = use_signal(String::new);
    let mut rule_for_user = use_signal(|| None);
    let mut rule_error: Signal<Option<String>> = use_signal(|| None);
    let mut rule_saved: Signal<Option<String>> = use_signal(|| None);

    let on_classify =
        move |(tx, cat, for_whom): (api::models::Transaction, Category, Option<Uuid>)| async move {
            let tx_id = tx.id;
            // No need to offer a rule when one already chose this category.
            let rule_already = queue_res.peek().as_ref().is_some_and(|r| {
                r.as_ref().is_ok_and(|s| {
                    s.suggestion_from_rule
                        && s.suggested_category.as_ref().map(|c| c.id) == Some(cat.id)
                        && s.suggested_for_user == for_whom
                })
            });
            let _ = classify_transaction(tx_id, Some(cat.id)).await;
            if for_whom != tx.for_user {
                let _ = api::set_for_user(tx_id, for_whom).await;
            }
            last_classified.set(Some(tx_id));
            rule_error.set(None);
            rule_saved.set(None);
            if rule_already {
                rule_prompt.set(None);
            } else {
                rule_pattern.set(tx.description.trim().to_string());
                rule_for_user.set(None);
                rule_prompt.set(Some(cat));
            }
            queue_res.restart();
        };

    let on_undo = move |_| async move {
        if let Some(tx_id) = last_classified() {
            let _ = classify_transaction(tx_id, None).await;
            last_classified.set(None);
            rule_prompt.set(None);
            queue_res.restart();
        }
    };

    let on_create_rule = move |_| async move {
        let Some(cat) = rule_prompt() else { return };
        let pattern = rule_pattern().trim().to_string();
        if pattern.is_empty() {
            rule_error.set(Some(
                l.t("Write some text to match.", "Skriv någon text att matcha.")
                    .to_string(),
            ));
            return;
        }
        if let Err(e) = create_rule(pattern.clone(), cat.id, rule_for_user()).await {
            rule_error.set(Some(e.to_string()));
            return;
        }
        // Sort what is already waiting in the queue right away.
        let sorted = apply_rules_to_unsorted().await.unwrap_or(0);
        rule_prompt.set(None);
        rule_error.set(None);
        rule_saved.set(Some(match sorted {
            0 => l.s(
                format!("Rule saved: \u{201c}{pattern}\u{201d} → {}.", cat.name),
                format!("Regeln sparad: \u{201d}{pattern}\u{201d} → {}.", cat.name),
            ),
            n => l.s(
                format!(
                    "Rule saved: \u{201c}{pattern}\u{201d} → {}. {n} more purchases sorted.",
                    cat.name
                ),
                format!(
                    "Regeln sparad: \u{201d}{pattern}\u{201d} → {}. {n} köp till sorterades.",
                    cat.name
                ),
            ),
        }));
        // The undo button would only undo the one purchase, not the rule.
        last_classified.set(None);
        queue_res.restart();
    };

    // ── Derived data ───────────────────────────────────────────────────────

    let categories: Vec<Category> = categories_res().and_then(|r| r.ok()).unwrap_or_default();

    let top_level: Vec<Category> = categories
        .iter()
        .filter(|c| c.parent_id.is_none())
        .cloned()
        .collect();

    let remaining: Option<i64> = queue_res()
        .and_then(|r| r.ok())
        .map(|state| state.remaining);
    let eyebrow = remaining.map(|n| match n {
        0 => l.t("All caught up", "Allt är klart").to_string(),
        1 => l.t("1 purchase left", "1 köp kvar").to_string(),
        n => l.s(format!("{n} purchases left"), format!("{n} köp kvar")),
    });
    let ignore_label = l.t("Don't count in the budget", "Räkna inte med i budgeten");

    rsx! {
        div {
            class: "view classify-view",
            PageHeader {
                eyebrow,
                title: l.t("Sort purchases", "Sortera köp"),
                subtitle: l.t(
                    "Tell the app what each purchase was for – one at a time. It learns and starts suggesting.",
                    "Berätta vad varje köp var för något – ett i taget. Appen lär sig och börjar föreslå.",
                ),
                div { class: "mine-toggle", role: "group", "aria-label": l.t("Whose purchases", "Vems köp"),
                    button {
                        class: if !only_mine() { "mine-toggle__btn mine-toggle__btn--active" } else { "mine-toggle__btn" },
                        "aria-pressed": "{!only_mine()}",
                        onclick: move |_| set_only_mine(false),
                        {l.t("Everyone's", "Allas")}
                    }
                    button {
                        class: if only_mine() { "mine-toggle__btn mine-toggle__btn--active" } else { "mine-toggle__btn" },
                        "aria-pressed": "{only_mine()}",
                        onclick: move |_| set_only_mine(true),
                        {l.t("Only mine", "Bara mina")}
                    }
                }
                if last_classified().is_some() {
                    button { onclick: on_undo, class: "btn-undo",
                        "↩ "
                        {l.t("Undo", "Ångra")}
                    }
                }
            }

            div {
                class: "grid-main-side",

                // ── Main column: classify queue ────────────────────────────
                div {
                    class: "classify-queue",

                    if let Some(cat) = rule_prompt() {
                        div { class: "rule-prompt", role: "status",
                            p { class: "rule-prompt__question",
                                {l.t("Always sort", "Sortera alltid")}
                                input {
                                    r#type: "text",
                                    class: "input-std input-std--compact rule-prompt__pattern",
                                    "aria-label": l.t("Text to match", "Text att matcha"),
                                    value: rule_pattern(),
                                    oninput: move |e| rule_pattern.set(e.value()),
                                }
                                {l.t("as", "som")}
                                CategoryBadge { category: cat }
                                "?"
                            }
                            ui::RecipientSelect {
                                id: "quick-rule-recipient",
                                value: rule_for_user(),
                                on_change: move |value| rule_for_user.set(value),
                            }
                            p { class: "field-hint",
                                {l.t(
                                    "Purchases whose description contains this text are sorted automatically. Shorten it to match more.",
                                    "Köp vars beskrivning innehåller den här texten sorteras automatiskt. Korta ner den för att matcha fler.",
                                )}
                            }
                            if let Some(err) = rule_error() {
                                p { class: "form-error form-error--sm", "{err}" }
                            }
                            div { class: "btn-actions",
                                button { class: "btn-primary btn-primary--sm", onclick: on_create_rule,
                                    {l.t("Create rule", "Skapa regel")}
                                }
                                button { class: "btn-ghost", onclick: move |_| rule_prompt.set(None),
                                    {l.t("Dismiss", "Nej tack")}
                                }
                            }
                        }
                    }
                    if let Some(msg) = rule_saved() {
                        p { class: "rule-saved", role: "status",
                            "{msg} "
                            Link { to: Route::Rules {}, {l.t("See all rules", "Se alla regler")} }
                        }
                    }

                    match queue_res() {
                        None => rsx! { p { class: "empty-state", {l.t("Loading…", "Laddar…")} } },
                        Some(Err(e)) => rsx! { p { class: "text-error", "{l.t(\"Error\", \"Fel\")}: {e}" } },
                        Some(Ok(state)) => {
                            if state.remaining == 0 {
                                rsx! {
                                    div { class: "classify-done",
                                        span { class: "tile tone-green classify-done__tile", Icon { name: "inbox" } }
                                        p { class: "classify-done__title",
                                            {l.t("Everything is sorted", "Allt är sorterat")}
                                        }
                                        p { class: "classify-done__sub",
                                            {l.t(
                                                "New purchases will show up here.",
                                                "Nya köp dyker upp här.",
                                            )}
                                        }
                                    }
                                }
                            } else {
                                rsx! {
                                    if let Some(tx) = state.next {
                                        TransactionQueueCard {
                                            // A fresh card (and "for whom" choice) per purchase.
                                            key: "{tx.id}",
                                            transaction: tx,
                                            categories: categories.clone(),
                                            suggested_category: state.suggested_category,
                                            suggestion_from_rule: state.suggestion_from_rule,
                                            suggested_for_user: state.suggested_for_user,
                                            on_classify: EventHandler::new(on_classify),
                                            on_split: Some(EventHandler::new(move |tx| splitting.set(Some(tx)))),
                                        }
                                    }
                                    // ── Upcoming preview ──────────────────
                                    if !state.upcoming.is_empty() {
                                        p { class: "upcoming-preview__label", {l.t("Up next", "Näst på tur")} }
                                        div {
                                            class: "upcoming-preview",
                                            for tx in state.upcoming.iter() {
                                                {
                                                    let date_str = fmt_date_lang(tx.date, l);
                                                    let amount_color = tx_amount_color(tx.amount);
                                                    let amount_str = fmt_tx_amount(tx.amount, &tx.currency);
                                                    rsx! {
                                                        div {
                                                            key: "{tx.id}",
                                                            class: "upcoming-preview__row",
                                                            span { class: "upcoming-preview__date", "{date_str}" }
                                                            span { class: "upcoming-preview__desc", "{tx.description}" }
                                                            span {
                                                                class: "upcoming-preview__amount",
                                                                style: "color: {amount_color};",
                                                                "{amount_str}"
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // ── Side column: category management ──────────────────────
                Panel {
                    title: l.t("Categories", "Kategorier"),
                    icon: "tag",
                    tone: Tone::Green,
                    class: "classify-categories",

                    // New top-level category form
                    div {
                        class: "cat-new",
                        p { class: "form-card__title", {l.t("New category", "Ny kategori")} }
                        div {
                            class: "form-row form-row--center cat-new__row",
                            input {
                                r#type: "text",
                                value: new_cat_name(),
                                oninput: move |e| new_cat_name.set(e.value()),
                                placeholder: l.t("e.g. Food", "t.ex. Mat"),
                                "aria-label": l.t("Category name", "Kategorinamn"),
                                class: "input-std input-std--full cat-new__name",
                            }
                            input {
                                r#type: "color",
                                value: new_cat_color(),
                                oninput: move |e| new_cat_color.set(e.value()),
                                "aria-label": l.t("Colour", "Färg"),
                                class: "color-input color-input--lg",
                            }
                            button {
                                onclick: create_cat,
                                class: "btn-primary",
                                {l.t("Add", "Lägg till")}
                            }
                        }
                        label {
                            class: "checkbox-row",
                            input {
                                r#type: "checkbox",
                                checked: new_cat_ignored(),
                                oninput: move |e| new_cat_ignored.set(e.checked()),
                            }
                            span { "{ignore_label}" }
                        }
                        if let Some(err) = cat_error() {
                            p { class: "form-error", "{err}" }
                        }
                    }

                    if top_level.is_empty() {
                        p { class: "empty-state",
                            {l.t("No categories yet.", "Inga kategorier än.")}
                        }
                    }

                    // Existing categories tree
                    div {
                        class: "cat-tree-list",

                        for parent in top_level.iter() {
                            {
                                let parent_id = parent.id;
                                let parent_name = parent.name.clone();
                                let parent_color = parent.color.clone();
                                let parent_ignored = parent.ignored;
                                let subcats: Vec<Category> = categories
                                    .iter()
                                    .filter(|c| c.parent_id == Some(parent_id))
                                    .cloned()
                                    .collect();
                                let is_editing_parent = editing_id() == Some(parent_id);
                                let is_adding_sub = adding_sub_for() == Some(parent_id);

                                rsx! {
                                    div {
                                        key: "{parent_id}",
                                        class: "cat-node",

                                        // ── Parent row ────────────────────
                                        if is_editing_parent {
                                            div {
                                                class: "cat-node__parent-edit",
                                                div {
                                                    class: "form-row form-row--center",
                                                    input {
                                                        r#type: "text",
                                                        value: edit_name(),
                                                        oninput: move |e| edit_name.set(e.value()),
                                                        "aria-label": l.t("Category name", "Kategorinamn"),
                                                        class: "input-std input-std--compact cat-node__input",
                                                    }
                                                    input {
                                                        r#type: "color",
                                                        value: edit_color(),
                                                        oninput: move |e| edit_color.set(e.value()),
                                                        "aria-label": l.t("Colour", "Färg"),
                                                        class: "color-input color-input--md",
                                                    }
                                                }
                                                label {
                                                    class: "checkbox-row checkbox-row--sm",
                                                    input {
                                                        r#type: "checkbox",
                                                        checked: edit_ignored(),
                                                        oninput: move |e| edit_ignored.set(e.checked()),
                                                    }
                                                    span { "{ignore_label}" }
                                                }
                                                div {
                                                    class: "btn-actions",
                                                    button { onclick: save_edit, class: "btn-primary btn-primary--sm", {l.t("Save", "Spara")} }
                                                    button {
                                                        onclick: move |_| { editing_id.set(None); edit_error.set(None); },
                                                        class: "btn-ghost",
                                                        {l.t("Cancel", "Avbryt")}
                                                    }
                                                }
                                                if let Some(err) = edit_error() {
                                                    p { class: "form-error form-error--sm", "{err}" }
                                                }
                                            }
                                        } else {
                                            div {
                                                class: "cat-node__parent-display",
                                                span {
                                                    class: "color-dot color-dot--lg",
                                                    style: "background: {parent_color};",
                                                }
                                                span { class: "cat-node__parent-name", "{parent_name}" }
                                                if parent_ignored {
                                                    span { class: "ignored-badge", {l.t("not counted", "räknas inte")} }
                                                }
                                                button {
                                                    onclick: move |_| {
                                                        editing_id.set(Some(parent_id));
                                                        edit_name.set(parent_name.clone());
                                                        edit_color.set(parent_color.clone());
                                                        edit_ignored.set(parent_ignored);
                                                        editing_is_top_level.set(true);
                                                        edit_error.set(None);
                                                    },
                                                    class: "btn-ghost btn-ghost--sm",
                                                    {l.t("Edit", "Redigera")}
                                                }
                                                button {
                                                    onclick: move |_| async move {
                                                        let _ = delete_category(parent_id).await;
                                                        categories_res.restart();
                                                        queue_res.restart();
                                                    },
                                                    class: "btn-danger",
                                                    {l.t("Delete", "Ta bort")}
                                                }
                                            }
                                        }

                                        // ── Subcategory rows ──────────────
                                        for sub in subcats.iter() {
                                            {
                                                let sub_id = sub.id;
                                                let sub_name = sub.name.clone();
                                                let sub_color = sub.color.clone();
                                                let sub_ignored = sub.ignored;
                                                let is_editing_sub = editing_id() == Some(sub_id);

                                                rsx! {
                                                    div {
                                                        key: "{sub_id}",
                                                        class: "cat-node__sub-row",

                                                        if is_editing_sub {
                                                            div {
                                                                class: "cat-node__sub-edit",
                                                                div {
                                                                    class: "form-row form-row--center",
                                                                    input {
                                                                        r#type: "text",
                                                                        value: edit_name(),
                                                                        oninput: move |e| edit_name.set(e.value()),
                                                                        "aria-label": l.t("Subcategory name", "Underkategorins namn"),
                                                                        class: "input-std input-std--compact cat-node__input",
                                                                    }
                                                                    input {
                                                                        r#type: "color",
                                                                        value: edit_color(),
                                                                        oninput: move |e| edit_color.set(e.value()),
                                                                        "aria-label": l.t("Colour", "Färg"),
                                                                        class: "color-input color-input--md",
                                                                    }
                                                                }
                                                                label {
                                                                    class: "checkbox-row checkbox-row--sm",
                                                                    input {
                                                                        r#type: "checkbox",
                                                                        checked: edit_ignored(),
                                                                        oninput: move |e| edit_ignored.set(e.checked()),
                                                                    }
                                                                    span { "{ignore_label}" }
                                                                }
                                                                div {
                                                                    class: "btn-actions",
                                                                    button { onclick: save_edit, class: "btn-primary btn-primary--xs", {l.t("Save", "Spara")} }
                                                                    button {
                                                                        onclick: move |_| { editing_id.set(None); edit_error.set(None); },
                                                                        class: "btn-ghost",
                                                                        {l.t("Cancel", "Avbryt")}
                                                                    }
                                                                }
                                                                if let Some(err) = edit_error() {
                                                                    p { class: "form-error form-error--xs", "{err}" }
                                                                }
                                                            }
                                                        } else {
                                                            div {
                                                                class: "cat-node__sub-display",
                                                                span {
                                                                    class: "color-dot color-dot--md",
                                                                    style: "background: {sub_color};",
                                                                }
                                                                span { class: "cat-node__sub-name", "{sub_name}" }
                                                                if sub_ignored {
                                                                    span { class: "ignored-badge", {l.t("not counted", "räknas inte")} }
                                                                }
                                                                button {
                                                                    onclick: move |_| {
                                                                        editing_id.set(Some(sub_id));
                                                                        edit_name.set(sub_name.clone());
                                                                        edit_color.set(sub_color.clone());
                                                                        edit_ignored.set(sub_ignored);
                                                                        editing_is_top_level.set(false);
                                                                        edit_error.set(None);
                                                                    },
                                                                    class: "btn-ghost btn-ghost--xs",
                                                                    {l.t("Edit", "Redigera")}
                                                                }
                                                                button {
                                                                    onclick: move |_| async move {
                                                                        let _ = delete_category(sub_id).await;
                                                                        categories_res.restart();
                                                                        queue_res.restart();
                                                                    },
                                                                    class: "btn-danger btn-danger--xs",
                                                                    {l.t("Delete", "Ta bort")}
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        // ── Add subcategory ───────────────
                                        div {
                                            class: "cat-node__add-sub",

                                            if is_adding_sub {
                                                div {
                                                    div {
                                                        class: "form-row form-row--center cat-node__add-row",
                                                        input {
                                                            r#type: "text",
                                                            value: new_sub_name(),
                                                            oninput: move |e| new_sub_name.set(e.value()),
                                                            placeholder: l.t("Subcategory name", "Underkategorins namn"),
                                                            class: "input-std input-std--compact cat-node__input",
                                                        }
                                                        input {
                                                            r#type: "color",
                                                            value: new_sub_color(),
                                                            oninput: move |e| new_sub_color.set(e.value()),
                                                            "aria-label": l.t("Colour", "Färg"),
                                                            class: "color-input color-input--md",
                                                        }
                                                    }
                                                    label {
                                                        class: "checkbox-row checkbox-row--sm cat-node__add-check",
                                                        input {
                                                            r#type: "checkbox",
                                                            checked: new_sub_ignored(),
                                                            oninput: move |e| new_sub_ignored.set(e.checked()),
                                                        }
                                                        span { "{ignore_label}" }
                                                    }
                                                    div {
                                                        class: "btn-actions cat-node__add-actions",
                                                        button { onclick: create_sub, class: "btn-primary btn-primary--xs", {l.t("Add", "Lägg till")} }
                                                        button {
                                                            onclick: move |_| { adding_sub_for.set(None); sub_error.set(None); },
                                                            class: "btn-ghost",
                                                            {l.t("Cancel", "Avbryt")}
                                                        }
                                                    }
                                                    if let Some(err) = sub_error() {
                                                        p { class: "form-error form-error--xs", "{err}" }
                                                    }
                                                }
                                            } else {
                                                button {
                                                    onclick: move |_| {
                                                        adding_sub_for.set(Some(parent_id));
                                                        new_sub_name.set(String::new());
                                                        sub_error.set(None);
                                                    },
                                                    class: "btn-text",
                                                    {l.t("+ Add subcategory", "+ Lägg till underkategori")}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Some(tx) = splitting() {
                super::split::SplitDialog {
                    transaction: tx,
                    categories: categories_res().and_then(|r| r.ok()).unwrap_or_default(),
                    on_done: move |_| {
                        splitting.set(None);
                        queue_res.restart();
                        categories_res.restart();
                    },
                    on_cancel: move |_| splitting.set(None),
                }
            }
        }
    }
}
