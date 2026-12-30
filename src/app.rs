//! The window: one bar at the top and the pages under it, one after the other.

mod reading;

use crate::document::{Document, Drawn, WIDEST, near};
use crate::i18n::{Words, words};
use crate::look::{self, Caption, Pal, caption_button, icon, pal, press, text, u};
use crate::memory::{self, Place};
use crate::zoom::{Zoom, page_size};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Decorations, Entity, FocusHandle, KeyBinding, ListAlignment, ListOffset, ListState,
    PathPromptOptions, Pixels, RenderImage, Role, ScrollEvent, SharedString, Subscription, Window, div, img, list, px,
};
use pdfcraft_render::OpenError;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

gpui_kit::actions!(
    velina,
    [
        Open,
        Quit,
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
        Find,
        FindNext,
        FindPrevious,
        CopyText,
        Dismiss
    ]
);

const CONTEXT: &str = "Velina";
/// Room on each side of a page, and between two pages.
const MARGIN: f32 = 24.0;
const GAP: f32 = 12.0;

pub fn bind_keys(cx: &mut App) {
    let here = Some(CONTEXT);
    // Not while typing the password, where these keys are letters or move the caret.
    let pages = Some("Velina && !Input");
    cx.bind_keys([
        KeyBinding::new("ctrl-o", Open, here),
        KeyBinding::new("ctrl-q", Quit, here),
        KeyBinding::new("f11", FullScreen, here),
        KeyBinding::new("pagedown", PageDown, pages),
        KeyBinding::new("space", PageDown, pages),
        KeyBinding::new("pageup", PageUp, pages),
        KeyBinding::new("shift-space", PageUp, pages),
        KeyBinding::new("down", LineDown, pages),
        KeyBinding::new("up", LineUp, pages),
        KeyBinding::new("home", First, pages),
        KeyBinding::new("end", Last, pages),
        KeyBinding::new("left", PanLeft, pages),
        KeyBinding::new("right", PanRight, pages),
        KeyBinding::new("ctrl-+", ZoomIn, here),
        KeyBinding::new("ctrl-=", ZoomIn, here),
        KeyBinding::new("ctrl--", ZoomOut, here),
        KeyBinding::new("ctrl-0", ActualSize, here),
        KeyBinding::new("ctrl-1", FitWidth, here),
        KeyBinding::new("ctrl-2", FitPage, here),
        KeyBinding::new("ctrl-f", Find, here),
        KeyBinding::new("f3", FindNext, here),
        KeyBinding::new("shift-f3", FindPrevious, here),
        KeyBinding::new("ctrl-c", CopyText, pages),
        KeyBinding::new("escape", Dismiss, here),
    ]);
}

#[derive(Default)]
struct Page {
    picture: Option<(u32, Arc<RenderImage>)>,
    /// The width asked for and not yet answered.
    asked: Option<u32>,
    /// The width at which drawing failed, not to ask again and again.
    failed: Option<u32>,
}

enum State {
    Empty,
    Loading,
    Locked { path: PathBuf, wrong: bool },
    Open(Document),
    Trouble(SharedString),
}

pub struct Velina {
    words: Words,
    focus: FocusHandle,
    state: State,
    name: Option<SharedString>,
    list: ListState,
    pages: HashMap<usize, Page>,
    /// The room for the pages, and the zoom, as last laid out.
    laid: (Pixels, Pixels, Zoom),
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
    saving: bool,
    password: Entity<InputState>,
    reading: reading::Reading,
    _watching: Vec<Subscription>,
    /// Counts the files opened here, so that late answers about an old one are dropped.
    turn: u64,
}

