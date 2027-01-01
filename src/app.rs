//! The window: one bar at the top and the pages under it, one after the other.

mod bars;
mod dialogs;
mod forms;
mod links;
mod marks;
mod menu;
mod notes;
mod printing;
mod reading;
mod side;
mod tabs;
mod toolbar;

use crate::document::{Cover, Document, Drawn, Look, Sizes, WIDEST, near};
use crate::draft::Stamp;
use crate::epub;
use crate::i18n::{Words, words};
use crate::look::{self, Caption, Pal, caption_button, pal, press, text, u};
use crate::memory::{self, Mark, Place, Settings};
use crate::spread::{Rows, Spread};
use crate::tone::Tone;
use crate::turn::Turn;
use crate::zoom::{Zoom, page_size};
use dialogs::Dialog;
use gpui_kit::component::input::{self, Input, InputEvent, InputState};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Decorations, DragMoveEvent, Entity, ExternalPaths, FocusHandle, KeyBinding,
    ListAlignment, ListOffset, ListState, MouseButton, MouseMoveEvent, PathPromptOptions, PinchEvent, Pixels,
    RenderImage, Role, ScrollEvent, SharedString, Subscription, WeakEntity, Window, div, img, list, px,
};
#[cfg(target_os = "macos")]
pub use menu::menu_bar;
use notes::Tool;
use pdfcraft_render::OpenError;
pub use side::{COLUMN, Tab};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
pub use tabs::Tabs;

gpui_kit::actions!(
    velina,
    [
        Open,
        Save,
        SaveAs,
        Print,
        Pens,
        PenHighlight,
        PenUnderline,
        PenStrike,
        PenComment,
        PenWords,
        PenDraw,
        PenErase,
        PenPicture,
        DeleteNote,
        ExportNotes,
        NameNotes,
        NextField,
        PreviousField,
        PressField,
        NextLink,
        PreviousLink,
        PressLink,
        Quit,
        CloseWindow,
        CloseTab,
        NextTab,
        PreviousTab,
        Hide,
        HideOthers,
        ShowAll,
        FullScreen,
        PageDown,
        PageUp,
        LineDown,
        LineUp,
        PanLeft,
        PanRight,
        First,
        Last,
        ZoomIn,
        ZoomOut,
        ActualSize,
        FitWidth,
        FitPage,
        TwoPages,
        CoverAlone,
        TurnRight,
        TurnLeft,
        SidePanel,
        Bookmark,
        Back,
        Forward,
        Present,
        NextLight,
        Find,
        FindNext,
        FindPrevious,
        CopyText,
        Dismiss,
        Preferences,
        Shortcuts,
        Website,
        About,
        LightPaper,
        LightSepia,
        LightNight,
        Minimize,
        ZoomWindow
    ]
);

/// Opens one of the files read lately, by its place in the list.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = velina, no_json)]
pub struct OpenRecent(pub usize);

const CONTEXT: &str = "Velina";
const WEBSITE: &str = "https://github.com/echidistanti/velina";
/// Room on each side of a page, and between two pages.
const MARGIN: f32 = 24.0;
const GAP: f32 = 12.0;

