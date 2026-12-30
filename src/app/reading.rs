//! The text of the pages: finding in it, selecting it with the mouse, copying it.

use super::{GAP, MARGIN, State, Velina};
use crate::document::{Document, Want};
use crate::i18n::words;
use crate::look::{self, Pal, icon, press, text, u};
use crate::selection::{At, Selection, number, step};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, DispatchPhase, Entity, HitboxBehavior, Hsla, ListOffset, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, ScrollEvent, SharedString, Subscription, Window,
    canvas, div, px,
};
use pdfcraft_render::PageText;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

/// No page gives more matches than this.
const MOST: usize = 1000;

/// Each page painted: which one, and where.
type Frames = Rc<RefCell<Vec<(usize, Bounds<Pixels>)>>>;

pub struct Reading {
    wants: Option<mpsc::Sender<Want>>,
    asked: HashSet<usize>,
    texts: HashMap<usize, Arc<PageText>>,
    count: usize,
    /// Whether the panel to find is shown.
    pub open: bool,
    field: Entity<InputState>,
    query: String,
    matches: HashMap<usize, Vec<Range<usize>>>,
    current: Option<At>,
    selection: Option<Selection>,
    /// The letter where the drag started, while the button is down.
    anchor: Option<At>,
    /// Where the pages on screen are, noted as they are painted.
    frames: Frames,
}

impl Reading {
    pub fn new(window: &mut Window, cx: &mut Context<Velina>) -> Self {
        Self {
            wants: None,
            asked: HashSet::new(),
            texts: HashMap::new(),
            count: 0,
            open: false,
            field: cx.new(|cx| InputState::new(window, cx).placeholder(words().find_hint)),
            query: String::new(),
            matches: HashMap::new(),
            current: None,
            selection: None,
            anchor: None,
            frames: Rc::default(),
        }
    }

    pub fn watch(&self, window: &mut Window, cx: &mut Context<Velina>) -> Subscription {
        cx.subscribe_in(&self.field, window, |app, _, e: &InputEvent, _, cx| match e {
            InputEvent::Change => app.search(cx),
            InputEvent::PressEnter { shift, .. } => app.step_match(!*shift, cx),
            _ => {}
        })
    }

    /// Forgets the file that was open.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Velina>) {
        self.wants = None;
        self.asked.clear();
        self.texts.clear();
        self.count = 0;
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.current = None;
        self.selection = None;
        self.anchor = None;
        self.field.update(cx, |f, cx| f.set_value("", window, cx));
    }

    pub fn new_frame(&self) {
        self.frames.borrow_mut().clear();
    }

    /// Asks for the text of a page on screen, once.
    pub fn want(&mut self, page: usize) {
        if let Some(wants) = &self.wants
            && self.asked.insert(page)
        {
            // With the thread gone there is nothing to do.
            let _ = wants.send(Want::Page(page));
        }
    }

    fn counts(&self) -> Vec<usize> {
        (0..self.count)
            .map(|page| self.matches.get(&page).map_or(0, Vec::len))
            .collect()
    }

    fn search_page(&mut self, page: usize) {
        if let Some(text) = self.texts.get(&page)
            && !self.query.is_empty()
        {
            let found = text.find_opts_limited(&self.query, false, false, MOST);
            if !found.is_empty() {
                self.matches.insert(page, found);
            }
        }
    }

    /// The page and letter under a point of the window: the nearest letter of the nearest page on screen.
    fn letter_at(&self, at: Point<Pixels>, sizes: &[(f32, f32)]) -> Option<At> {
        let frames = self.frames.borrow();
        let away = |b: &Bounds<Pixels>| f32::from((b.top() - at.y).max(at.y - b.bottom()).max(px(0.0)));
        let &(page, bounds) = frames.iter().min_by(|a, b| away(&a.1).total_cmp(&away(&b.1)))?;
        let scale = f32::from(bounds.size.width) / sizes.get(page)?.0;
        let x = f32::from(at.x - bounds.left()) / scale;
        let y = f32::from(at.y - bounds.top()) / scale;
        Some((page, self.texts.get(&page)?.nearest(x, y)?))
    }
}