impl Velina {
    pub fn new(path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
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
                app.remember();
                async {}
            }),
        ];
        watching.push(reading.watch(window, cx));
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            // Nothing to remember if the view is already gone.
            let _ = weak.update(cx, |app, _| app.remember());
            true
        });
        let mut this = Self {
            words: words(),
            focus,
            state: State::Empty,
            name: None,
            list: ListState::new(0, ListAlignment::Top, px(600.0)),
            pages: HashMap::new(),
            laid: (px(0.0), px(0.0), Zoom::Width),
            zoom: Zoom::Width,
            pan: px(0.0),
            max_pan: px(0.0),
            wheel: 0.0,
            path: None,
            restore: None,
            saved: None,
            saving: false,
            password,
            reading,
            _watching: watching,
            turn: 0,
        };
        if let Some(path) = path {
            this.load(path, window, cx);
        }
        this
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.remember();
        self.restore = memory::recall(&path);
        self.saved = self.restore.clone();
        self.zoom = self.restore.as_ref().map_or(Zoom::Width, |place| place.zoom);
        self.laid = (px(0.0), px(0.0), self.zoom);
        self.path = Some(path.clone());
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
        for (_, page) in self.pages.drain() {
            if let Some((_, picture)) = page.picture {
                cx.drop_image(picture, Some(window));
            }
        }
        self.state = State::Loading;
        self.reading.clear(window, cx);
        self.list.reset(0);
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        window.set_window_title(&format!("{name} – Velina"));
        self.name = Some(name);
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
                    Ok(doc) => {
                        app.list.reset(doc.pages.len());
                        // Laid out again, now that there are pages to measure.
                        app.laid.0 = px(0.0);
                        app.read_text(&doc, turn, cx);
                        app.state = State::Open(doc);
                    }
                    Err(e @ (OpenError::NeedsPassword | OpenError::WrongPassword)) => {
                        app.state = State::Locked {
                            path: again,
                            wrong: matches!(e, OpenError::WrongPassword),
                        };
                        app.password.update(cx, |p, cx| p.focus(window, cx));
                    }
                    Err(_) => app.state = State::Trouble(app.words.unreadable.into()),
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
        if page.asked == Some(drawn.width) {
            page.asked = None;
        }
        if drawn.failed {
            page.failed = Some(drawn.width);
        }
        if let Some(picture) = drawn.picture
            && let Some((_, old)) = page.picture.replace((drawn.width, picture))
        {
            cx.drop_image(old, None);
        }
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

    /// The first file goes into this window if it is empty; every other one gets a window of its own.
    fn take(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let mut paths = paths.into_iter();
        if matches!(self.state, State::Empty | State::Locked { .. } | State::Trouble(_))
            && let Some(first) = paths.next()
        {
            self.load(first, window, cx);
        }
        for path in paths {
            cx.defer(move |cx| crate::open_window(Some(path), cx));
        }
    }

    fn page(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let State::Open(doc) = &self.state else {
            return div().into_any_element();
        };
        let Some(&(w, h)) = doc.pages.get(ix) else {
            return div().into_any_element();
        };
        let (width, height) = self.size(w, h);
        let wanted = ((f32::from(width) * window.scale_factor()).round().max(1.0) as u32).min(WIDEST);
        let room = self.laid.0;
        let spare = width + px(2.0 * MARGIN) - room;
        self.reading.want(ix);
        let marks = self.marks(ix, f32::from(width) / w, cx);
        let frame = self.frame(ix);
        let page = self.pages.entry(ix).or_default();
        let have = page.picture.as_ref().map(|(at, _)| *at);
        if have != Some(wanted) && page.asked != Some(wanted) && page.failed != Some(wanted) {
            page.asked = Some(wanted);
            doc.ask(ix, wanted);
        }
        let sheet = div()
            .relative()
            .cursor_text()
            .w(width)
            .h(height)
            .bg(gpui_kit::white())
            .shadow_md()
            .when_some(page.picture.as_ref(), |s, (_, picture)| {
                s.child(img(picture.clone()).size_full())
            })
            .children(marks)
            .child(frame)
            .when(page.failed == Some(wanted), |s| {
                s.flex().items_center().justify_center().child(text("⚠", 32.0, p.warn))
            });
        let row = div().w_full().flex().overflow_hidden().pt(px(GAP));
        if spare > px(0.0) {
            let shift = px(MARGIN) - self.pan.min(spare);
            row.child(sheet.flex_shrink_0().ml(shift)).into_any_element()
        } else {
            row.justify_center().child(sheet).into_any_element()
        }
    }

    /// The size on screen of a page that many points wide and high.
    fn size(&self, w: f32, h: f32) -> (Pixels, Pixels) {
        let (room_w, room_h, zoom) = self.laid;
        let (width, height) = page_size(
            zoom,
            (w, h),
            (f32::from(room_w) - 2.0 * MARGIN, f32::from(room_h) - 2.0 * GAP),
        );
        (px(width), px(height))
    }

    /// Lays the pages out again if the window or the zoom changed, keeping the reader's place.
    fn lay_out(&mut self, window: &Window) {
        // Known from the last layout, or else about as big as the window.
        let known = self.list.viewport_bounds().size;
        let room_w = if known.width > px(0.0) {
            known.width
        } else {
            window.viewport_size().width - px(look::SHADOW)
        };
        let room_h = if known.height > px(0.0) {
            known.height
        } else {
            window.viewport_size().height - px(look::SHADOW + 38.0)
        };
        let now = (room_w, room_h, self.zoom);
        if now == self.laid {
            return;
        }
        // A page wider than the window starts centred: after a zoom, and when the file is opened.
        let zoomed = self.laid.2 != self.zoom || self.laid.0 == px(0.0);
        self.laid = now;
        self.list.remeasure();
        let widest = match &self.state {
            State::Open(doc) => doc
                .pages
                .iter()
                .map(|&(w, h)| self.size(w, h).0)
                .fold(px(0.0), |a, b| a.max(b)),
            _ => px(0.0),
        };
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
        doc.pages
            .get(self.list.logical_scroll_top().item_ix)
            .map_or(1.0, |&(w, h)| f32::from(self.size(w, h).0) / (w * 96.0 / 72.0))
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
        let delta = event.delta.pixel_delta(px(20.0));
        if event.modifiers.control {
            self.wheel += f32::from(delta.y);
            if self.wheel.abs() >= 40.0 {
                let up = self.wheel > 0.0;
                self.wheel = 0.0;
                self.zoom_step(up, cx);
            }
            cx.stop_propagation();
        } else if event.modifiers.shift && delta.x == px(0.0) {
            self.pan_by(px(0.0) - delta.y, cx);
            cx.stop_propagation();
        } else if delta.x != px(0.0) {
            self.pan_by(px(0.0) - delta.x, cx);
        }
    }

    fn place(&self) -> Option<Place> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let top = self.list.logical_scroll_top();
        let &(w, h) = doc.pages.get(top.item_ix)?;
        let tall = f32::from(self.size(w, h).1) + GAP;
        Some(Place {
            page: top.item_ix,
            into: (f32::from(top.offset_in_item) / tall).clamp(0.0, 1.0),
            zoom: self.zoom,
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
            if let Err(e) = memory::keep(path, place.clone()) {
                eprintln!("Velina: cannot remember the page: {e}");
            }
            self.saved = Some(place);
        }
    }

    /// Scrolls to where the file was left, and later writes down where the reader goes.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        if let Some(place) = self.restore.take() {
            let ix = place.page.min(doc.pages.len().saturating_sub(1));
            if let Some(&(w, h)) = doc.pages.get(ix) {
                let tall = self.size(w, h).1 + px(GAP);
                self.list.scroll_to(ListOffset {
                    item_ix: ix,
                    offset_in_item: tall * place.into,
                });
            }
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
            let widest = page.picture.as_ref().map_or(0, |(at, _)| *at);
            let kept = ix.abs_diff(here) <= near(widest);
            if !kept && let Some((_, picture)) = page.picture.take() {
                cx.drop_image(picture, Some(window));
            }
            kept
        });
    }

    fn scroll(&mut self, by: Pixels, cx: &mut Context<Self>) {
        self.list.scroll_by(by);
        cx.notify();
    }

    fn jump(&mut self, item_ix: usize, cx: &mut Context<Self>) {
        self.list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: px(0.0),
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
        let open = press(
            look::control("open", Role::Button, w.open, true, p)
                .size(u(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(icon("open", 18.0, p.text)),
            true,
            Some(w.open.into()),
            move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| app.choose(window, cx));
            },
        );
        let place = match &self.state {
            State::Open(doc) => {
                let here = self.list.logical_scroll_top().item_ix + 1;
                Some(format!("{} / {}", here.min(doc.pages.len()), doc.pages.len()))
            }
            _ => None,
        };
        let left = h_flex()
            .gap(u(8.0))
            .min_w_0()
            .child(open)
            .child(
                text(self.name.clone().unwrap_or_else(|| "Velina".into()), 13.0, p.text)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis(),
            )
            .children(place.map(|place| text(place, 13.0, p.muted).flex_shrink_0()));
        let open_now = matches!(self.state, State::Open(_));
        let find = open_now.then(|| self.find_button(p, cx));
        let zoom = open_now.then(|| self.zoom_controls(p, cx));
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
                |window, _| window.remove_window(),
            ));
        TitleBar::new()
            .window_controls(false)
            .bg(p.title)
            .border_color(p.title)
            .h(u(38.0))
            .child(
                h_flex().size_full().justify_between().child(left).child(
                    h_flex()
                        .h_full()
                        .gap(u(8.0))
                        .flex_shrink_0()
                        .children(find)
                        .children(zoom)
                        .when(ours, |s| s.child(buttons)),
                ),
            )
    }
}

