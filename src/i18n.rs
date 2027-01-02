//! The words of the window, in Italian or English after the language of the system.

use std::sync::OnceLock;

macro_rules! words {
    ($($name:ident)*) => {
        #[derive(Clone, Copy)]
        pub struct Words {
            $(pub $name: &'static str,)*
            pub colours: [&'static str; 5],
        }

        impl Words {
            /// Every text with the keys as a Mac has them.
            fn on_mac(self) -> Self {
                Self { $($name: mac_keys(self.$name),)* ..self }
            }
        }
    };
}

words! {
    open
    minimize
    maximize
    restore
    close
    empty
    drop
    loading
    locked
    password
    wrong
    unlock
    zoom
    view
    zoom_in
    zoom_out
    fit_width
    fit_page
    find
    find_hint
    previous
    next
    no_match
    no_text
    page
    previous_page
    next_page
    actual_size
    side
    two_pages
    cover
    thumbnails
    index
    no_index
    marks
    mark
    marked
    mark_rename
    mark_delete
    no_marks
    notes_book
    fold
    unfold
    page_name
    more
    recents
    back
    forward
    full_screen
    present
    light
    light_paper
    light_sepia
    light_night
    light_next
    text_size
    close_tab
    mode
    mode_system
    mode_light
    mode_dark
    accent
    accents
    tabs
    scroll_bar
    told_full
    told_alone
    unreadable
    book_locked
    book_letters
    cancel
    form_save
    form_save_short
    copy
    turned
    turn_right
    turn_left
    turn_told
    turn_forbidden
    undo
    form_filled
    form_saved
    form_not_saved
    form_original
    form_ask
    form_ask_more
    form_leave
    form_other
    form_none
    form_dynamic
    form_forbidden
    form_refused
    form_number
    form_like
    form_day
    form_year
    form_between
    form_least
    form_most
    form_long
    form_undrawn
    save
    save_short
    saved
    save_nothing
    save_changed
    save_signed
    noted
    notes_ask
    notes
    no_notes
    pens
    pen_highlight
    pen_underline
    pen_strike
    pen_comment
    pen_words
    pen_draw
    pen_erase
    pen_down
    pen_hint
    kind_highlight
    kind_underline
    kind_strike
    kind_comment
    kind_words
    kind_drawing
    kind_other
    note_hint
    words_hint
    note_delete
    note_failed
    notes_forbidden
    notes_cannot
    export
    export_word
    name_item
    name_title
    name_more
    pen_picture
    picture_hint
    picture_drop
    picture_other
    picture_failed
    picture_told
    kind_picture
    picture_delete
    menu_copy
    menu_comment
    menu_comment_here
    menu_write_here
    menu_picture
    menu_open
    face_sans
    face_serif
    face_mono
    smaller
    bigger
    black
    menu_underline
    menu_strike
    print
    print_now
    print_sending
    print_sent
    print_failed
    print_forbidden
    printer
    printer_wait
    printer_none
    printer_none_more
    copies
    copies_less
    copies_more
    print_pages
    pages_all
    pages_here
    pages_some
    range_hint
    range_beyond
    range_unclear
    two_sided
    one_sided_only
    ink
    ink_colour
    ink_grey
    print_notes
    print_more
    paper
    per_side
    booklet
    booklet_more
    print_size
    size_fit
    size_actual
    sheets
    save_pdf
    save_pdf_now
    save_pdf_unlocked
    save_pdf_forbidden
    pages_made
    flat
    side_previous
    side_next
    services
    hide_app
    hide_others
    show_all
    quit
    menu_file
    menu_edit
    menu_go
    close_window
    redo
    first_page
    last_page
    preferences
    preferences_title
    menu_help
    menu_window
    shortcuts
    website
    about
    done
    next_tab
    previous_tab
}

/// How the keys of the other systems are called on a Mac, and those that are others there: F11 and the like are taken by
/// the system. The longer ones come first.
const MAC_KEYS: [(&str, &str); 9] = [
    ("Ctrl+Shift+", "⇧⌘"),
    ("Ctrl++", "⌘+"),
    ("Ctrl+", "⌘"),
    ("Alt+←", "⌘["),
    ("Alt+→", "⌘]"),
    ("F11", "⌃⌘F"),
    ("(F5)", "(⇧⌘F)"),
    ("(F6)", "(⇧⌘A)"),
    ("(F9)", "(⌥⌘S)"),
];

/// The key to copy, beside its line in the menu of the right button.
pub const COPY: &str = if cfg!(target_os = "macos") { "⌘C" } else { "Ctrl+C" };

/// Each text becomes another only once: `words` keeps them.
fn mac_keys(text: &'static str) -> &'static str {
    let mac = MAC_KEYS
        .iter()
        .fold(text.to_owned(), |text, (key, on_mac)| text.replace(key, on_mac));
    if mac == text { text } else { mac.leak() }
}

const IT: Words = Words {
    open: "Apri (Ctrl+O)",
    minimize: "Riduci a icona",
    maximize: "Ingrandisci",
    restore: "Ripristina",
    close: "Chiudi",
    empty: "Trascina qui un PDF, un libro o un fumetto",
    drop: "Lascia per aprire",
    loading: "Apertura…",
    locked: "Questo PDF è protetto",
    password: "Password",
    wrong: "Password errata. Riprova.",
    unlock: "Apri",
    zoom: "Zoom",
    view: "Vista",
    zoom_in: "Ingrandisci la pagina (Ctrl++)",
    zoom_out: "Rimpicciolisci la pagina (Ctrl+-)",
    fit_width: "Adatta alla larghezza (Ctrl+1)",
    fit_page: "Pagina intera (Ctrl+2)",
    find: "Cerca nel testo (Ctrl+F)",
    find_hint: "Cerca",
    previous: "Risultato precedente (Shift+Invio)",
    next: "Risultato successivo (Invio)",
    no_match: "Nessun risultato",
    no_text: "Scansione senza testo",
    page: "Numero di pagina",
    previous_page: "Pagina precedente",
    next_page: "Pagina successiva",
    actual_size: "Dimensione reale (Ctrl+0)",
    side: "Pagine, indice, note e segnalibri (F9)",
    two_pages: "Due pagine affiancate (Ctrl+3)",
    cover: "Copertina da sola (Ctrl+4)",
    thumbnails: "Pagine",
    index: "Indice",
    no_index: "Questo documento non ha un indice.",
    marks: "Segnalibri",
    mark: "Segnalibro (Ctrl+D)",
    marked: "Segnalibro aggiunto",
    mark_rename: "Rinomina il segnalibro",
    mark_delete: "Elimina il segnalibro",
    no_marks: "Nessun segnalibro. Ctrl+D ne mette uno dove stai leggendo.",
    notes_book: "In un EPUB non si scrivono note: salvane una copia in PDF e scrivile lì.",
    fold: "Chiudi il capitolo",
    unfold: "Apri il capitolo",
    page_name: "Pagina",
    more: "Altro",
    recents: "File recenti",
    back: "Torna indietro (Alt+←)",
    forward: "Vai avanti (Alt+→)",
    full_screen: "Schermo intero (F11)",
    present: "Presentazione (F5)",
    light: "Luce della pagina",
    light_paper: "Normale",
    light_sepia: "Seppia",
    light_night: "Notte",
    light_next: "Cambia luce",
    text_size: "Testi della finestra",
    close_tab: "Chiudi la scheda (Ctrl+W)",
    mode: "Aspetto",
    mode_system: "Sistema",
    mode_light: "Chiaro",
    mode_dark: "Scuro",
    accent: "Colore",
    accents: "Ottanio Blu Viola Magenta Rosso Verde Grafite",
    tabs: "Apri i file in schede",
    scroll_bar: "Posizione nel documento",
    told_full: "Ancora F11 per la sola pagina, Esc per uscire",
    told_alone: "Frecce per sfogliare, Esc per uscire",
    unreadable: "Non riesco a leggere questo file. Velina apre PDF, EPUB, CBZ e CBR.",
    book_locked: "Questo libro è protetto: si apre solo con il programma di chi l’ha venduto",
    book_letters: "Questo libro è scritto in lettere che Velina non sa ancora comporre",
    cancel: "Annulla",
    form_save: "Salva con nome (Ctrl+Shift+S)",
    form_save_short: "Salva con nome",
    copy: "copia",
    turned: "ruotato",
    turn_right: "Ruota a destra (Ctrl+R)",
    turn_left: "Ruota a sinistra (Ctrl+Shift+R)",
    turn_told: "Ctrl+Shift+S salva una copia ruotata",
    turn_forbidden: "l’autore non permette di ruotare le pagine",
    undo: "Annulla (Ctrl+Z)",
    form_filled: "compilato",
    form_saved: "Salvato: #",
    form_not_saved: "Non riesco a salvare: #",
    form_original: "Scegli un altro nome: l’originale resta com’è",
    form_ask: "Salvare il modulo compilato?",
    form_ask_more: "Se chiudi senza salvare, quello che hai scritto va perso.",
    form_leave: "Non salvare",
    form_other: "Altro valore…",
    form_none: "Nessuna scelta",
    form_dynamic: "Questo modulo funziona solo con Adobe Reader",
    form_forbidden: "L’autore non permette di compilare questo modulo",
    form_refused: "Questo campo non accetta quello che hai scritto",
    form_number: "Scrivi un numero, per esempio #",
    form_like: "Scrivilo in questa forma: #",
    form_day: "g",
    form_year: "a",
    form_between: "Scrivi un numero tra # e @",
    form_least: "Scrivi un numero da # in su",
    form_most: "Scrivi un numero fino a #",
    form_long: "Al massimo # caratteri",
    form_undrawn: "Il campo non sa disegnare «#»: nel PDF si vedrà «?»",
    save: "Salva (Ctrl+S)",
    save_short: "Salva",
    saved: "Salvato",
    save_nothing: "Non c’è niente di nuovo da salvare",
    save_changed: "il file è cambiato nel frattempo. Salvane una copia con Ctrl+Shift+S",
    save_signed: "Questo PDF è firmato: le note vanno in una copia",
    noted: "con note",
    notes_ask: "Salvare le note?",
    notes: "Note",
    no_notes: "Nessuna nota. Seleziona del testo e premi il tasto destro.",
    pens: "Strumenti per le note (F6)",
    pen_highlight: "Evidenzia (H)",
    pen_underline: "Sottolinea (U)",
    pen_strike: "Barra il testo (K)",
    pen_comment: "Commento (N)",
    pen_words: "Scrivi sulla pagina (T)",
    pen_draw: "Disegna a mano libera (D)",
    pen_erase: "Gomma: disegni ed evidenziazioni (E)",
    pen_down: "Esc per posare lo strumento",
    pen_hint: "Tasto destro sulla pagina per il menu",
    kind_highlight: "Evidenziazione",
    kind_underline: "Sottolineatura",
    kind_strike: "Testo barrato",
    kind_comment: "Commento",
    kind_words: "Testo",
    kind_drawing: "Disegno",
    kind_other: "Altra nota",
    note_hint: "Scrivi un commento",
    words_hint: "Scrivi qui",
    note_delete: "Elimina la nota",
    note_failed: "Questa nota non si può cambiare",
    notes_forbidden: "L’autore non permette di aggiungere note",
    notes_cannot: "Questo file si può solo leggere",
    export: "Esporta le note",
    export_word: "note",
    name_item: "Il tuo nome nelle note…",
    name_title: "Il tuo nome nelle note",
    name_more: "Resta scritto nel PDF, accanto a ogni nota. Vuoto, le note restano senza nome.",
    pen_picture: "Immagine o firma (I)",
    picture_hint: "Premi dove va l’immagine",
    picture_drop: "Lascia l’immagine dove la vuoi",
    picture_other: "Altra immagine…",
    picture_failed: "Non riesco a leggere questa immagine",
    picture_told: "Trascinala per spostarla, un angolo per la misura",
    kind_picture: "Immagine",
    picture_delete: "Elimina l’immagine",
    menu_copy: "Copia",
    menu_comment: "Commenta",
    menu_comment_here: "Commento qui",
    menu_write_here: "Scrivi qui",
    menu_picture: "Immagine o firma qui",
    menu_open: "Apri la nota",
    face_sans: "Senza grazie",
    face_serif: "Con grazie",
    face_mono: "Macchina da scrivere",
    smaller: "Più piccolo",
    bigger: "Più grande",
    black: "Nero",
    menu_underline: "Sottolinea",
    menu_strike: "Barra",
    print: "Stampa (Ctrl+P)",
    print_now: "Stampa",
    print_sending: "Invio…",
    print_sent: "Inviato a #",
    print_failed: "Non riesco a stampare: #",
    print_forbidden: "L’autore non permette di stampare questo file",
    printer: "Stampante",
    printer_wait: "Cerco le stampanti…",
    printer_none: "Nessuna stampante",
    printer_none_more: "Aggiungine una nelle impostazioni del sistema, poi riapri questo pannello.",
    copies: "Copie",
    copies_less: "Una copia in meno",
    copies_more: "Una copia in più",
    print_pages: "Pagine",
    pages_all: "Tutte",
    pages_here: "Questa",
    pages_some: "Alcune",
    range_hint: "1-5, 8",
    range_beyond: "Le pagine vanno da 1 a #",
    range_unclear: "Scrivile così: 1-5, 8",
    two_sided: "Fronte/retro",
    one_sided_only: "Questa stampante non lo fa da sola",
    ink: "Colore",
    ink_colour: "A colori",
    ink_grey: "Bianco e nero",
    print_notes: "Note",
    print_more: "Altre opzioni",
    paper: "Carta",
    per_side: "Pagine per facciata",
    booklet: "Opuscolo",
    booklet_more: "Sempre: si piega a metà",
    print_size: "Misura",
    size_fit: "Adatta al foglio",
    size_actual: "Reale",
    sheets: "Fogli: #",
    save_pdf: "Salva come PDF",
    save_pdf_now: "Salva…",
    save_pdf_unlocked: "La copia sarà senza password",
    save_pdf_forbidden: "L’autore non permette di modificare questo file: non si può salvarne una copia",
    pages_made: "Pagine: #",
    flat: "(piatto)",
    side_previous: "Facciata precedente",
    side_next: "Facciata successiva",
    services: "Servizi",
    hide_app: "Nascondi Velina",
    hide_others: "Nascondi altre",
    show_all: "Mostra tutte",
    quit: "Esci da Velina",
    menu_file: "File",
    menu_edit: "Modifica",
    menu_go: "Vai",
    close_window: "Chiudi finestra",
    redo: "Ripristina",
    first_page: "Prima pagina",
    last_page: "Ultima pagina",
    preferences: "Impostazioni… (Ctrl+,)",
    preferences_title: "Impostazioni",
    menu_help: "Aiuto",
    menu_window: "Finestra",
    shortcuts: "Scorciatoie da tastiera",
    website: "Sito di Velina",
    about: "Informazioni su Velina",
    done: "Fine",
    next_tab: "Scheda successiva",
    previous_tab: "Scheda precedente",
    colours: ["Giallo", "Verde", "Blu", "Rosa", "Arancione"],
};

const EN: Words = Words {
    open: "Open (Ctrl+O)",
    minimize: "Minimize",
    maximize: "Maximize",
    restore: "Restore",
    close: "Close",
    empty: "Drop a PDF, a book or a comic here",
    drop: "Drop to open",
    loading: "Opening…",
    locked: "This PDF is protected",
    password: "Password",
    wrong: "Wrong password. Try again.",
    unlock: "Open",
    zoom: "Zoom",
    view: "View",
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
    side: "Pages, contents, notes and bookmarks (F9)",
    two_pages: "Two pages side by side (Ctrl+3)",
    cover: "Cover on its own (Ctrl+4)",
    thumbnails: "Pages",
    index: "Contents",
    no_index: "This document has no table of contents.",
    marks: "Bookmarks",
    mark: "Bookmark (Ctrl+D)",
    marked: "Bookmark added",
    mark_rename: "Rename the bookmark",
    mark_delete: "Delete the bookmark",
    no_marks: "No bookmarks yet. Ctrl+D puts one where you are reading.",
    notes_book: "An EPUB takes no notes: save a copy as PDF and write them there.",
    fold: "Close the chapter",
    unfold: "Open the chapter",
    page_name: "Page",
    more: "More",
    recents: "Recent files",
    back: "Go back (Alt+←)",
    forward: "Go forward (Alt+→)",
    full_screen: "Full screen (F11)",
    present: "Presentation (F5)",
    light: "Page light",
    light_paper: "Normal",
    light_sepia: "Sepia",
    light_night: "Night",
    light_next: "Change light",
    text_size: "Window text",
    close_tab: "Close the tab (Ctrl+W)",
    mode: "Appearance",
    mode_system: "System",
    mode_light: "Light",
    mode_dark: "Dark",
    accent: "Colour",
    accents: "Teal Blue Violet Magenta Red Green Graphite",
    tabs: "Open files in tabs",
    scroll_bar: "Place in the document",
    told_full: "F11 again for the page alone, Esc to leave",
    told_alone: "Arrows turn the pages, Esc leaves",
    unreadable: "This file cannot be read. Velina opens PDF, EPUB, CBZ and CBR.",
    book_locked: "This book is protected: only the program of who sold it can open it",
    book_letters: "This book is written in letters Velina cannot set yet",
    cancel: "Cancel",
    form_save: "Save as (Ctrl+Shift+S)",
    form_save_short: "Save as",
    copy: "copy",
    turned: "rotated",
    turn_right: "Rotate right (Ctrl+R)",
    turn_left: "Rotate left (Ctrl+Shift+R)",
    turn_told: "Ctrl+Shift+S saves a rotated copy",
    turn_forbidden: "the author does not allow its pages to be rotated",
    undo: "Undo (Ctrl+Z)",
    form_filled: "filled",
    form_saved: "Saved: #",
    form_not_saved: "It cannot be saved: #",
    form_original: "Choose another name: the original stays as it is",
    form_ask: "Save the filled form?",
    form_ask_more: "If you close without saving, what you wrote is lost.",
    form_leave: "Don’t save",
    form_other: "Another value…",
    form_none: "No choice",
    form_dynamic: "This form only works in Adobe Reader",
    form_forbidden: "The author does not allow this form to be filled",
    form_refused: "This field does not take what you wrote",
    form_number: "Write a number, such as #",
    form_like: "Write it like this: #",
    form_day: "d",
    form_year: "y",
    form_between: "Write a number between # and @",
    form_least: "Write # or more",
    form_most: "Write # or less",
    form_long: "At most # characters",
    form_undrawn: "The field cannot draw “#”: the PDF will show “?”",
    save: "Save (Ctrl+S)",
    save_short: "Save",
    saved: "Saved",
    save_nothing: "There is nothing new to save",
    save_changed: "the file has changed in the meantime. Save a copy with Ctrl+Shift+S",
    save_signed: "This PDF is signed: the notes go in a copy",
    noted: "with notes",
    notes_ask: "Save the notes?",
    notes: "Notes",
    no_notes: "No notes yet. Select some text and press the right button.",
    pens: "Note tools (F6)",
    pen_highlight: "Highlight (H)",
    pen_underline: "Underline (U)",
    pen_strike: "Strike out (K)",
    pen_comment: "Comment (N)",
    pen_words: "Write on the page (T)",
    pen_draw: "Draw freehand (D)",
    pen_erase: "Eraser: drawings and highlights (E)",
    pen_down: "Esc puts the tool down",
    pen_hint: "Right button on the page for the menu",
    kind_highlight: "Highlight",
    kind_underline: "Underline",
    kind_strike: "Struck out",
    kind_comment: "Comment",
    kind_words: "Text",
    kind_drawing: "Drawing",
    kind_other: "Other note",
    note_hint: "Write a comment",
    words_hint: "Write here",
    note_delete: "Delete the note",
    note_failed: "This note cannot be changed",
    notes_forbidden: "The author does not allow notes",
    notes_cannot: "This file can only be read",
    export: "Export the notes",
    export_word: "notes",
    name_item: "Your name on the notes…",
    name_title: "Your name on the notes",
    name_more: "It is written in the PDF, with each note. Left empty, the notes have no name.",
    pen_picture: "Picture or signature (I)",
    picture_hint: "Press where the picture goes",
    picture_drop: "Drop the picture where you want it",
    picture_other: "Another picture…",
    picture_failed: "This picture cannot be read",
    picture_told: "Drag it to move it, a corner to size it",
    kind_picture: "Picture",
    picture_delete: "Delete the picture",
    menu_copy: "Copy",
    menu_comment: "Comment",
    menu_comment_here: "Comment here",
    menu_write_here: "Write here",
    menu_picture: "Picture or signature here",
    menu_open: "Open the note",
    face_sans: "Sans serif",
    face_serif: "Serif",
    face_mono: "Typewriter",
    smaller: "Smaller",
    bigger: "Bigger",
    black: "Black",
    menu_underline: "Underline",
    menu_strike: "Strike out",
    print: "Print (Ctrl+P)",
    print_now: "Print",
    print_sending: "Sending…",
    print_sent: "Sent to #",
    print_failed: "It cannot be printed: #",
    print_forbidden: "The author does not allow this file to be printed",
    printer: "Printer",
    printer_wait: "Looking for printers…",
    printer_none: "No printer",
    printer_none_more: "Add one in the settings of the system, then open this panel again.",
    copies: "Copies",
    copies_less: "One copy less",
    copies_more: "One copy more",
    print_pages: "Pages",
    pages_all: "All",
    pages_here: "This one",
    pages_some: "Some",
    range_hint: "1-5, 8",
    range_beyond: "The pages go from 1 to #",
    range_unclear: "Write them like this: 1-5, 8",
    two_sided: "Two-sided",
    one_sided_only: "This printer does not do it by itself",
    ink: "Colour",
    ink_colour: "Colour",
    ink_grey: "Black and white",
    print_notes: "Notes",
    print_more: "More options",
    paper: "Paper",
    per_side: "Pages per side",
    booklet: "Booklet",
    booklet_more: "Always: it is folded in the middle",
    print_size: "Size",
    size_fit: "Fit the paper",
    size_actual: "Actual",
    sheets: "Sheets: #",
    save_pdf: "Save as PDF",
    save_pdf_now: "Save…",
    save_pdf_unlocked: "The copy will have no password",
    save_pdf_forbidden: "The author does not allow this file to be changed: no copy of it can be saved",
    pages_made: "Pages: #",
    flat: "(flat)",
    side_previous: "Previous side",
    side_next: "Next side",
    services: "Services",
    hide_app: "Hide Velina",
    hide_others: "Hide others",
    show_all: "Show all",
    quit: "Quit Velina",
    menu_file: "File",
    menu_edit: "Edit",
    menu_go: "Go",
    close_window: "Close window",
    redo: "Redo",
    first_page: "First page",
    last_page: "Last page",
    preferences: "Settings… (Ctrl+,)",
    preferences_title: "Settings",
    menu_help: "Help",
    menu_window: "Window",
    shortcuts: "Keyboard shortcuts",
    website: "Velina website",
    about: "About Velina",
    done: "Done",
    next_tab: "Next tab",
    previous_tab: "Previous tab",
    colours: ["Yellow", "Green", "Blue", "Pink", "Orange"],
};

/// What the system speaks, as "it-IT" or "it_IT.UTF-8".
fn language() -> String {
    // Windows and macOS do not tell a program through the environment.
    #[cfg(not(target_os = "linux"))]
    let said = sys_locale::get_locale();
    #[cfg(target_os = "linux")]
    let said = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
    said.unwrap_or_default()
}

pub fn words() -> Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    *WORDS.get_or_init(|| {
        let words = if language().starts_with("it") { IT } else { EN };
        if cfg!(target_os = "macos") {
            words.on_mac()
        } else {
            words
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_has_its_own_keys() {
        let w = EN.on_mac();
        assert_eq!(
            [w.open, w.zoom_in, w.zoom_out],
            ["Open (⌘O)", "Zoom in (⌘+)", "Zoom out (⌘-)"]
        );
        assert_eq!([w.form_save, w.back], ["Save as (⇧⌘S)", "Go back (⌘[)"]);
        assert_eq!(
            [w.full_screen, w.present, w.close],
            ["Full screen (⌃⌘F)", "Presentation (⇧⌘F)", EN.close]
        );
        assert_eq!(IT.on_mac().side, "Pagine, indice, note e segnalibri (⌥⌘S)");
    }
}
