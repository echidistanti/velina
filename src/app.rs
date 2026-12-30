//! The window: one bar at the top and the pages under it, one after the other.

use crate::document::{Document, Drawn, NEAR};
use crate::i18n::{Words, words};
use crate::look::{self, Caption, caption_button, icon, pal, press, text, u};
use gpui_kit::component::{TitleBar, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Decorations, FocusHandle, KeyBinding, ListAlignment, ListOffset, ListState,
    PathPromptOptions, Pixels, RenderImage, Role, SharedString, Window, div, img, list, px,
};
use pdfcraft_render::OpenError;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

gpui_kit::actions!(
    velina,
    [Open, Quit, FullScreen, PageDown, PageUp, LineDown, LineUp, First, Last]
);

const CONTEXT: &str = "Velina";
/// Room on each side of a page, and between two pages.
const MARGIN: f32 = 24.0;
const GAP: f32 = 12.0;

pub fn bind_keys(cx: &mut App) {
    let here = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-o", Open, here),
        KeyBinding::new("ctrl-q", Quit, here),
        KeyBinding::new("f11", FullScreen, here),
        KeyBinding::new("pagedown", PageDown, here),
        KeyBinding::new("space", PageDown, here),
        KeyBinding::new("pageup", PageUp, here),
        KeyBinding::new("shift-space", PageUp, here),
        KeyBinding::new("down", LineDown, here),
        KeyBinding::new("up", LineUp, here),
        KeyBinding::new("home", First, here),
        KeyBinding::new("end", Last, here),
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
    /// The width of the pages as last laid out, in points of the screen.
    width: Pixels,
    /// Counts the files opened here, so that late answers about an old one are dropped.
    turn: u64,
}

impl Velina {
    pub fn new(path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            words: words(),
            focus,
            state: State::Empty,
            name: None,
            list: ListState::new(0, ListAlignment::Top, px(600.0)),
            pages: HashMap::new(),
            width: px(0.0),
            turn: 0,
        };
        if let Some(path) = path {
            this.load(path, window, cx);
        }
        this
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        for (_, page) in self.pages.drain() {
            if let Some((_, picture)) = page.picture {
                cx.drop_image(picture, Some(window));
            }
        }
        self.state = State::Loading;
        self.list.reset(0);
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        window.set_window_title(&format!("{name} – Velina"));
        self.name = Some(name);
        let (tx, rx) = async_channel::unbounded::<Drawn>();
        let opening = cx.background_executor().spawn(async move { Document::open(&path, tx) });
        cx.spawn(async move |this, cx| {
            let opened = opening.await;
            let going = this.update(cx, |app, cx| {
                if app.turn != turn {
                    return false;
                }
                match opened {
                    Ok(doc) => {
                        app.list.reset(doc.pages.len());
                        app.state = State::Open(doc);
                    }
                    Err(OpenError::NeedsPassword | OpenError::WrongPassword) => {
                        app.state = State::Trouble(app.words.password.into());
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
        if matches!(self.state, State::Empty | State::Trouble(_))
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
        let width = self.width;
        let height = width * (h / w);
        let wanted = (f32::from(width) * window.scale_factor()).round().max(1.0) as u32;
        let page = self.pages.entry(ix).or_default();
        let have = page.picture.as_ref().map(|(at, _)| *at);
        if have != Some(wanted) && page.asked != Some(wanted) && page.failed != Some(wanted) {
            page.asked = Some(wanted);
            doc.ask(ix, wanted);
        }
        let sheet = div()
            .w(width)
            .h(height)
            .bg(gpui_kit::white())
            .shadow_md()
            .when_some(page.picture.as_ref(), |s, (_, picture)| {
                s.child(img(picture.clone()).size_full())
            })
            .when(page.failed == Some(wanted), |s| {
                s.flex().items_center().justify_center().child(text("⚠", 32.0, p.warn))
            });
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt(px(GAP))
            .child(sheet)
            .into_any_element()
    }

    /// Lets go of the pictures of the pages far from the one on screen.
    fn forget_far(&mut self, here: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.retain(|&ix, page| {
            let near = ix.abs_diff(here) <= NEAR;
            if !near && let Some((_, picture)) = page.picture.take() {
                cx.drop_image(picture, Some(window));
            }
            near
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
                h_flex()
                    .size_full()
                    .justify_between()
                    .child(left)
                    .when(ours, |s| s.child(buttons)),
            )
    }
}

impl Render for Velina {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let w = self.words;
        // The pages are as wide as the list, known from the last layout, or else about as wide as the window.
        let mut room = self.list.viewport_bounds().size.width;
        if room <= px(0.0) {
            room = window.viewport_size().width - px(look::SHADOW);
        }
        let width = (room - px(2.0 * MARGIN)).max(px(100.0));
        if width != self.width {
            self.width = width;
            self.list.remeasure();
        }
        let body = match &self.state {
            State::Open(doc) => {
                let here = self.list.logical_scroll_top().item_ix;
                doc.look_at(here);
                self.forget_far(here, window, cx);
                let app = cx.entity();
                list(self.list.clone(), move |ix, window, cx| {
                    app.update(cx, |app, cx| app.page(ix, window, cx))
                })
                .size_full()
                .into_any_element()
            }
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