/// The key of a command: with Cmd on a Mac, with Ctrl elsewhere.
macro_rules! command {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub fn bind_keys(cx: &mut App) {
    // Nor behind the panel for printing.
    let here = Some("Velina && !Printing");
    // Not while typing the password, where these keys are letters or move the caret.
    let pages = Some("Velina && !Input && !Printing");
    // On a Mac the system takes many of the keys at the top for itself.
    let key = |elsewhere, on_mac| if cfg!(target_os = "macos") { on_mac } else { elsewhere };
    cx.bind_keys([
        KeyBinding::new(command!("o"), Open, here),
        KeyBinding::new(command!("s"), Save, here),
        KeyBinding::new(command!("shift-s"), SaveAs, here),
        KeyBinding::new(command!("p"), Print, here),
        // Each tool for the notes is taken with its letter, and put down with the same or with Escape.
        KeyBinding::new(key("f6", "shift-cmd-a"), Pens, here),
        KeyBinding::new("h", PenHighlight, pages),
        KeyBinding::new("u", PenUnderline, pages),
        KeyBinding::new("k", PenStrike, pages),
        KeyBinding::new("n", PenComment, pages),
        KeyBinding::new("t", PenWords, pages),
        KeyBinding::new("d", PenDraw, pages),
        KeyBinding::new("e", PenErase, pages),
        KeyBinding::new("i", PenPicture, pages),
        KeyBinding::new("delete", DeleteNote, pages),
        KeyBinding::new("backspace", DeleteNote, pages),
        // While filling a form. The library has other uses for Tab in a text.
        KeyBinding::new("tab", NextField, Some("Field")),
        KeyBinding::new("shift-tab", PreviousField, Some("Field")),
        KeyBinding::new("tab", NextField, Some("Field > Input")),
        KeyBinding::new("shift-tab", PreviousField, Some("Field > Input")),
        KeyBinding::new("enter", PressField, Some("Field && !Input")),
        KeyBinding::new("space", PressField, Some("Field && !Input")),
        KeyBinding::new("tab", NextLink, Some("Link")),
        KeyBinding::new("shift-tab", PreviousLink, Some("Link")),
        KeyBinding::new("enter", PressLink, Some("Link")),
        // A text has its own, and leaves these to the form when it has nothing more to take back.
        KeyBinding::new(command!("z"), input::Undo, here),
        KeyBinding::new(command!("shift-z"), input::Redo, here),
        KeyBinding::new(command!("q"), Quit, Some(CONTEXT)),
        KeyBinding::new(command!("w"), CloseTab, Some(CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTab, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some(CONTEXT)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("shift-cmd-w", CloseWindow, Some(CONTEXT)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", Hide, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new(key("f11", "ctrl-cmd-f"), FullScreen, here),
        KeyBinding::new("pagedown", PageDown, pages),
        KeyBinding::new("space", PageDown, pages),
        KeyBinding::new("pageup", PageUp, pages),
        KeyBinding::new("shift-space", PageUp, pages),
        KeyBinding::new("down", LineDown, pages),
        KeyBinding::new("up", LineUp, pages),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-up", First, pages),
        KeyBinding::new("home", First, pages),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-down", Last, pages),
        KeyBinding::new("end", Last, pages),
        KeyBinding::new("left", PanLeft, pages),
        KeyBinding::new("right", PanRight, pages),
        // The menu writes the last one.
        KeyBinding::new(command!("="), ZoomIn, here),
        KeyBinding::new(command!("+"), ZoomIn, here),
        KeyBinding::new(command!("-"), ZoomOut, here),
        KeyBinding::new(command!("0"), ActualSize, here),
        KeyBinding::new(command!("1"), FitWidth, here),
        KeyBinding::new(command!("2"), FitPage, here),
        KeyBinding::new(command!("3"), TwoPages, here),
        KeyBinding::new(command!("4"), CoverAlone, here),
        KeyBinding::new(command!("5"), NextLight, here),
        KeyBinding::new(command!("r"), TurnRight, here),
        KeyBinding::new(command!("shift-r"), TurnLeft, here),
        KeyBinding::new(key("alt-left", "cmd-["), Back, here),
        KeyBinding::new(key("alt-right", "cmd-]"), Forward, here),
        KeyBinding::new(key("f5", "shift-cmd-f"), Present, here),
        KeyBinding::new(key("f9", "alt-cmd-s"), SidePanel, here),
        KeyBinding::new(command!("d"), Bookmark, here),
        KeyBinding::new(command!("f"), Find, here),
        KeyBinding::new(key("f3", "cmd-g"), FindNext, here),
        KeyBinding::new(key("shift-f3", "shift-cmd-g"), FindPrevious, here),
        KeyBinding::new(command!("c"), CopyText, pages),
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new(command!(","), Preferences, here),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-m", Minimize, Some(CONTEXT)),
    ]);
}

#[derive(Default)]
struct Page {
    picture: Option<(Look, Arc<RenderImage>)>,
    /// What was asked for and not yet answered.
    asked: Option<Look>,
    /// What could not be drawn, not to ask again and again.
    failed: Option<Look>,
}

enum State {
    Empty,
    Loading,
    Locked { path: PathBuf, wrong: bool },
    Open(Box<Document>),
    Trouble(SharedString),
}

pub struct Velina {
    words: Words,
    tabs: WeakEntity<Tabs>,
    /// The file of a tab nobody has looked at yet.
    later: Option<PathBuf>,
    /// Whether another tab is in view.
    hidden: bool,
    focus: FocusHandle,
    state: State,
    name: Option<SharedString>,
    /// One item of the list to each row of pages.
    list: ListState,
    rows: Rows,
    spread: Spread,
    /// The column on the left, if it is open.
    side: Option<Tab>,
    column: side::Side,
    /// How wide it is, and where it was taken by its edge if it is being pulled.
    side_width: f32,
    pulling: Option<(Pixels, f32)>,
    /// Whether the window is too narrow for both, and the column lies over the pages.
    floating: bool,
    /// How far down each row begins, and at the end the height of them all.
    tops: Vec<f32>,
    /// The scroll bar being dragged.
    held: Option<bars::Held>,
    /// The places jumped away from, and the ones gone back from.
    past: Vec<(usize, f32)>,
    ahead: Vec<(usize, f32)>,
    recents: Vec<PathBuf>,
    /// The first pages of those, for the window with nothing in it.
    covers: HashMap<PathBuf, Cover>,
    /// The light the pages were last drawn in.
    toned: Tone,
    /// How turned the file at `path` is already, once a turned copy is saved there.
    baked: Turn,
    /// The file at `path` is a copy made here, to be written over at will.
    copied: bool,
    /// How that file was when last read or written here.
    stamp: Stamp,
    notice: Option<SharedString>,
    /// Whether the files last dragged over the window were pictures for the page.
    dropping: bool,
    /// Counts the notices, so that one does not take away the next.
    told: u64,
    /// Full screen was asked for and has not come yet.
    entering: bool,
    pages: HashMap<usize, Page>,
    /// The room for the pages, and the zoom, as last laid out.
    laid: (Pixels, Pixels, Zoom),
    /// Whether to lay out again even if those are the same.
    stale: bool,
    zoom: Zoom,
    /// How far the pages wider than the window are moved to the left, and how far they can be.
    pan: Pixels,
    max_pan: Pixels,
    /// Turns of the wheel with Ctrl not yet worth a step of zoom.
    wheel: f32,
    path: Option<PathBuf>,
    /// Where the reader left this file, until the pages are laid out and can be scrolled there.
    restore: Option<Place>,
    saved: Option<Place>,
    marks: Vec<Mark>,
    saving: bool,
    password: Entity<InputState>,
    reading: reading::Reading,
    filling: forms::Filling,
    linking: links::Linking,
    noting: notes::Noting,
    /// The panel for printing, while it is open.
    printing: Option<Box<printing::Printing>>,
    /// The menus of the window, where the system has none of its own, and what they were last made from.
    menu: Entity<AppMenuBar>,
    menu_state: Option<menu::MenuState>,
    /// Settings, shortcuts or about, while one of them is open.
    dialog: Option<Dialog>,
    dialog_focus: FocusHandle,
    page_field: Entity<InputState>,
    /// While only the page is shown, full screen: the zoom to go back to.
    presenting: Option<Zoom>,
    /// A page to bring to the top once it is laid out.
    goto: Option<usize>,
    _watching: Vec<Subscription>,
    /// Counts the files opened here, so that late answers about an old one are dropped.
    turn: u64,
}

impl Velina {
    /// It opens its file when it is first shown.
    fn new(file: Option<PathBuf>, tabs: WeakEntity<Tabs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let password = cx.new(|cx| InputState::new(window, cx).placeholder(words().password).masked(true));
        let reading = reading::Reading::new(window, cx);
        let mut watching = vec![
            cx.subscribe_in(&password, window, |app, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    app.unlock(window, cx);
                }
            }),
            // Ctrl+Q ends the program without closing the windows first.
            cx.on_app_quit(|app, _| {
                app.finish();
                async {}
            }),
        ];
        watching.push(reading.watch(window, cx));
        let filling = forms::Filling::new(cx);
        watching.push(cx.on_focus(&filling.focus, window, |_, window, cx| {
            cx.defer_in(window, Self::enter_form)
        }));
        let linking = links::Linking::new(cx);
        watching.push(cx.on_focus(&linking.focus, window, |_, window, cx| {
            cx.defer_in(window, Self::enter_links)
        }));
        let page_field =
            cx.new(|cx| InputState::new(window, cx).validate(|typed, _| typed.chars().all(|c| c.is_ascii_digit())));
        watching.push(
            cx.subscribe_in(&page_field, window, |app, field, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    let typed = field.read(cx).value().trim().parse::<usize>();
                    if let (Ok(page), State::Open(doc)) = (typed, &app.state) {
                        // The nearest there is.
                        let page = page.clamp(1, doc.pages.len().max(1)) - 1;
                        app.leave();
                        app.jump(page, cx);
                    }
                    app.focus.focus(window, cx);
                    cx.notify();
                }
            }),
        );
        let mut this = Self {
            words: words(),
            tabs,
            later: None,
            hidden: true,
            focus,
            state: State::Empty,
            name: None,
            list: ListState::new(0, ListAlignment::Top, px(600.0)),
            rows: Rows::default(),
            spread: Spread::One,
            side: None,
            column: side::Side::default(),
            side_width: cx.global::<Settings>().column,
            pulling: None,
            floating: false,
            tops: Vec::new(),
            held: None,
            past: Vec::new(),
            ahead: Vec::new(),
            recents: memory::recent(),
            covers: HashMap::new(),
            toned: cx.global::<Settings>().tone,
            baked: Turn::default(),
            copied: false,
            stamp: None,
            notice: None,
            dropping: false,
            told: 0,
            entering: false,
            pages: HashMap::new(),
            laid: (px(0.0), px(0.0), Zoom::Width),
            stale: false,
            zoom: Zoom::Width,
            pan: px(0.0),
            max_pan: px(0.0),
            wheel: 0.0,
            path: None,
            restore: None,
            saved: None,
            marks: Vec::new(),
            saving: false,
            password,
            reading,
            filling,
            linking,
            noting: notes::Noting::default(),
            printing: None,
            menu: AppMenuBar::new(cx),
            menu_state: None,
            dialog: None,
            dialog_focus: cx.focus_handle(),
            page_field,
            presenting: None,
            goto: None,
            _watching: watching,
            turn: 0,
        };
        if let Some(file) = file {
            this.expect(file);
        }
        this
    }

    /// Takes a file, to be opened when this tab is shown.
    fn expect(&mut self, file: PathBuf) {
        self.name = Some(
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
                .into(),
        );
        self.later = Some(file);
    }

    fn entitle(&self, window: &mut Window) {
        match &self.name {
            Some(name) => window.set_window_title(&format!("{name} – Velina")),
            None => window.set_window_title("Velina"),
        }
    }

    fn forget_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, page) in self.pages.drain() {
            if let Some((_, picture)) = page.picture {
                cx.drop_image(picture, Some(window));
            }
        }
    }

    /// The last thing before the window goes, however it does: writes down the place, and lets go of the file and of what
    /// was unpacked of it.
    fn finish(&mut self) {
        self.remember();
        self.state = State::Empty;
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.remember();
        let (place, marks) = memory::recall(&path).unzip();
        (self.restore, self.marks) = (place, marks.unwrap_or_default());
        self.saved = self.restore.clone();
        self.zoom = self.restore.as_ref().map_or(Zoom::Width, |place| place.zoom);
        self.spread = self.restore.as_ref().map_or(Spread::One, |place| place.spread);
        self.side = self.restore.as_ref().and_then(|place| place.side);
        self.laid = (px(0.0), px(0.0), self.zoom);
        self.path = Some(path.clone());
        self.baked = Turn::default();
        self.past.clear();
        self.ahead.clear();
        self.held = None;
        for (_, cover) in self.covers.drain() {
            if let Cover::Drawn(picture) = cover {
                cx.drop_image(picture, Some(window));
            }
        }
        self.expect(path.clone());
        self.later = None;
        self.entitle(window);
        self.recents = memory::recent();
        self.recents.retain(|file| *file != path);
        self.start(path, None, window, cx);
    }

    fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Locked { path, .. } = &self.state else {
            return;
        };
        let path = path.clone();
        let typed = self.password.read(cx).value().to_string();
        if typed.is_empty() {
            return;
        }
        // The password lives only as long as the document: it is never written down.
        self.password.update(cx, |p, cx| p.set_value("", window, cx));
        self.focus.focus(window, cx);
        self.start(path, Some(typed), window, cx);
    }

    fn start(&mut self, path: PathBuf, password: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        self.forget_pages(window, cx);
        self.state = State::Loading;
        self.printing = None;
        self.reading.clear(window, cx);
        self.goto = None;
        self.list.reset(0);
        self.rows = Rows::default();
        let (tx, rx) = async_channel::unbounded::<Drawn>();
        let again = path.clone();
        let opening = cx
            .background_executor()
            .spawn(async move { Document::open(&path, password.as_deref(), tx) });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            let going = this.update_in(cx, |app, window, cx| {
                if app.turn != turn {
                    return false;
                }
                match opened {
                    Ok(mut doc) => {
                        app.measure(doc.sizes.take(), turn, cx);
                        doc.set_turn(app.restore.as_ref().map(|place| place.turn).unwrap_or_default());
                        app.rows = Rows::new(&doc.pages, app.spread);
                        app.list.reset(app.rows.count());
                        // Written down in any case, as the last file read.
                        app.saved = None;
                        // Laid out again, now that there are pages to measure.
                        app.laid.0 = px(0.0);
                        app.read_text(&doc, turn, cx);
                        app.new_side(&doc, turn, window, cx);
                        app.tell_form(&doc, cx);
                        app.stamp = doc.stamp;
                        app.copied = false;
                        app.noting = notes::Noting::default();
                        app.state = State::Open(Box::new(doc));
                    }
                    Err(e @ (OpenError::NeedsPassword | OpenError::WrongPassword)) => {
                        app.state = State::Locked {
                            path: again,
                            wrong: matches!(e, OpenError::WrongPassword),
                        };
                        app.password.update(cx, |p, cx| p.focus(window, cx));
                    }
                    Err(e) => {
                        let w = app.words;
                        let why = match e {
                            OpenError::Invalid(why) if why == epub::LOCKED => w.book_locked,
                            OpenError::Invalid(why) if why == epub::LETTERS => w.book_letters,
                            _ => w.unreadable,
                        };
                        app.state = State::Trouble(why.into());
                    }
                }
                cx.notify();
                true
            });
            if !matches!(going, Ok(true)) {
                return;
            }
            while let Ok(drawn) = rx.recv().await {
                let going = this.update(cx, |app, cx| {
                    if app.turn == turn {
                        app.receive(drawn, cx);
                    }
                    app.turn == turn
                });
                if !matches!(going, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn receive(&mut self, drawn: Drawn, cx: &mut Context<Self>) {
        let page = self.pages.entry(drawn.page).or_default();
        if page.asked == Some(drawn.look) {
            page.asked = None;
        }
        if drawn.failed {
            page.failed = Some(drawn.look);
        }
        // Turned in the meantime: it would be shown out of shape.
        if !matches!(&self.state, State::Open(doc) if doc.turn() == drawn.look.3) {
            if let Some(size) = drawn.size {
                self.sized(vec![(drawn.page, size)], cx);
            }
            return;
        }
        self.filling.settled(drawn.page, drawn.look.2);
        self.noting.settled(drawn.page, drawn.look.2);
        // One asked for before another tab was shown is asked for again.
        if let Some(picture) = drawn.picture.filter(|_| !self.hidden)
            && let Some((_, old)) = page.picture.replace((drawn.look, picture))
        {
            cx.drop_image(old, None);
        }
        if let Some(size) = drawn.size {
            self.sized(vec![(drawn.page, size)], cx);
        }
        cx.notify();
    }

    /// Hears the sizes of the pages that were not known when the file was opened.
    fn measure(&mut self, sizes: Option<Sizes>, turn: u64, cx: &mut Context<Self>) {
        let Some(sizes) = sizes else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Ok(some) = sizes.recv().await {
                let going = this.update(cx, |app, cx| {
                    if app.turn == turn {
                        app.sized(some, cx);
                    }
                    app.turn == turn
                });
                if !matches!(going, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Lays the pages out again if any is not as big as thought, without moving the reader.
    fn sized(&mut self, sizes: Vec<(usize, (f32, f32))>, cx: &mut Context<Self>) {
        let place = self.place();
        let State::Open(doc) = &mut self.state else {
            return;
        };
        let mut changed = false;
        for (page, size) in sizes {
            let size = doc.turn().size(size);
            if let Some(old) = doc.pages.get_mut(page)
                && *old != size
            {
                *old = size;
                changed = true;
            }
        }
        if !changed {
            return;
        }
        self.rows = Rows::new(&doc.pages, self.spread);
        self.list.reset(self.rows.count());
        // One still to be restored says better where the reader was, and so does a page still to go to.
        self.restore = self.restore.take().or(place);
        self.stale = true;
        self.lay_sheets(cx);
        cx.notify();
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            // The window may have been closed while the file dialog was up.
            let _ = this.update_in(cx, |app, window, cx| app.take(paths, window, cx));
        })
        .detach();
    }

    /// One row of the list: a page, or two side by side.
    fn row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pages = self.rows.pages(row);
        let width = self.row_width(row);
        let spare = width + px(2.0 * MARGIN) - self.laid.0;
        let sheets: Vec<AnyElement> = pages.filter_map(|ix| self.page(ix, window, cx)).collect();
        let sheets = div().flex().flex_shrink_0().shadow_md().children(sheets);
        if self.presenting.is_some() {
            // One row to a screen.
            return div()
                .w_full()
                .h(self.laid.1)
                .flex()
                .items_center()
                .justify_center()
                .child(sheets)
                .into_any_element();
        }
        let row = div().w_full().flex().overflow_hidden().pt(px(GAP));
        if spare > px(0.0) {
            let shift = px(MARGIN) - self.pan.min(spare);
            row.child(sheets.ml(shift)).into_any_element()
        } else {
            row.justify_center().child(sheets).into_any_element()
        }
    }

    fn page(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = pal(cx);
        let State::Open(doc) = &self.state else {
            return None;
        };
        let &(w, _) = doc.pages.get(ix)?;
        let (width, height) = self.size(ix);
        let wanted = ((f32::from(width) * window.scale_factor()).round().max(1.0) as u32).min(WIDEST);
        let wanted = (wanted, self.toned, self.filling.edition(ix), doc.turn());
        let paper = self.toned.paper(!doc.has_text());
        self.reading.want(ix);
        let marks = self.marks(ix, f32::from(width) / w, cx);
        let links = self.links(ix, f32::from(width) / w, window, cx);
        let spots = self.spots(ix, f32::from(width) / w, window, cx);
        let notes = self.notes_on(ix, f32::from(width) / w, cx);
        let cursor = self.noting.cursor();
        let second = self.rows.pages(self.rows.of(ix)).start != ix;
        let page = self.pages.entry(ix).or_default();
        let have = page.picture.as_ref().map(|(at, _)| *at);
        if have != Some(wanted) && page.asked != Some(wanted) && page.failed != Some(wanted) {
            page.asked = Some(wanted);
            doc.ask(ix, wanted);
        }
        let sheet = div()
            .relative()
            .flex_shrink_0()
            .w(width)
            .h(height)
            .bg(gpui_kit::rgb(paper))
            .when(doc.has_text(), |s| s.cursor(cursor))
            .when_some(page.picture.as_ref(), |s, (_, picture)| {
                s.child(img(picture.clone()).size_full())
            })
            .children(marks)
            .children(links)
            .children(spots)
            .children(notes)
            // The fold between two pages, faint enough not to cut a drawing that crosses it.
            .when(second, |s| {
                let fold = gpui_kit::black().opacity(0.12);
                s.child(div().absolute().top_0().left_0().w(px(1.0)).h_full().bg(fold))
            })
            .when(page.failed == Some(wanted), |s| {
                s.flex().items_center().justify_center().child(text("⚠", 32.0, p.warn))
            });
        Some(sheet.into_any_element())
    }

    /// The size on screen of a page.
    fn size(&self, page: usize) -> (Pixels, Pixels) {
        let State::Open(doc) = &self.state else {
            return (px(0.0), px(0.0));
        };
        let (room_w, room_h, zoom) = self.laid;
        let (margin, gap) = if self.presenting.is_some() {
            (0.0, 0.0)
        } else {
            (MARGIN, GAP)
        };
        let (_, height) = page_size(
            zoom,
            self.rows.extent(self.rows.of(page), &doc.pages),
            (f32::from(room_w) - 2.0 * margin, f32::from(room_h) - 2.0 * gap),
        );
        let shape = doc.pages.get(page).map_or(1.0, |&(w, h)| w / h);
        (px(height * shape), px(height))
    }

    fn row_width(&self, row: usize) -> Pixels {
        self.rows.pages(row).fold(px(0.0), |sum, ix| sum + self.size(ix).0)
    }

    /// The row one is looking at: the one a third of the way down, as the one at the top may be nearly gone.
    fn row_seen(&self) -> usize {
        let top = self.list.logical_scroll_top().item_ix;
        let view = self.list.viewport_bounds();
        let line = view.top() + view.size.height * 0.33;
        (top..self.rows.count())
            .map_while(|row| Some((row, self.list.bounds_for_item(row)?)))
            .find(|(_, bounds)| bounds.bottom() > line)
            .map_or(top, |(row, _)| row)
    }

    fn page_seen(&self) -> usize {
        self.rows.pages(self.row_seen()).start
    }

    /// The first page of the row at the top, where the place is kept.
    fn here(&self) -> usize {
        self.rows.pages(self.list.logical_scroll_top().item_ix).start
    }

    /// Lays the pages out again if the window or the zoom changed, keeping the reader's place.
    fn lay_out(&mut self, window: &Window) {
        // Known from the last layout, or else about as big as the window.
        let known = self.list.viewport_bounds().size;
        let room_w = if known.width > px(0.0) {
            known.width
        } else {
            window.viewport_size().width - px(look::SHADOW + self.side.map_or(0.0, |_| self.side_width))
        };
        let room_h = if known.height > px(0.0) {
            known.height
        } else {
            window.viewport_size().height - px(look::SHADOW + 92.0)
        };
        // Full screen with the page alone, the room is the whole window.
        let (room_w, room_h) = if self.presenting.is_some() {
            (window.viewport_size().width, window.viewport_size().height)
        } else {
            (room_w, room_h)
        };
        let now = (room_w, room_h, self.zoom);
        if now == self.laid && !self.stale {
            return;
        }
        self.stale = false;
        // A page wider than the window starts centred: after a zoom, and when the file is opened.
        let zoomed = self.laid.2 != self.zoom || self.laid.0 == px(0.0);
        self.laid = now;
        self.list.remeasure();
        let widest = (0..self.rows.count())
            .map(|row| self.row_width(row))
            .fold(px(0.0), |a, b| a.max(b));
        let mut down = 0.0;
        self.tops = (0..self.rows.count())
            .map(|row| {
                let top = down;
                down += f32::from(self.size(self.rows.pages(row).start).1) + GAP;
                top
            })
            .collect();
        self.tops.push(down);
        self.max_pan = (widest + px(2.0 * MARGIN) - room_w).max(px(0.0));
        self.pan = if zoomed || self.pan > self.max_pan {
            self.max_pan * 0.5
        } else {
            self.pan
        };
    }

    /// The zoom in use, as a fraction of the true size, on the page being read.
    fn scale_now(&self) -> f32 {
        let State::Open(doc) = &self.state else {
            return 1.0;
        };
        let here = self.here();
        let (_, tall) = self.rows.extent(self.rows.of(here), &doc.pages);
        f32::from(self.size(here).1) / (tall * 96.0 / 72.0)
    }

    fn toggle_spread(&mut self, cx: &mut Context<Self>) {
        // Books and comics start with a cover: that is how they pair unless told otherwise.
        self.set_spread(
            if self.spread == Spread::One {
                Spread::Cover
            } else {
                Spread::One
            },
            cx,
        );
    }

    fn toggle_cover(&mut self, cx: &mut Context<Self>) {
        self.set_spread(
            if self.spread == Spread::Cover {
                Spread::Two
            } else {
                Spread::Cover
            },
            cx,
        );
    }

    fn set_spread(&mut self, spread: Spread, cx: &mut Context<Self>) {
        let here = self.here();
        let State::Open(doc) = &self.state else {
            return;
        };
        self.spread = spread;
        self.rows = Rows::new(&doc.pages, spread);
        self.list.reset(self.rows.count());
        self.goto = Some(here);
        self.laid.0 = px(0.0);
        cx.notify();
    }

    /// Turns every page a quarter of a circle.
    fn turn(&mut self, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        // What is being typed would be left standing on its side.
        if !self.leave_field(window, cx) {
            return;
        }
        let (here, baked) = (self.here(), self.baked);
        let State::Open(doc) = &mut self.state else {
            return;
        };
        let turn = doc.turn();
        doc.set_turn(if right { turn.right() } else { turn.left() });
        let told = turn == baked && doc.has_text();
        self.rows = Rows::new(&doc.pages, self.spread);
        self.list.reset(self.rows.count());
        self.goto = Some(here);
        self.laid.0 = px(0.0);
        self.forget_pages(window, cx);
        self.forget_small(window, cx);
        if told {
            self.tell(self.words.turn_told, cx);
        }
        cx.notify();
    }

    fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        self.zoom = zoom;
        cx.notify();
    }

    fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::step(self.scale_now(), up), cx);
    }

    fn pan_by(&mut self, by: Pixels, cx: &mut Context<Self>) {
        self.pan = (self.pan + by).max(px(0.0)).min(self.max_pan);
        cx.notify();
    }

    /// Ctrl and the wheel zoom; the wheel sideways, or with Shift, moves a wide page.
    fn wheeled(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        self.close_pages_menu(cx);
        let delta = event.delta.pixel_delta(px(20.0));
        let zooms = event.modifiers.secondary(cx);
        if zooms || self.presenting.is_some() {
            // One notch of the wheel is one step of zoom, or one page.
            self.wheel += f32::from(delta.y);
            if self.wheel.abs() >= 20.0 {
                let up = self.wheel > 0.0;
                self.wheel = 0.0;
                if self.presenting.is_none() {
                    self.zoom_step(up, cx);
                } else if !zooms {
                    self.turn_page(!up, cx);
                }
            }
            cx.stop_propagation();
        } else if event.modifiers.shift && delta.x == px(0.0) {
            self.pan_by(px(0.0) - delta.y, cx);
            cx.stop_propagation();
        } else if delta.x != px(0.0) {
            self.pan_by(px(0.0) - delta.x, cx);
        }
    }

    /// Two fingers on a touchpad, closer or further apart: a step of zoom for each tenth.
    fn pinched(&mut self, event: &PinchEvent, cx: &mut Context<Self>) {
        if self.presenting.is_some() {
            return;
        }
        self.close_pages_menu(cx);
        // Counted as the wheel, where 20 are a step.
        self.wheel += event.delta * 200.0;
        if self.wheel.abs() >= 20.0 {
            let up = self.wheel > 0.0;
            self.wheel = 0.0;
            self.zoom_step(up, cx);
        }
    }

    fn place(&self) -> Option<Place> {
        if !matches!(self.state, State::Open(_)) {
            return None;
        }
        let top = self.list.logical_scroll_top();
        let page = self.here();
        let tall = f32::from(self.size(page).1) + GAP;
        // A presentation is a passing way of looking: its zoom is not remembered.
        let into = match self.presenting {
            Some(_) => 0.0,
            None => (f32::from(top.offset_in_item) / tall).clamp(0.0, 1.0),
        };
        Some(Place {
            page,
            into,
            zoom: self.presenting.unwrap_or(self.zoom),
            spread: self.spread,
            side: self.side,
            turn: match &self.state {
                State::Open(doc) => doc.turn().without(self.baked),
                _ => Turn::default(),
            },
        })
    }

    /// Writes down where the reader is, if it changed.
    fn remember(&mut self) {
        // Until the old place is restored, where the list stands says nothing.
        if self.restore.is_some() {
            return;
        }
        if let (Some(path), Some(place)) = (&self.path, self.place())
            && self.saved.as_ref() != Some(&place)
        {
            if let Err(e) = memory::keep(path, place.clone(), |_| {}) {
                eprintln!("Velina: cannot remember the page: {e}");
            }
            self.saved = Some(place);
        }
    }

    /// Scrolls to where the file was left, and later writes down where the reader goes.
    fn follow(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Open(_)) {
            return;
        }
        if let Some(place) = self.restore.take() {
            let row = self.rows.of(place.page);
            let tall = self.size(place.page).1 + px(GAP);
            self.list.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: tall * place.into,
            });
        }
        if let Some(page) = self.goto.take() {
            self.list.scroll_to(ListOffset {
                item_ix: self.rows.of(page),
                offset_in_item: px(0.0),
            });
        }
        if !self.saving && self.place() != self.saved {
            self.saving = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(600)).await;
                // The window may be gone, and then it has written its place already.
                let _ = this.update(cx, |app, _| {
                    app.saving = false;
                    app.remember();
                });
            })
            .detach();
        }
    }

    /// Lets go of the pictures of the pages far from the one on screen.
    fn forget_far(&mut self, here: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.retain(|&ix, page| {
            let widest = page.picture.as_ref().map_or(0, |(look, _)| look.0);
            let kept = ix.abs_diff(here) <= near(widest);
            if !kept && let Some((_, picture)) = page.picture.take() {
                cx.drop_image(picture, Some(window));
            }
            kept
        });
    }

    fn turn_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        let row = self.row_seen();
        let next = if forward {
            (row + 1).min(self.rows.count().saturating_sub(1))
        } else {
            row.saturating_sub(1)
        };
        self.jump(self.rows.pages(next).start, cx);
    }

    /// F11: full screen, then full screen with the page alone, then back to the window.
    fn cycle_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let full = window.is_fullscreen();
        if self.presenting.is_some() {
            self.stop_presenting(window, cx);
            self.notice = None;
            if full {
                window.toggle_fullscreen();
            }
        } else if full && matches!(self.state, State::Open(_)) {
            self.present(window, cx);
        } else {
            window.toggle_fullscreen();
            if !full && matches!(self.state, State::Open(_)) {
                self.tell(self.words.told_full, cx);
            }
        }
        cx.notify();
    }

    /// F5: straight to the page alone.
    fn present(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.presenting.is_some() || !matches!(self.state, State::Open(_)) {
            return;
        }
        self.leave_field(window, cx);
        self.drop_tool(window, cx);
        if !window.is_fullscreen() {
            self.entering = true;
            window.toggle_fullscreen();
        }
        self.presenting = Some(self.zoom);
        self.zoom = Zoom::Page;
        self.goto = Some(self.here());
        self.focus.focus(window, cx);
        self.tell(self.words.told_alone, cx);
    }

    fn stop_presenting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entering = false;
        if let Some(zoom) = self.presenting.take() {
            self.zoom = zoom;
            self.goto = Some(self.here());
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn scroll(&mut self, by: Pixels, cx: &mut Context<Self>) {
        self.list.scroll_by(by);
        cx.notify();
    }

    fn jump(&mut self, page: usize, cx: &mut Context<Self>) {
        self.list.scroll_to(ListOffset {
            item_ix: self.rows.of(page),
            offset_in_item: px(0.0),
        });
        cx.notify();
    }

    /// To a point of a page: how far down it, from 0 to 1.
    fn jump_into(&mut self, page: usize, down: f32, cx: &mut Context<Self>) {
        self.list.scroll_to(ListOffset {
            item_ix: self.rows.of(page),
            offset_in_item: self.size(page).1 * down,
        });
        cx.notify();
    }

    fn bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = pal(cx);
        let w = self.words;
        // Where the desktop draws the frame itself, its buttons are there already.
        let ours = cfg!(windows)
            || (cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Client { .. }));
        let (size_icon, size_name) = if window.is_maximized() || window.is_fullscreen() {
            (Caption::Restore, w.restore)
        } else {
            (Caption::Maximize, w.maximize)
        };
        let app = cx.entity().downgrade();
        let buttons = h_flex()
            .h_full()
            .child(caption_button(
                "minimize",
                Caption::Minimize,
                w.minimize.into(),
                p,
                |window, _| window.minimize_window(),
            ))
            .child(caption_button("zoom", size_icon, size_name.into(), p, |window, _| {
                window.zoom_window()
            }))
            .child(caption_button(
                "close",
                Caption::Close,
                w.close.into(),
                p,
                move |window, cx| {
                    // Nothing to do if the view is already gone.
                    let _ = app.update(cx, |app, cx| app.close_window(window, cx));
                },
            ));
        let mac = cfg!(target_os = "macos");
        let wide = window.viewport_size().width * (16.0 / f32::from(window.rem_size()));
        // With more files, their names are in the tabs under the toolbar.
        let one = self.tabs.upgrade().is_none_or(|tabs| tabs.read(cx).count() <= 1);
        // The name stands in the middle of the window, so each side of it keeps the room of the wider of the two: icon and
        // menus, or on the Mac the three lights. Some desktops also count a shadow in the window.
        let side = match (mac, wide >= px(640.0)) {
            (true, _) => 90.0,
            (false, false) => 300.0,
            (false, true) => 350.0,
        };
        let room = f32::from(wide) - 2.0 * side - if mac { 0.0 } else { 40.0 };
        let name = self.name.clone().filter(|_| one && room >= 40.0).map(|name| {
            // The Mac shows the name of the document alone, as its own windows do.
            text(name, 13.0, if mac { p.text } else { p.muted })
                .when(mac, |s| s.font_weight(gpui_kit::FontWeight::SEMIBOLD))
                .max_w(u(room))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        });
        let left = h_flex()
            .h_full()
            .flex_1()
            .min_w_0()
            .gap(u(7.0))
            // The menus take the click for themselves, or it would move the window. macOS has them at the top of the
            // screen.
            .when(!mac, |s| {
                s.pl(u(5.0))
                    .child(img(SharedString::from("velina/mark.svg")).size(u(16.0)).flex_shrink_0())
                    .when(wide >= px(640.0), |s| {
                        s.child(text("Velina", 13.0, p.muted).flex_shrink_0())
                    })
                    .child(div().h(u(28.0)).w(u(300.0)).flex_shrink_0().child(self.menu.clone()))
            });
        let bar = TitleBar::new()
            .window_controls(false)
            .bg(p.title)
            .border_color(p.title)
            .h(u(34.0))
            .child(
                h_flex()
                    .size_full()
                    .justify_between()
                    .child(left)
                    .child(h_flex().h_full().flex_shrink_0().when(ours, |s| s.child(buttons))),
            );
        // Over the bar and not in it, which would centre it in what the padding and the buttons leave. It takes no
        // press, so the window is still moved from there.
        div().relative().flex_shrink_0().child(bar).children(name.map(|name| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(u(34.0))
                .flex()
                .items_center()
                .justify_center()
                .child(name)
        }))
    }
}

