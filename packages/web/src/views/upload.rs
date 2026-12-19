use api::models::{CreateTransactionRequest, ImportResult, ImportSource};
use api::{create_transaction, create_transactions_bulk, import_csv, preview_csv};
use base64::Engine as _;
use dioxus::prelude::*;
use ui::{
    use_lang, BulkTransactionForm, BulkTransactionPaste, Icon, Lang, ManualTransactionForm,
    PageHeader, Panel, Tone,
};

#[derive(Clone, PartialEq)]
enum ManualTab {
    Single,
    BulkRows,
    BulkPaste,
}

#[component]
pub fn Upload() -> Element {
    let l = use_lang();
    let mut source = use_signal(|| ImportSource::Amex);
    // Content of the file the user has selected but not yet uploaded.
    // For CSV sources this is the raw UTF-8 text; for Swedbank it is base64-encoded bytes.
    let mut pending_content: Signal<Option<String>> = use_signal(|| None);
    // Preview counts returned by `preview_csv` (before the real import).
    let mut preview: Signal<Option<ImportResult>> = use_signal(|| None);
    // Actual import counts returned by `import_csv` after confirmation.
    let mut result: Signal<Option<ImportResult>> = use_signal(|| None);
    // Result of manual creation (single or bulk).
    let mut manual_result: Signal<Option<ManualResult>> = use_signal(|| None);
    let mut error: Signal<Option<String>> = use_signal(|| None);
    let mut loading = use_signal(|| false);
    let mut loading_msg: Signal<&'static str> = use_signal(|| "");
    let mut active_tab = use_signal(|| ManualTab::Single);
    // Whose card/account the file is from (defaults to you). Who each
    // purchase was *for* is chosen when sorting.
    let members = ui::use_members();
    let me = members.iter().find(|m| m.is_me).map(|m| m.id);
    let mut paid_by: Signal<Option<Option<uuid::Uuid>>> = use_signal(|| None);
    let chosen_payer = paid_by().unwrap_or(me);
    let mut manual_owner = use_signal(|| None);
    let chosen_manual_owner = manual_owner().or(me);

    // When the source dropdown changes, update the source and re-run the preview
    // if a file has already been loaded, so the counts reflect the new format.
    let on_source_change = move |evt: Event<FormData>| async move {
        result.set(None);
        error.set(None);
        let new_source = match evt.value().as_str() {
            "nordea" => ImportSource::Nordea,
            "ica" => ImportSource::Ica,
            "swedbank" => ImportSource::Swedbank,
            _ => ImportSource::Amex,
        };
        source.set(new_source.clone());

        if let Some(content) = pending_content() {
            preview.set(None);
            loading.set(true);
            loading_msg.set(l.t("Reading the file…", "Läser filen…"));
            match preview_csv(new_source, content).await {
                Ok(p) => preview.set(Some(p)),
                Err(e) => {
                    error.set(Some(e.to_string()));
                    pending_content.set(None);
                }
            }
            loading.set(false);
        }
    };

    // File selected: read its content, then call preview_csv to show counts
    // without touching the database yet.
    let on_file_change = move |evt: Event<FormData>| async move {
        error.set(None);
        preview.set(None);
        result.set(None);
        manual_result.set(None);
        pending_content.set(None);

        let files = evt.files();
        let file = match files.into_iter().next() {
            Some(f) => f,
            None => return,
        };

        // Swedbank CSVs are binary — read as bytes and base64-encode for transport.
        // All other sources are UTF-8 CSV text — read directly as a string.
        let needs_binary = source() == ImportSource::Swedbank;
        let content = if needs_binary {
            match file.read_bytes().await {
                Ok(bytes) => base64::engine::general_purpose::STANDARD.encode(&bytes),
                Err(e) => {
                    error.set(Some(l.s(
                        format!("Could not read file: {e}"),
                        format!("Kunde inte läsa filen: {e}"),
                    )));
                    return;
                }
            }
        } else {
            match file.read_string().await {
                Ok(c) => c,
                Err(e) => {
                    error.set(Some(l.s(
                        format!("Could not read file: {e}"),
                        format!("Kunde inte läsa filen: {e}"),
                    )));
                    return;
                }
            }
        };

        // Store the content before attempting preview so that if parsing fails
        // for the wrong source, switching source can re-analyse the same file.
        pending_content.set(Some(content.clone()));
        loading.set(true);
        loading_msg.set(l.t("Reading the file…", "Läser filen…"));
        match preview_csv(source(), content).await {
            Ok(p) => preview.set(Some(p)),
            Err(e) => error.set(Some(e.to_string())),
        }
        loading.set(false);
    };

    // Upload button: commit the already-read file content to the database.
    let on_upload = move |_| async move {
        let content = match pending_content.write().take() {
            Some(c) => c,
            None => return,
        };
        error.set(None);
        preview.set(None);
        manual_result.set(None);
        loading.set(true);
        loading_msg.set(l.t("Adding…", "Lägger till…"));
        match import_csv(source(), content, chosen_payer).await {
            Ok(r) => result.set(Some(r)),
            Err(e) => error.set(Some(e.to_string())),
        }
        loading.set(false);
    };

    // Manual creation handlers.
    let on_single_submit = move |mut req: CreateTransactionRequest| async move {
        req.paid_by = chosen_manual_owner;
        error.set(None);
        result.set(None);
        manual_result.set(None);
        loading.set(true);
        loading_msg.set(l.t("Adding…", "Lägger till…"));
        match create_transaction(req).await {
            Ok(_) => manual_result.set(Some(ManualResult::Single)),
            Err(e) => error.set(Some(e.to_string())),
        }
        loading.set(false);
    };

    let on_bulk_submit = move |mut reqs: Vec<CreateTransactionRequest>| async move {
        for req in &mut reqs {
            req.paid_by = chosen_manual_owner;
        }
        error.set(None);
        result.set(None);
        manual_result.set(None);
        loading.set(true);
        loading_msg.set(l.t("Adding…", "Lägger till…"));
        match create_transactions_bulk(reqs).await {
            Ok(r) => manual_result.set(Some(ManualResult::Bulk(r))),
            Err(e) => error.set(Some(e.to_string())),
        }
        loading.set(false);
    };

    let file_accept = ".csv,text/csv";

    rsx! {
        div {
            class: "view view--upload",
            PageHeader {
                eyebrow: l.t("Add", "Lägg till"),
                title: l.t("Add purchases", "Lägg till köp"),
                subtitle: l.t(
                    "Bring in a file from your bank, or type purchases in by hand. Afterwards you sort them under Sort purchases.",
                    "Läs in en fil från banken, eller skriv in köp för hand. Sedan sorterar ni dem under Sortera köp.",
                ),
            }

            if members.len() == 1 {
                p { class: "field-hint",
                    {l.t("To record purchases for someone else, add them in ", "För att registrera någon annans köp, lägg till personen under ")}
                    Link { to: crate::Route::HouseholdSettings {}, {l.t("Household", "Hushåll")} }
                    "."
                }
            }

            // ── Bank file import ────────────────────────────────────────────
            Panel {
                title: l.t("Bank file", "Bankfil"),
                icon: "file",
                tone: Tone::Butter,

                div { class: "upload-fields",
                    // Source selector
                    div { class: "form-field",
                        label { class: "form-label", {l.t("Bank / source", "Bank / källa")} }
                        select {
                            class: "input-std input-std--full",
                            onchange: on_source_change,
                            option { value: "amex", "American Express (Amex)" }
                            option { value: "nordea", "Nordea" }
                            option { value: "ica", "ICA Banken" }
                            option { value: "swedbank", "Swedbank" }
                        }
                    }

                    // File picker — triggers a preview (not the import) on selection
                    div { class: "form-field",
                        label { class: "form-label", {l.t("File", "Fil")} }
                        input {
                            r#type: "file",
                            accept: file_accept,
                            disabled: loading(),
                            class: "input-std input-std--full",
                            onchange: on_file_change,
                        }
                    }
                }
                div { class: "upload-owner",
                    ui::AccountOwner {
                        id: "import-owner",
                        owner: chosen_payer,
                        allow_unknown: true,
                        disabled: loading(),
                        on_change: move |owner| paid_by.set(Some(owner)),
                    }
                }
                p { class: "field-hint",
                    if preview().is_some() {
                        {l.t(
                            "The file is ready — check the list below and press Add.",
                            "Filen är redo — kolla listan nedan och tryck på Lägg till.",
                        )}
                    } else {
                        {l.t(
                            "Choose the file you downloaded from your bank (CSV) to see what will be added.",
                            "Välj filen ni laddade ner från banken (CSV) för att se vad som läggs till.",
                        )}
                    }
                }

                if loading() {
                    p { class: "text-loading upload-status", "{loading_msg}" }
                }

                if let Some(e) = error() {
                    p { class: "form-error upload-status", "{e}" }
                }

                // Preview box — shown after file selection, before the user confirms
                if let Some(p) = preview() {
                    div {
                        class: "upload-preview",
                        p { class: "upload-preview__title", {l.t("Ready to add", "Redo att lägga till")} }
                        ul {
                            class: "upload-preview__list",
                            li { {l.s(format!("{} new purchases", p.imported), format!("{} nya köp", p.imported))} }
                            li {
                                {l.s(
                                    format!("{} duplicates (already in database)", p.skipped),
                                    format!("{} dubbletter (finns redan)", p.skipped),
                                )}
                            }
                            if p.pending > 0 {
                                li { {pending_line(l, p.pending)} }
                            }
                        }
                    }
                }

                // Success box — shown after a successful import
                if let Some(r) = result() {
                    div {
                        class: "upload-result",
                        p { class: "upload-result__title", {l.t("All done!", "Klart!")} }
                        ul {
                            class: "upload-result__list",
                            li { {l.s(format!("{} purchases added", r.imported), format!("{} köp tillagda", r.imported))} }
                            li { {l.s(format!("{} duplicates skipped", r.skipped), format!("{} dubbletter hoppades över", r.skipped))} }
                            li { {pending_line(l, r.pending)} }
                            if r.auto_categorized > 0 {
                                li { {auto_sorted_line(l, r.auto_categorized)} }
                            }
                            if r.confirmed > 0 {
                                li {
                                    {l.s(
                                        format!("{} Apple Pay purchases confirmed", r.confirmed),
                                        format!("{} Apple Pay-köp bekräftade", r.confirmed),
                                    )}
                                }
                            }
                            if r.unconfirmed > 0 {
                                li { class: "upload-result__warn",
                                    {l.s(
                                        format!("{} Apple Pay purchases older than a week are still missing from the bank – check them under History", r.unconfirmed),
                                        format!("{} Apple Pay-köp äldre än en vecka saknas fortfarande hos banken – kolla dem under Historik", r.unconfirmed),
                                    )}
                                }
                            }
                        }
                    }
                }

                div { class: "upload-actions",
                    button {
                        class: "btn-primary",
                        disabled: loading() || pending_content().is_none(),
                        onclick: on_upload,
                        Icon { name: "upload" }
                        {l.t("Add", "Lägg till")}
                    }
                }
            }

            // ── Manual entry ────────────────────────────────────────────────
            Panel {
                title: l.t("Add manually", "Lägg till manuellt"),
                icon: "plus",
                tone: Tone::Green,
                class: "manual-entry",

                div {
                    class: "manual-entry__tabs",
                    role: "tablist",
                    TabButton {
                        label: l.t("Single", "En i taget"),
                        active: active_tab() == ManualTab::Single,
                        onclick: move |_| active_tab.set(ManualTab::Single),
                    }
                    TabButton {
                        label: l.t("Bulk rows", "Flera rader"),
                        active: active_tab() == ManualTab::BulkRows,
                        onclick: move |_| active_tab.set(ManualTab::BulkRows),
                    }
                    TabButton {
                        label: l.t("Bulk paste", "Klistra in"),
                        active: active_tab() == ManualTab::BulkPaste,
                        onclick: move |_| active_tab.set(ManualTab::BulkPaste),
                    }
                }

                div { class: "upload-owner",
                    ui::AccountOwner {
                        id: "manual-owner",
                        owner: chosen_manual_owner,
                        disabled: loading(),
                        on_change: move |owner| manual_owner.set(owner),
                    }
                }
                match active_tab() {
                    ManualTab::Single => rsx! {
                        ManualTransactionForm {
                            on_submit: EventHandler::new(on_single_submit),
                            loading: loading(),
                        }
                    },
                    ManualTab::BulkRows => rsx! {
                        BulkTransactionForm {
                            on_submit: EventHandler::new(on_bulk_submit),
                            loading: loading(),
                        }
                    },
                    ManualTab::BulkPaste => rsx! {
                        BulkTransactionPaste {
                            on_submit: EventHandler::new(on_bulk_submit),
                            loading: loading(),
                        }
                    },
                }

                // Result box shown after a successful manual creation.
                if let Some(m) = manual_result() {
                    div {
                        class: "upload-result",
                        p { class: "upload-result__title", {l.t("Added manually", "Tillagda manuellt")} }
                        ul {
                            class: "upload-result__list",
                            {m.render(l)}
                        }
                    }
                }
            }
        }
    }
}

