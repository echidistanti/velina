//! The text of the pages: finding in it, selecting it with the mouse, copying it.

use super::{GAP, MARGIN, State, Velina};
use crate::document::{Document, Want};
use crate::i18n::words;
use crate::letters::Letters;
use crate::look::{self, Pal, icon, text, u};
use crate::notes::{self, Quad};
use crate::selection::{At, Selection, number, step};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, DispatchPhase, Entity, Focusable, HitboxBehavior, Hsla, ListOffset,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, ScrollEvent, SharedString,
    Subscription, Window, canvas, div, point, px,
};
use pdfcraft_render::PageText;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, mpsc};

/// No page gives more matches than this.
const MOST: usize = 1000;
/// Farther than this from the page on screen, the text of a page is kept small.
const CLOSE: usize = 12;

pub struct Reading {
    wants: Option<mpsc::Sender<Want>>,
    asked: HashSet<usize>,
    /// The text of the pages around the one on screen, and in small that of the others read so far.
    texts: HashMap<usize, Arc<PageText>>,
    far: HashMap<usize, Letters>,
    count: usize,
    field: Entity<InputState>,
    pub(super) query: String,
    matches: HashMap<usize, Vec<Range<usize>>>,
    current: Option<At>,
    selection: Option<Selection>,
    /// The letter where the drag started, while the button is down.
    anchor: Option<At>,
}

impl Reading {
    pub fn new(window: &mut Window, cx: &mut Context<Velina>) -> Self {
        Self {
            wants: None,
            asked: HashSet::new(),
            texts: HashMap::new(),
            far: HashMap::new(),
            count: 0,
            field: cx.new(|cx| InputState::new(window, cx).placeholder(words().find_hint)),
            query: String::new(),
            matches: HashMap::new(),
            current: None,
            selection: None,
            anchor: None,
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
        self.far.clear();
        self.count = 0;
        self.query.clear();
        self.matches.clear();
        self.current = None;
        self.selection = None;
        self.anchor = None;
        self.field.update(cx, |f, cx| f.set_value("", window, cx));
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

    /// Whether there is a letter at a point of a page.
    pub fn on_letter(&self, page: usize, [x, y]: [f32; 2]) -> bool {
        self.texts.get(&page).is_some_and(|text| text.glyph_at(x, y).is_some())
    }

    fn has(&self, page: usize) -> bool {
        self.texts.contains_key(&page) || self.far.contains_key(&page)
    }

    /// The text of a page, wherever it is.
    fn text(&self, page: usize) -> Option<Arc<PageText>> {
        let near = self.texts.get(&page).cloned();
        near.or_else(|| self.far.get(&page).map(|letters| Arc::new(letters.page())))
    }

    /// Makes small the text of the pages the reader has left behind, to be asked for again on coming back.
    pub fn keep_near(&mut self, here: usize) {
        for (page, text) in self.texts.extract_if(|page, _| page.abs_diff(here) > CLOSE) {
            self.far.insert(page, Letters::new(&text));
            self.asked.remove(&page);
        }
    }

    fn counts(&self) -> Vec<usize> {
        (0..self.count)
            .map(|page| self.matches.get(&page).map_or(0, Vec::len))
            .collect()
    }

    fn search_page(&mut self, page: usize) {
        if !self.query.is_empty()
            && let Some(text) = self.text(page)
        {
            let found = text.find_opts_limited(&self.query, false, false, MOST);
            if !found.is_empty() {
                self.matches.insert(page, found);
            }
        }
    }
}

impl Velina {
    /// The text of a page, asked for if it is not there yet.
    pub(super) fn text_for(&mut self, page: usize) -> Option<Arc<PageText>> {
        if !self.reading.has(page) {
            self.reading.want(page);
        }
        self.reading.text(page)
    }

    /// The lines of the text selected, page by page.
    pub(super) fn chosen(&self) -> Vec<(usize, Vec<Quad>)> {
        let Some(selection) = self.reading.selection else {
            return Vec::new();
        };
        (selection.from.0..=selection.to.0)
            .filter_map(|page| {
                let text = self.reading.text(page)?;
                let letters = selection.on_page(page, text.glyphs.len())?;
                Some((page, notes::quads(&text, letters)))
            })
            .filter(|(_, lines)| !lines.is_empty())
            .collect()
    }

    /// Starts reading the text of the file just opened.
    pub(super) fn read_text(&mut self, doc: &Document, turn: u64, cx: &mut Context<Self>) {
        let Some((wants, texts)) = doc.read_text() else {
            return;
        };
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
        self.reading.far.remove(&page);
        self.reading.texts.insert(page, text);
        self.reading.search_page(page);
        let here = self.here();
        self.reading.keep_near(here);
        // The first match may only now have come.
        if !self.reading.query.is_empty() && self.reading.current.is_none() {
            let from = self.here();
            // Not before the pages from here on have been read: an earlier one would be jumped to.
            let read_up_to_it = (from..=page).all(|p| self.reading.has(p));
            if page >= from && read_up_to_it && self.reading.matches.contains_key(&page) {
                self.reading.current = Some((page, 0));
                self.show_match();
            }
        }
        cx.notify();
    }

    /// Ctrl+F: to the field in the toolbar.
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(&self.state, State::Open(doc) if doc.has_text()) || self.presenting.is_some() {
            return;
        }
        self.reading.field.update(cx, |f, cx| f.focus(window, cx));
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.reading.field.read(cx).value().to_string();
        // The place to go back to is the one before the first letter.
        if self.reading.query.is_empty() && !query.is_empty() {
            self.leave();
        }
        self.reading.query = query;
        if !self.reading.query.is_empty()
            && let Some(wants) = &self.reading.wants
        {
            // With the thread gone there is nothing to do.
            let _ = wants.send(Want::All);
        }
        self.reading.matches.clear();
        self.reading.current = None;
        for page in 0..self.reading.count {
            self.reading.search_page(page);
        }
        let from = self.here();
        self.reading.current = step(&self.reading.counts(), None, from, true);
        self.show_match();
        cx.notify();
    }

    pub(super) fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let from = self.here();
        self.reading.current = step(&self.reading.counts(), self.reading.current, from, forward);
        self.show_match();
        cx.notify();
    }