impl Velina {
    /// Asks for the password of a protected file.
    fn locked(&self, wrong: bool, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let app = cx.entity().downgrade();
        let field = Input::new(&self.password)
            .aria_label(w.password)
            .px(u(8.0))
            .py(px(0.0))
            .rounded(px(8.0))
            .bg(p.field)
            .text_size(u(13.5));
        let unlock = look::primary("unlock", w.unlock, None, p, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.unlock(window, cx));
        });
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(u(MARGIN))
            .child(
                v_flex()
                    .w(u(320.0))
                    .gap(u(12.0))
                    .items_center()
                    .child(text(w.locked, 16.0, p.text))
                    .child(div().w_full().child(Styled::h(field, u(34.0))))
                    .when(wrong, |s| s.child(text(w.wrong, 13.0, p.warn)))
                    .child(unlock),
            )
            .into_any_element()
    }
}

impl Render for Velina {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let w = self.words;
        // What the keyboard was on may be gone once this is drawn, such as a button there is no more room for: then no key
        // would do anything.
        let on = window.focused(cx);
        cx.on_next_frame(window, move |app, window, cx| {
            // What has it only since then is still to be drawn.
            if window.focused(cx) == on && !app.focus.contains_focused(window, cx) {
                app.focus.focus(window, cx);
            }
        });
        // The window manager may have left full screen by itself.
        if window.is_fullscreen() {
            self.entering = false;
        } else if self.presenting.is_some() && !self.entering {
            self.stop_presenting(window, cx);
        }
        let tone = cx.global::<Settings>().tone;
        if tone != self.toned {
            self.toned = tone;
            self.forget_small(window, cx);
        }
        // Both fit side by side only where the pages keep more room than the column takes.
        let seen = window.viewport_size().width - px(look::SHADOW);
        self.floating = seen < window.rem_size() * ((self.side_width + 2.2 * COLUMN.0) / 16.0);
        let presenting = self.presenting.is_some();
        self.lay_out(window);
        self.follow(cx);
        self.follow_field(window, cx);
        self.follow_links(window, cx);
        self.sync_menus(window, cx);
        let body = match &self.state {
            State::Open(doc) => {
                let here = self.here();
                doc.look_at(here);
                self.reading.keep_near(here);
                self.forget_far(here, window, cx);
                let app = cx.entity();
                let pages = list(self.list.clone(), move |ix, window, cx| {
                    app.update(cx, |app, cx| app.row(ix, window, cx))
                })
                .size_full();
                let ears = self.ears(cx);
                div()
                    .relative()
                    .size_full()
                    .child(pages)
                    .child(ears)
                    .children(self.bars(p))
                    .into_any_element()
            }
            State::Locked { wrong, .. } => self.locked(*wrong, p, cx),
            State::Loading => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(text(w.loading, 15.0, p.muted))
                .into_any_element(),
            State::Trouble(why) => self.empty(Some(why.clone()), p, cx),
            State::Empty => self.empty(None, p, cx),
        };
        let bars = (!presenting).then(|| {
            let title = self.bar(window, cx).into_any_element();
            [
                Some(title),
                Some(self.toolbar(window, cx)),
                self.tab_row(p, cx),
                self.pens_bar(window, cx),
            ]
        });
        let dialog = self.dialog_card(p, cx);
        let print = self.print_card(p, window, cx);
        let mut column = self.side(p, cx);
        let notice = self.notice(p);
        let pages_menu = self.pages_menu(p, cx);
        let (choices, question, naming) = (self.choices(), self.question(p, cx), self.name_card(p, cx));
        let height = look::line_height(cx);
        let root = div()
            .id("window")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(if presenting { gpui_kit::black() } else { p.bg })
            .text_color(p.text)
            .line_height(height)
            .on_mouse_move(cx.listener(|app, event: &MouseMoveEvent, window, cx| app.pull_side(event, window, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|app, _, window, cx| app.release_side(window, cx)),
            )
            .on_action(cx.listener(|app, _: &Open, window, cx| app.choose(window, cx)))
            .on_action(cx.listener(|app, recent: &OpenRecent, window, cx| {
                if let Some(file) = app.recents.get(recent.0).cloned() {
                    app.take(vec![file], window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &Preferences, window, cx| app.open_dialog(Dialog::Settings, window, cx)))
            .on_action(cx.listener(|app, _: &Shortcuts, window, cx| app.open_dialog(Dialog::Shortcuts, window, cx)))
            .on_action(cx.listener(|app, _: &About, window, cx| app.open_dialog(Dialog::About, window, cx)))
            .on_action(|_: &Website, _, cx| cx.open_url(WEBSITE))
            .on_action(|_: &LightPaper, _, cx| menu::set(|s| s.tone = Tone::ALL[0], cx))
            .on_action(|_: &LightSepia, _, cx| menu::set(|s| s.tone = Tone::ALL[1], cx))
            .on_action(|_: &LightNight, _, cx| menu::set(|s| s.tone = Tone::ALL[2], cx))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &Quit, _, cx| crate::quit(cx))
            .on_action(cx.listener(|app, _: &CloseWindow, window, cx| app.close_window(window, cx)))
            .on_action(cx.listener(|app, _: &CloseTab, window, cx| app.close(window, cx)))
            .on_action(cx.listener(|app, _: &NextTab, window, cx| app.step_tab(true, window, cx)))
            .on_action(cx.listener(|app, _: &PreviousTab, window, cx| app.step_tab(false, window, cx)))
            .on_action(|_: &Hide, _, cx| cx.hide())
            .on_action(|_: &HideOthers, _, cx| cx.hide_other_apps())
            .on_action(|_: &ShowAll, _, cx| cx.unhide_other_apps())
            .on_action(cx.listener(|app, _: &Save, window, cx| app.save(window, cx)))
            .on_action(cx.listener(|app, _: &SaveAs, window, cx| app.save_as(window, cx)))
            .on_action(cx.listener(|app, _: &Print, window, cx| app.open_print(window, cx)))
            .on_action(cx.listener(|app, _: &Pens, window, cx| app.toggle_pens(window, cx)))
            .on_action(cx.listener(|app, _: &PenHighlight, window, cx| app.take_tool(Tool::Highlight, window, cx)))
            .on_action(cx.listener(|app, _: &PenUnderline, window, cx| app.take_tool(Tool::Underline, window, cx)))
            .on_action(cx.listener(|app, _: &PenStrike, window, cx| app.take_tool(Tool::Strike, window, cx)))
            .on_action(cx.listener(|app, _: &PenComment, window, cx| app.take_tool(Tool::Comment, window, cx)))
            .on_action(cx.listener(|app, _: &PenWords, window, cx| app.take_tool(Tool::Words, window, cx)))
            .on_action(cx.listener(|app, _: &PenDraw, window, cx| app.take_tool(Tool::Draw, window, cx)))
            .on_action(cx.listener(|app, _: &PenErase, window, cx| app.take_tool(Tool::Erase, window, cx)))
            .on_action(cx.listener(|app, _: &PenPicture, window, cx| app.take_tool(Tool::Picture, window, cx)))
            .on_action(cx.listener(|app, _: &DeleteNote, window, cx| app.delete_picked(window, cx)))
            .on_action(cx.listener(|app, _: &ExportNotes, window, cx| app.export_notes(window, cx)))
            .on_action(cx.listener(|app, _: &NameNotes, window, cx| app.ask_name(None, window, cx)))
            .on_action(cx.listener(|app, _: &NextField, window, cx| app.step_field(true, window, cx)))
            .on_action(cx.listener(|app, _: &PreviousField, window, cx| app.step_field(false, window, cx)))
            .on_action(cx.listener(|app, _: &PressField, window, cx| app.press_field(window, cx)))
            .on_action(cx.listener(|app, _: &NextLink, window, cx| app.step_link(true, window, cx)))
            .on_action(cx.listener(|app, _: &PreviousLink, window, cx| app.step_link(false, window, cx)))
            .on_action(cx.listener(|app, _: &PressLink, window, cx| app.press_link(window, cx)))
            .on_action(cx.listener(|app, _: &input::Undo, window, cx| app.undo(true, window, cx)))
            .on_action(cx.listener(|app, _: &input::Redo, window, cx| app.undo(false, window, cx)))
            .on_action(cx.listener(|app, _: &FullScreen, window, cx| app.cycle_screen(window, cx)))
            .on_action(cx.listener(|app, _: &PageDown, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(true, cx);
                } else {
                    let by = app.list.viewport_bounds().size.height * 0.9;
                    app.scroll(by, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &PageUp, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(false, cx);
                } else {
                    let by = app.list.viewport_bounds().size.height * -0.9;
                    app.scroll(by, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &LineDown, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(true, cx);
                } else {
                    app.scroll(px(48.0), cx);
                }
            }))
            .on_action(cx.listener(|app, _: &LineUp, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(false, cx);
                } else {
                    app.scroll(px(-48.0), cx);
                }
            }))
            .on_action(cx.listener(|app, _: &First, _, cx| {
                app.leave();
                app.jump(0, cx);
            }))
            .on_action(cx.listener(|app, _: &Last, _, cx| {
                if let State::Open(doc) = &app.state {
                    let last = doc.pages.len().saturating_sub(1);
                    app.leave();
                    app.jump(last, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &PanLeft, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(false, cx);
                } else {
                    app.pan_by(px(-48.0), cx);
                }
            }))
            .on_action(cx.listener(|app, _: &PanRight, _, cx| {
                if app.presenting.is_some() {
                    app.turn_page(true, cx);
                } else {
                    app.pan_by(px(48.0), cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ZoomIn, _, cx| {
                if app.presenting.is_none() {
                    app.zoom_step(true, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ZoomOut, _, cx| {
                if app.presenting.is_none() {
                    app.zoom_step(false, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ActualSize, _, cx| {
                if app.presenting.is_none() {
                    app.set_zoom(Zoom::Percent(1.0), cx);
                }
            }))
            .on_action(cx.listener(|app, _: &FitWidth, _, cx| {
                if app.presenting.is_none() {
                    app.set_zoom(Zoom::Width, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &FitPage, _, cx| {
                if app.presenting.is_none() {
                    app.set_zoom(Zoom::Page, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &TwoPages, _, cx| app.toggle_spread(cx)))
            .on_action(cx.listener(|app, _: &CoverAlone, _, cx| {
                if app.spread != Spread::One {
                    app.toggle_cover(cx);
                }
            }))
            .on_action(cx.listener(|app, _: &TurnRight, window, cx| app.turn(true, window, cx)))
            .on_action(cx.listener(|app, _: &TurnLeft, window, cx| app.turn(false, window, cx)))
            .on_action(cx.listener(|app, _: &SidePanel, _, cx| {
                if app.presenting.is_none() {
                    app.toggle_side(cx);
                }
            }))
            .on_action(cx.listener(|app, _: &Bookmark, _, cx| app.toggle_mark(cx)))
            .on_action(cx.listener(|app, _: &Back, _, cx| app.go_back(true, cx)))
            .on_action(cx.listener(|app, _: &Forward, _, cx| app.go_back(false, cx)))
            .on_action(cx.listener(|app, _: &Present, window, cx| app.present(window, cx)))
            .on_action(|_: &NextLight, _, cx| menu::set(|s| s.tone = s.tone.next(), cx))
            .on_action(cx.listener(|app, _: &Find, window, cx| app.open_find(window, cx)))
            .on_action(cx.listener(|app, _: &FindNext, _, cx| app.step_match(true, cx)))
            .on_action(cx.listener(|app, _: &FindPrevious, _, cx| app.step_match(false, cx)))
            .on_action(cx.listener(|app, _: &CopyText, _, cx| app.copy(cx)))
            .on_action(cx.listener(|app, _: &Dismiss, window, cx| app.dismiss(window, cx)))
            .children(bars.into_iter().flatten().flatten())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .when(!self.floating, |s| s.children(column.take()))
                    .child(div().flex_1().min_w_0().h_full().child(body))
                    .children(column.take())
                    .children(notice),
            )
            .children(choices)
            .children(pages_menu)
            .children(question)
            .children(naming)
            .children(print)
            .children(dialog)
            .on_drag_move(cx.listener(|app, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                let pictures = e.drag(cx).paths().iter().all(|path| app.takes_picture(path));
                if app.dropping != pictures {
                    app.dropping = pictures;
                    cx.notify();
                }
            }))
            // For a picture one has to see the page.
            .child(if self.dropping {
                look::drop_hint(w.picture_drop, p)
            } else {
                look::drop_cover(w.drop, p)
            });
        let app = cx.entity().downgrade();
        look::drop_zone(root, move |paths, window, cx| {
            let _ = app.update(cx, |app, cx| {
                let (pictures, files): (Vec<_>, _) = paths.into_iter().partition(|path| app.takes_picture(path));
                if !pictures.is_empty() {
                    app.drop_pictures(pictures, window, cx);
                }
                // The rest is opened as the dialog does.
                app.take(files, window, cx);
            });
        })
    }
}