impl Velina {
    /// Starts reading the text of the file just opened.
    pub(super) fn read_text(&mut self, doc: &Document, turn: u64, cx: &mut Context<Self>) {
        let (wants, texts) = doc.read_text();
        self.reading.wants = Some(wants);
        self.reading.count = doc.pages.len();
        cx.spawn(async move |this, cx| {
            while let Ok((page, text)) = texts.recv().await {
                let going = this.update(cx, |app, cx| {
                    if app.turn == turn {
                        app.got_text(page, text, cx);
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

    fn got_text(&mut self, page: usize, text: Arc<PageText>, cx: &mut Context<Self>) {
        self.reading.texts.insert(page, text);
        self.reading.search_page(page);
        // The first match may only now have come.
        if self.reading.open && self.reading.current.is_none() {
            let from = self.list.logical_scroll_top().item_ix;
            // Not before the pages from here on have been read: an earlier one would be jumped to.
            let read_up_to_it = (from..=page).all(|p| self.reading.texts.contains_key(&p));
            if page >= from && read_up_to_it && self.reading.matches.contains_key(&page) {
                self.reading.current = Some((page, 0));
                self.show_match();
            }
        }
        cx.notify();
    }

    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Open(_)) {
            return;
        }
        self.reading.open = true;
        if let Some(wants) = &self.reading.wants {
            // With the thread gone there is nothing to do.
            let _ = wants.send(Want::All);
        }
        self.reading.field.update(cx, |f, cx| f.focus(window, cx));
        self.search(cx);
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.reading.field.read(cx).value().to_string();
        self.reading.query = query;
        self.reading.matches.clear();
        self.reading.current = None;
        for page in 0..self.reading.count {
            self.reading.search_page(page);
        }
        let from = self.list.logical_scroll_top().item_ix;
        self.reading.current = step(&self.reading.counts(), None, from, true);
        self.show_match();
        cx.notify();
    }

    pub(super) fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.reading.open {
            return;
        }
        let from = self.list.logical_scroll_top().item_ix;
        self.reading.current = step(&self.reading.counts(), self.reading.current, from, forward);
        self.show_match();
        cx.notify();
    }

    /// Brings the current match into view, a third of the way down.
    fn show_match(&mut self) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some((page, i)) = self.reading.current else {
            return;
        };
        let (Some(&(w, h)), Some(text), Some(found)) = (
            doc.pages.get(page),
            self.reading.texts.get(&page),
            self.reading.matches.get(&page).and_then(|m| m.get(i)),
        ) else {
            return;
        };
        let Some(&[x0, y0, x1, _]) = text.line_rects(found.clone()).first() else {
            return;
        };
        let scale = f32::from(self.size(w, h).0) / w;
        let (room_w, room_h) = (self.laid.0, self.laid.1);
        let down = (px(GAP + y0 * scale) - room_h * 0.33).max(px(0.0));
        self.list.scroll_to(ListOffset {
            item_ix: page,
            offset_in_item: down,
        });
        if self.max_pan > px(0.0) {
            let middle = px(MARGIN + (x0 + x1) * 0.5 * scale);
            self.pan = (middle - room_w * 0.5).max(px(0.0)).min(self.max_pan);
        }
    }

    /// Escape: closes the panel to find, or else lets the selection go.
    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading.open {
            self.reading.open = false;
            self.reading.matches.clear();
            self.reading.current = None;
            self.focus.focus(window, cx);
        } else {
            self.reading.selection = None;
        }
        cx.notify();
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.reading.selection else {
            return;
        };
        let pages: Vec<String> = (selection.from.0..=selection.to.0)
            .filter_map(|page| {
                let text = self.reading.texts.get(&page)?;
                let letters = selection.on_page(page, text.glyphs.len())?;
                Some(text.text_of(letters))
            })
            .collect();
        if !pages.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(pages.join("\n")));
        }
    }

    /// The highlights of a page, over its picture.
    pub(super) fn marks(&self, page: usize, scale: f32, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(letters) = self.reading.texts.get(&page) else {
            return Vec::new();
        };
        let p = look::pal(cx);
        let mark = |[x0, y0, x1, y1]: [f32; 4], color: Hsla| {
            div()
                .absolute()
                .left(px(x0 * scale))
                .top(px(y0 * scale))
                .w(px((x1 - x0) * scale))
                .h(px((y1 - y0) * scale))
                .bg(color)
                .into_any_element()
        };
        let mut marks = Vec::new();
        for (i, found) in self.reading.matches.get(&page).into_iter().flatten().enumerate() {
            // Over the white of the paper, whatever the theme.
            let color = if self.reading.current == Some((page, i)) {
                gpui_kit::rgba(0xff8c0080)
            } else {
                gpui_kit::rgba(0xffd40055)
            };
            marks.extend(
                letters
                    .line_rects(found.clone())
                    .into_iter()
                    .map(|r| mark(r, color.into())),
            );
        }
        if let Some(range) = self
            .reading
            .selection
            .and_then(|s| s.on_page(page, letters.glyphs.len()))
        {
            marks.extend(
                letters
                    .line_rects(range)
                    .into_iter()
                    .map(|r| mark(r, p.fill.opacity(0.3))),
            );
        }
        marks
    }

