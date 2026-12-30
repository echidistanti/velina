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
    pub password: &'static str,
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
    password: "Questo PDF è protetto da password, che Velina non sa ancora chiedere.",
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
    password: "This PDF is protected by a password, which Velina cannot ask for yet.",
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