fn pending_line(l: Lang, n: impl std::fmt::Display) -> String {
    l.s(
        format!("{n} pending (no date)"),
        format!("{n} väntande (utan datum)"),
    )
}

fn auto_sorted_line(l: Lang, n: u32) -> String {
    l.s(
        format!("{n} sorted automatically by your rules"),
        format!("{n} sorterades automatiskt av era regler"),
    )
}

#[derive(Clone)]
enum ManualResult {
    Single,
    Bulk(ImportResult),
}

impl ManualResult {
    fn render(self, l: Lang) -> Element {
        match self {
            ManualResult::Single => rsx! {
                li { {l.t("1 purchase added", "1 köp tillagt")} }
            },
            ManualResult::Bulk(r) => rsx! {
                li { {l.s(format!("{} purchases added", r.imported), format!("{} köp tillagda", r.imported))} }
                li { {l.s(format!("{} duplicates skipped", r.skipped), format!("{} dubbletter hoppades över", r.skipped))} }
                li { {pending_line(l, r.pending)} }
                if r.auto_categorized > 0 {
                    li { {auto_sorted_line(l, r.auto_categorized)} }
                }
            },
        }
    }
}

#[component]
fn TabButton(#[props(into)] label: String, active: bool, onclick: EventHandler<()>) -> Element {
    let class = if active {
        "manual-entry__tab manual-entry__tab--active"
    } else {
        "manual-entry__tab"
    };
    rsx! {
        button {
            class: "{class}",
            role: "tab",
            "aria-selected": "{active}",
            onclick: move |_| onclick.call(()),
            "{label}"
        }
    }
}