    /// Notes where a page is painted, to know what the mouse is on.
    pub(super) fn frame(&self, page: usize) -> impl IntoElement + use<> {
        let frames = self.reading.frames.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, _, _| frames.borrow_mut().push((page, bounds)),
        )
        .absolute()
        .size_full()
    }

    /// Hears the wheel and the mouse over the pages, before the list does.
    pub(super) fn ears(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let app = cx.entity().downgrade();
        canvas(
            // Under the panel to find, the pages do not feel the mouse.
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                // In all of these, nothing to do if the window is already gone.
                let wheel = app.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && bounds.contains(&event.position) {
                        let _ = wheel.update(cx, |app, cx| app.wheeled(event, cx));
                    }
                });
                let down = app.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window)
                    {
                        let _ = down.update(cx, |app, cx| app.pressed(event, window, cx));
                    }
                });
                let drag = app.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left) {
                        let _ = drag.update(cx, |app, cx| app.dragged(event.position, bounds, cx));
                    }
                });
                let up = app.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        let _ = up.update(cx, |app, _| app.reading.anchor = None);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        // So that Ctrl+C copies from the pages, not from the field to find.
        self.focus.focus(window, cx);
        let Some(at) = self.reading.letter_at(event.position, &doc.pages) else {
            self.reading.selection = None;
            cx.notify();
            return;
        };
        let letters = self.reading.texts.get(&at.0);
        let whole = match event.click_count {
            1 => None,
            2 => letters.and_then(|t| t.word_at(at.1)),
            _ => letters.and_then(|t| t.line_at(at.1)),
        };
        // A single press only marks where a drag would start.
        self.reading.selection = whole.map(|(a, b)| Selection::between((at.0, a), (at.0, b)));
        self.reading.anchor = whole.is_none().then_some(at);
        cx.notify();
    }

    fn dragged(&mut self, to: Point<Pixels>, view: Bounds<Pixels>, cx: &mut Context<Self>) {
        let (Some(anchor), State::Open(doc)) = (self.reading.anchor, &self.state) else {
            return;
        };
        // Dragging past an edge moves the pages along.
        if to.y > view.bottom() {
            self.list.scroll_by(px(24.0));
        } else if to.y < view.top() {
            self.list.scroll_by(px(-24.0));
        }
        if let Some(head) = self.reading.letter_at(to, &doc.pages) {
            for page in anchor.0.min(head.0)..=anchor.0.max(head.0) {
                self.reading.want(page);
            }
            if head != anchor || self.reading.selection.is_some() {
                self.reading.selection = Some(Selection::between(anchor, head));
                cx.notify();
            }
        }
    }

    pub(super) fn find_button(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let name = self.words.find;
        self.small_button("find", "find", name, p, cx, |app, window, cx| app.open_find(window, cx))
    }

    fn small_button(
        &self,
        id: &'static str,
        image: &'static str,
        name: &'static str,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        press(
            look::control(id, Role::Button, name, true, p)
                .size(u(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                // Without this a press in the bar would also start moving the window.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(icon(image, 18.0, p.text)),
            true,
            Some(name.into()),
            move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| act(app, window, cx));
            },
        )
        .into_any_element()
    }

    /// The panel to find, in the corner over the pages.
    pub(super) fn find_panel(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let r = &self.reading;
        let read_all = r.texts.len() >= r.count;
        let counts = r.counts();
        let total: usize = counts.iter().sum();
        let status: SharedString = if read_all && r.texts.values().all(|t| t.is_empty()) {
            w.no_text.into()
        } else if r.query.is_empty() {
            "".into()
        } else if let Some(current) = r.current {
            // The dots say that there are pages still to read.
            let more = if read_all { "" } else { "…" };
            format!("{} / {total}{more}", number(&counts, current)).into()
        } else if read_all {
            w.no_match.into()
        } else {
            "…".into()
        };
        let field = Input::new(&r.field)
            .aria_label(w.find_hint)
            .px(u(8.0))
            .py(px(0.0))
            .rounded(px(6.0))
            .bg(p.field)
            .text_size(u(13.0));
        h_flex()
            .id("find-panel")
            .occlude()
            .absolute()
            .top(u(8.0))
            .right(u(16.0))
            .gap(u(4.0))
            .p(u(6.0))
            .rounded(u(10.0))
            .bg(p.title)
            .shadow_lg()
            .child(div().w(u(200.0)).child(Styled::h(field, u(30.0))))
            .child(div().min_w(u(56.0)).px(u(4.0)).child(text(status, 12.0, p.muted)))
            .child(self.small_button("previous", "up", w.previous, p, cx, |app, _, cx| {
                app.step_match(false, cx)
            }))
            .child(self.small_button("next", "down", w.next, p, cx, |app, _, cx| app.step_match(true, cx)))
            .child(
                self.small_button("close-find", "close", w.dismiss_find, p, cx, |app, window, cx| {
                    app.dismiss(window, cx)
                }),
            )
            .into_any_element()
    }
}