impl Velina {
    fn zoom_controls(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let app = cx.entity().downgrade();
        let button = |id: &'static str, name: &'static str, width: f32| {
            look::control(id, Role::Button, name, true, p)
                .h(u(28.0))
                .min_w(u(width))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                // Without this the press would also start moving the window.
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
        };
        let label: SharedString = match self.zoom {
            Zoom::Width => w.fit_width.into(),
            Zoom::Page => w.fit_page.into(),
            Zoom::Percent(scale) => format!("{:.0}%", scale * 100.0).into(),
        };
        let (out, fit, into) = (app.clone(), app.clone(), app);
        h_flex()
            .gap(u(2.0))
            .child(press(
                button("zoom-out", w.zoom_out, 28.0).child(icon("zoom-out", 18.0, p.text)),
                true,
                Some(w.zoom_out.into()),
                move |_, _, cx| {
                    // Nothing to do if the window is already gone.
                    let _ = out.update(cx, |app, cx| app.zoom_step(false, cx));
                },
            ))
            .child(press(
                button("zoom-fit", w.zoom_hint, 76.0).child(text(label, 13.0, p.text)),
                true,
                Some(w.zoom_hint.into()),
                move |_, _, cx| {
                    let _ = fit.update(cx, |app, cx| {
                        let next = if app.zoom == Zoom::Width {
                            Zoom::Page
                        } else {
                            Zoom::Width
                        };
                        app.set_zoom(next, cx);
                    });
                },
            ))
            .child(press(
                button("zoom-in", w.zoom_in, 28.0).child(icon("zoom-in", 18.0, p.text)),
                true,
                Some(w.zoom_in.into()),
                move |_, _, cx| {
                    let _ = into.update(cx, |app, cx| app.zoom_step(true, cx));
                },
            ))
            .into_any_element()
    }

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
        let unlock = press(
            look::control("unlock", Role::Button, w.unlock, true, p)
                .h(u(34.0))
                .px(u(18.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(p.fill)
                .hover(move |s| s.bg(p.fill_hover))
                .child(text(w.unlock, 14.0, gpui_kit::white())),
            true,
            None,
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.unlock(window, cx));
            },
        );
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
        self.lay_out(window);
        self.reading.new_frame();
        self.follow(cx);
        let body = match &self.state {
            State::Open(doc) => {
                let here = self.list.logical_scroll_top().item_ix;
                doc.look_at(here);
                self.forget_far(here, window, cx);
                let app = cx.entity();
                let pages = list(self.list.clone(), move |ix, window, cx| {
                    app.update(cx, |app, cx| app.page(ix, window, cx))
                })
                .size_full();
                let ears = self.ears(cx);
                let panel = self.reading.open.then(|| self.find_panel(p, cx));
                div()
                    .relative()
                    .size_full()
                    .child(pages)
                    .child(ears)
                    .children(panel)
                    .into_any_element()
            }
            State::Locked { wrong, .. } => self.locked(*wrong, p, cx),
            other => {
                let (words, ink) = match other {
                    State::Loading => (SharedString::from(w.loading), p.muted),
                    State::Trouble(why) => (why.clone(), p.warn),
                    _ => (SharedString::from(w.empty), p.muted),
                };
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(u(MARGIN))
                    .child(text(words, 15.0, ink))
                    .into_any_element()
            }
        };
        let bar = self.bar(window, cx);
        let height = look::line_height(cx);
        let root = div()
            .id("window")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(p.bg)
            .text_color(p.text)
            .line_height(height)
            .on_action(cx.listener(|app, _: &Open, window, cx| app.choose(window, cx)))
            .on_action(|_: &Quit, _, cx| cx.quit())
            .on_action(|_: &FullScreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|app, _: &PageDown, _, cx| {
                let by = app.list.viewport_bounds().size.height * 0.9;
                app.scroll(by, cx);
            }))
            .on_action(cx.listener(|app, _: &PageUp, _, cx| {
                let by = app.list.viewport_bounds().size.height * -0.9;
                app.scroll(by, cx);
            }))
            .on_action(cx.listener(|app, _: &LineDown, _, cx| app.scroll(px(48.0), cx)))
            .on_action(cx.listener(|app, _: &LineUp, _, cx| app.scroll(px(-48.0), cx)))
            .on_action(cx.listener(|app, _: &First, _, cx| app.jump(0, cx)))
            .on_action(cx.listener(|app, _: &Last, _, cx| {
                if let State::Open(doc) = &app.state {
                    let last = doc.pages.len().saturating_sub(1);
                    app.jump(last, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &PanLeft, _, cx| app.pan_by(px(-48.0), cx)))
            .on_action(cx.listener(|app, _: &PanRight, _, cx| app.pan_by(px(48.0), cx)))
            .on_action(cx.listener(|app, _: &ZoomIn, _, cx| app.zoom_step(true, cx)))
            .on_action(cx.listener(|app, _: &ZoomOut, _, cx| app.zoom_step(false, cx)))
            .on_action(cx.listener(|app, _: &ActualSize, _, cx| app.set_zoom(Zoom::Percent(1.0), cx)))
            .on_action(cx.listener(|app, _: &FitWidth, _, cx| app.set_zoom(Zoom::Width, cx)))
            .on_action(cx.listener(|app, _: &FitPage, _, cx| app.set_zoom(Zoom::Page, cx)))
            .on_action(cx.listener(|app, _: &Find, window, cx| app.open_find(window, cx)))
            .on_action(cx.listener(|app, _: &FindNext, _, cx| app.step_match(true, cx)))
            .on_action(cx.listener(|app, _: &FindPrevious, _, cx| app.step_match(false, cx)))
            .on_action(cx.listener(|app, _: &CopyText, _, cx| app.copy(cx)))
            .on_action(cx.listener(|app, _: &Dismiss, window, cx| app.dismiss(window, cx)))
            .child(bar)
            .child(div().flex_1().min_h_0().child(body))
            .child(look::drop_cover(w.drop, p));
        let app = cx.entity().downgrade();
        look::drop_zone(root, move |paths, window, cx| {
            // A drop opens the files as the dialog does.
            let _ = app.update(cx, |app, cx| app.take(paths, window, cx));
        })
    }
}
