//! The words of the window, in Italian or English after the language of the system.

#[derive(Clone, Copy)]
pub struct Words {
    pub open: &'static str,
    pub minimize: &'static str,
    pub maximize: &'static str,
    pub restore: &'static str,
    pub close: &'static str,
    pub empty: &'static str,
    pub drop: &'static str,
    pub loading: &'static str,
    pub locked: &'static str,
    pub password: &'static str,
    pub wrong: &'static str,
    pub unlock: &'static str,
    pub zoom_in: &'static str,
    pub zoom_out: &'static str,
    pub fit_width: &'static str,
    pub fit_page: &'static str,
    pub find: &'static str,
    pub find_hint: &'static str,
    pub previous: &'static str,
    pub next: &'static str,
    pub no_match: &'static str,
    pub no_text: &'static str,
    pub page: &'static str,
    pub previous_page: &'static str,
    pub next_page: &'static str,
    pub actual_size: &'static str,
    pub unreadable: &'static str,
}

const IT: Words = Words {
    open: "Apri un PDF (Ctrl+O)",
    minimize: "Riduci a icona",
    maximize: "Ingrandisci",
    restore: "Ripristina",
    close: "Chiudi",
    empty: "Trascina qui un PDF, o premi Ctrl+O",
    drop: "Lascia per aprire",
    loading: "Apertura…",
    locked: "Questo PDF è protetto",
    password: "Password",
    wrong: "Password errata. Riprova.",
    unlock: "Apri",
    zoom_in: "Ingrandisci il testo (Ctrl++)",
    zoom_out: "Rimpicciolisci il testo (Ctrl+-)",
    fit_width: "Adatta alla larghezza (Ctrl+1)",
    fit_page: "Pagina intera (Ctrl+2)",
    find: "Cerca nel testo (Ctrl+F)",
    find_hint: "Cerca",
    previous: "Risultato precedente (Maiusc+Invio)",
    next: "Risultato successivo (Invio)",
    no_match: "Nessun risultato",
    no_text: "Scansione senza testo",
    page: "Numero di pagina",
    previous_page: "Pagina precedente",
    next_page: "Pagina successiva",
    actual_size: "Dimensione reale (Ctrl+0)",
    unreadable: "Non riesco a leggere questo file come PDF.",
};

const EN: Words = Words {
    open: "Open a PDF (Ctrl+O)",
    minimize: "Minimize",
    maximize: "Maximize",
    restore: "Restore",
    close: "Close",
    empty: "Drop a PDF here, or press Ctrl+O",
    drop: "Drop to open",
    loading: "Opening…",
    locked: "This PDF is protected",
    password: "Password",
    wrong: "Wrong password. Try again.",
    unlock: "Open",
    zoom_in: "Zoom in (Ctrl++)",
    zoom_out: "Zoom out (Ctrl+-)",
    fit_width: "Fit width (Ctrl+1)",
    fit_page: "Whole page (Ctrl+2)",
    find: "Find in the text (Ctrl+F)",
    find_hint: "Find",
    previous: "Previous match (Shift+Enter)",
    next: "Next match (Enter)",
    no_match: "No matches",
    no_text: "A scan, with no text",
    page: "Page number",
    previous_page: "Previous page",
    next_page: "Next page",
    actual_size: "Actual size (Ctrl+0)",
    unreadable: "This file cannot be read as a PDF.",
};

pub fn words() -> Words {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
    if lang.is_some_and(|l| l.starts_with("it")) {
        IT
    } else {
        EN
    }
}