    /// Brings the current match into view, a third of the way down.
    fn show_match(&mut self) {
        let Some((page, i)) = self.reading.current else {
            return;
        };
        let (Some(text), Some(found)) = (
            self.reading.text(page),
            self.reading.matches.get(&page).and_then(|m| m.get(i)),
        ) else {
            return;
        };
        let Some(&rect) = text.line_rects(found.clone()).first() else {
            return;
        };
        let State::Open(doc) = &self.state else {
            return;
        };
        let rect = doc.seen(page, rect);
        self.bring(page, rect);
    }

    /// Scrolls to a part of a page, a third of the way down.
    pub(super) fn bring(&mut self, page: usize, [x0, y0, x1, _]: [f32; 4]) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some(&(w, _)) = doc.pages.get(page) else {
            return;
        };
        let scale = f32::from(self.size(page).0) / w;
        // The page on the left of this one, if any, comes before it.
        let row = self.rows.of(page);
        let before = (self.rows.pages(row).start..page).fold(0.0, |sum, ix| sum + f32::from(self.size(ix).0));
        let (room_w, room_h) = (self.laid.0, self.laid.1);
        let down = (px(GAP + y0 * scale) - room_h * 0.33).max(px(0.0));
        self.list.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: down,
        });
        if self.max_pan > px(0.0) {
            let middle = px(MARGIN + before + (x0 + x1) * 0.5 * scale);
            self.pan = (middle - room_w * 0.5).max(px(0.0)).min(self.max_pan);
        }
    }

    /// Escape: leaves the field being filled, or the presentation, or the search, or full screen, or lets the selection go.
    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_dialog(window, cx) {
            return;
        }
        // A question before all the rest, which is under it.
        if self.close_print(window, cx)
            || (self.filling.asking && self.dismiss_form(window, cx))
            || self.dismiss_note(window, cx)
            || self.dismiss_form(window, cx)
            || self.dismiss_link(window, cx)
        {
            return;
        }
        if self.presenting.is_some() {
            self.cycle_screen(window, cx);
            return;
        }
        // Out of the field of the page number, which goes back to the page there is.
        if Focusable::focus_handle(self.page_field.read(cx), cx).is_focused(window) {
            self.focus.focus(window, cx);
            cx.notify();
            return;
        }
        let finding = Focusable::focus_handle(self.reading.field.read(cx), cx).is_focused(window);
        if finding || !self.reading.query.is_empty() {
            self.reading.field.update(cx, |f, cx| f.set_value("", window, cx));
            self.reading.query.clear();
            self.reading.matches.clear();
            self.reading.current = None;
            self.focus.focus(window, cx);
        } else if window.is_fullscreen() {
            // As the notice there says.
            window.toggle_fullscreen();
            self.notice = None;
        } else {
            self.reading.selection = None;
        }
        cx.notify();
    }

    pub(super) fn unselect(&mut self) {
        self.reading.selection = None;
    }

    pub(super) fn selecting(&self) -> bool {
        self.reading.selection.is_some()
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.reading.selection else {
            return;
        };
        let pages: Vec<String> = (selection.from.0..=selection.to.0)
            .filter_map(|page| {
                let text = self.reading.text(page)?;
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
        let (Some(letters), State::Open(doc)) = (self.reading.text(page), &self.state) else {
            return Vec::new();
        };
        let p = look::pal(cx);
        let mark = |rect: [f32; 4], color: Hsla, outlined: bool| {
            let [x0, y0, x1, y1] = doc.seen(page, rect);
            div()
                .absolute()
                .left(px(x0 * scale))
                .top(px(y0 * scale))
                .w(px((x1 - x0) * scale))
                .h(px((y1 - y0) * scale))
                .bg(color)
                // So that the one in hand is told from the others without its colour.
                .when(outlined, |s| s.border_1().border_color(gpui_kit::rgb(0xd9480f)))
                .into_any_element()
        };
        let mut marks = Vec::new();
        for (i, found) in self.reading.matches.get(&page).into_iter().flatten().enumerate() {
            // Over the white of the paper, whatever the theme.
            let current = self.reading.current == Some((page, i));
            let color = if current {
                gpui_kit::rgba(0xff8c0080)
            } else {
                gpui_kit::rgba(0xffd40055)
            };
            marks.extend(
                letters
                    .line_rects(found.clone())
                    .into_iter()
                    .map(|r| mark(r, color.into(), current)),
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
                    .map(|r| mark(r, p.fill.opacity(0.3), false)),
            );
        }
        marks
    }

    /// Where the pages of a row on screen are, worked out as `row` lays them out.
    pub(super) fn sheets(&self, row: usize) -> Option<Vec<(usize, Bounds<Pixels>)>> {
        let room = self.list.bounds_for_item(row)?;
        let sizes: Vec<_> = self.rows.pages(row).map(|ix| (ix, self.size(ix))).collect();
        let width = sizes.iter().fold(px(0.0), |sum, (_, size)| sum + size.0);
        let height = sizes.first()?.1.1;
        let centred = room.left() + (room.size.width - width) * 0.5;
        let (mut left, top) = if self.presenting.is_some() {
            (centred, room.top() + (room.size.height - height) * 0.5)
        } else {
            let spare = width + px(2.0 * MARGIN) - self.laid.0;
            let left = if spare > px(0.0) {
                room.left() + (px(MARGIN) - self.pan.min(spare))
            } else {
                centred
            };
            (left, room.top() + px(GAP))
        };
        let mut out = Vec::new();
        for (ix, (w, h)) in sizes {
            out.push((ix, Bounds::new(point(left, top), gpui_kit::size(w, h))));
            left += w;
        }
        Some(out)
    }

    /// The page and letter under a point of the window: the nearest letter of the nearest page on screen.
    fn letter_at(&self, at: Point<Pixels>) -> Option<At> {
        let (page, [x, y]) = self.point_at(at)?;
        Some((page, self.reading.texts.get(&page)?.nearest(x, y)?))
    }

    /// The nearest page on screen to a point of the window, and where on it that is, even past its edges.
    pub(super) fn point_at(&self, at: Point<Pixels>) -> Option<(usize, [f32; 2])> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let bottom = self.list.viewport_bounds().bottom();
        let away = |b: &Bounds<Pixels>| {
            let x = f32::from((b.left() - at.x).max(at.x - b.right()).max(px(0.0)));
            let y = f32::from((b.top() - at.y).max(at.y - b.bottom()).max(px(0.0)));
            x + y
        };
        let (page, bounds) = (self.list.logical_scroll_top().item_ix..self.rows.count())
            .map_while(|row| self.sheets(row))
            .take_while(|row| row.first().is_some_and(|(_, b)| b.top() < bottom))
            .flatten()
            .min_by(|a, b| away(&a.1).total_cmp(&away(&b.1)))?;
        let scale = f32::from(bounds.size.width) / doc.pages.get(page)?.0;
        let x = f32::from(at.x - bounds.left()) / scale;
        let y = f32::from(at.y - bounds.top()) / scale;
        Some((page, doc.unseen(page, (x, y)).into()))
    }

    /// Hears the wheel and the mouse over the pages, before the list does.
    pub(super) fn ears(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let app = cx.entity().downgrade();
        let laid = self.laid;
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                // The room changed since the pages were measured: measure them again.
                if bounds.size.width != laid.0 || bounds.size.height != laid.1 {
                    window.request_animation_frame();
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                // In all of these, nothing to do if the window is already gone.
                let wheel = app.clone();
                // Not under a menu, or under the column where it lies over the pages.
                let over = hitbox.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && over.should_handle_scroll(window) {
                        let _ = wheel.update(cx, |app, cx| app.wheeled(event, cx));
                    }
                });
                let (pinch, between) = (app.clone(), hitbox.clone());
                window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && between.should_handle_scroll(window) {
                        let _ = pinch.update(cx, |app, cx| app.pinched(event, cx));
                    }
                });
                let under = hitbox.clone();
                let down = app.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window)
                    {
                        let _ = down.update(cx, |app, cx| app.pressed(event, bounds, window, cx));
                    }
                });
                let menu = app.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Right && under.is_hovered(window)
                    {
                        let _ = menu.update(cx, |app, cx| app.open_pages_menu(event.position, window, cx));
                    }
                });
                let drag = app.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left) {
                        let _ = drag.update(cx, |app, cx| app.dragged(event.position, bounds, cx));
                    }
                });
                let up = app.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        let _ = up.update(cx, |app, cx| {
                            app.reading.anchor = None;
                            if app.held.take().is_some() {
                                cx.notify();
                            }
                            app.released_note(window, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        // Without a place of its own it would be laid out under the pages, past the window's edge.
        .top_0()
        .left_0()
        .size_full()
    }

    fn pressed(&mut self, event: &MouseDownEvent, view: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Open(_)) {
            return;
        }
        if self.hold(event.position, view, cx) {
            return;
        }
        // The column lies over the pages in a narrow window: done with it.
        if self.floating && self.side.is_some() {
            self.show_side(None, cx);
            return;
        }
        if self.press_note(event.position, window, cx) || self.press_form(event.position, window, cx) {
            return;
        }
        // So that Ctrl+C copies from the pages, not from the field to find.
        self.focus.focus(window, cx);
        // Or a link under the pointer would take the keyboard.
        window.prevent_default();
        let Some(at) = self.letter_at(event.position) else {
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
        if self.held.is_some() {
            self.pull(to, view, cx);
            return;
        }
        if self.drag_note(to, cx) {
            return;
        }
        let Some(anchor) = self.reading.anchor else {
            return;
        };
        // Dragging past an edge moves the pages along.
        if to.y > view.bottom() {
            self.list.scroll_by(px(24.0));
        } else if to.y < view.top() {
            self.list.scroll_by(px(-24.0));
        }
        if let Some(head) = self.letter_at(to) {
            for page in anchor.0.min(head.0)..=anchor.0.max(head.0) {
                self.reading.want(page);
            }
            if head != anchor || self.reading.selection.is_some() {
                self.reading.selection = Some(Selection::between(anchor, head));
                cx.notify();
            }
        }
    }

    /// The field to find, at the end of the toolbar, with what was found and the way through it.
    pub(super) fn find_box(&self, arrows: bool, wide: f32, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let r = &self.reading;
        let read_all = r.texts.len() + r.far.len() >= r.count;
        let counts = r.counts();
        let total: usize = counts.iter().sum();
        let status: Option<SharedString> = if r.query.is_empty() {
            None
        } else if read_all && r.texts.values().all(|t| t.is_empty()) && r.far.values().all(Letters::is_empty) {
            Some(w.no_text.into())
        } else if let Some(current) = r.current {
            // The dots say that there are pages still to read.
            let more = if read_all { "" } else { "…" };
            Some(format!("{} / {total}{more}", number(&counts, current)).into())
        } else if read_all {
            Some(w.no_match.into())
        } else {
            Some("…".into())
        };
        let field = Input::new(&r.field)
            .aria_label(w.find)
            .px(u(8.0))
            .py(px(0.0))
            .rounded(px(10.0))
            .bg(p.field)
            .prefix(icon("find", 16.0, p.muted).flex_shrink_0())
            .cleanable(true)
            .text_size(u(13.0));
        h_flex()
            .min_w_0()
            .gap(u(2.0))
            .child(div().w(u(wide)).min_w(u(80.0)).child(Styled::h(field, u(34.0))))
            .children(status.map(|status| text(status, 12.0, p.muted).px(u(4.0)).flex_shrink_0()))
            .when(arrows, |s| {
                s.child(
                    h_flex()
                        .h(u(34.0))
                        .px(u(1.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(p.soft)
                        .child(
                            self.pill("previous", "up", w.previous, None, true, p, cx, |app, _, cx| {
                                app.step_match(false, cx)
                            }),
                        )
                        .child(self.pill("next", "down", w.next, None, true, p, cx, |app, _, cx| {
                            app.step_match(true, cx)
                        })),
                )
            })
            .into_any_element()
    }
}
