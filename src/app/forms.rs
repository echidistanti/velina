//! Filling the form of a PDF on its pages; and, for the notes too, undoing and saving.

use super::*;
use crate::draft::{Barred, Copy, Draft, Refusal, Spot, Stamp, Unsaved, beside, letters};
use crate::look::{control, icon};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{Bounds, DismissEvent, Div, Focusable, MouseButton, Point, Toggled, anchored, deferred, point};
use pdfcraft_forms::{Field, FieldKind, FieldValue, flags};
use std::path::Path;

/// How many changes can be undone.
const UNDONE: usize = 50;

/// Where the text of a field is typed.
enum Editor {
    Line(Entity<InputState>),
    Lines(Entity<TextareaState>),
}

impl Editor {
    fn text(&self, cx: &App) -> String {
        match self {
            Self::Line(state) => state.read(cx).value().to_string(),
            Self::Lines(state) => state.read(cx).value().to_string(),
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(state) => state.update(cx, |s, cx| s.focus(window, cx)),
            Self::Lines(state) => state.update(cx, |s, cx| s.focus(window, cx)),
        }
    }

    fn focused(&self, window: &Window, cx: &App) -> bool {
        match self {
            Self::Line(state) => Focusable::focus_handle(state.read(cx), cx).is_focused(window),
            Self::Lines(state) => Focusable::focus_handle(state.read(cx), cx).is_focused(window),
        }
    }
}

/// Written, and shown over the page until the page is drawn with it.
struct Settling {
    page: usize,
    spot: usize,
    edition: u32,
    text: SharedString,
}

/// A change that can be undone, or done again.
struct Step {
    number: u32,
    /// All that was written, on the other side of the change.
    draft: Draft,
    /// The pages that look different.
    pages: Vec<usize>,
}

pub struct Filling {
    /// On the field one is at, when nothing is being typed in it. The Tab key comes into the form through it.
    pub focus: FocusHandle,
    /// On the first answer to the question before closing.
    ask: FocusHandle,
    at: Option<usize>,
    /// The field the Tab key would start from.
    entry: Option<usize>,
    editor: Option<Editor>,
    /// Hears the editor, or the menu.
    hearing: Option<Subscription>,
    menu: Option<(Point<Pixels>, Entity<PopupMenu>)>,
    error: Option<SharedString>,
    settling: Vec<Settling>,
    /// How many times each page has changed.
    editions: HashMap<usize, u32>,
    /// What is written after each change has a number of its own: the one it has now, the one last saved, and the last given.
    edits: u32,
    saved: u32,
    given: u32,
    /// The changes to undo, and to do again.
    before: Vec<Step>,
    after: Vec<Step>,
    /// The question before closing is on screen.
    asking: bool,
    /// The window closes once the copy is saved.
    closing: bool,
    saving: bool,
}

impl Filling {
    pub fn new(cx: &mut Context<Velina>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            ask: cx.focus_handle().tab_stop(true),
            at: None,
            entry: None,
            editor: None,
            hearing: None,
            menu: None,
            error: None,
            settling: Vec::new(),
            editions: HashMap::new(),
            edits: 0,
            saved: 0,
            given: 0,
            before: Vec::new(),
            after: Vec::new(),
            asking: false,
            closing: false,
            saving: false,
        }
    }

    pub fn edition(&self, page: usize) -> u32 {
        self.editions.get(&page).copied().unwrap_or(0)
    }

    /// The page is drawn with what was written in it up to there.
    pub fn settled(&mut self, page: usize, edition: u32) {
        self.settling.retain(|s| s.page != page || s.edition > edition);
    }
}

/// What a field is called: how its maker explains it, or else the end of its name.
fn called(field: &Field) -> SharedString {
    let name = field.name.rsplit('.').next().unwrap_or_default();
    field.tooltip.clone().unwrap_or_else(|| name.to_owned()).into()
}

fn typed_in(field: &Field) -> bool {
    field.kind == FieldKind::Text
}

/// The size of the letters on screen, near that of the page.
fn size_of(field: &Field, spot: &Spot, scale: f32) -> Pixels {
    let tall = spot.rect[3] - spot.rect[1];
    let own = if field.has(flags::MULTILINE) {
        12.0
    } else {
        (tall * 0.7).min(12.0)
    };
    px((letters(field).unwrap_or(own) * scale).max(6.0))
}

impl Velina {
    /// Says if the form of a file just opened is not to be filled.
    pub(super) fn tell_form(&mut self, doc: &Document, cx: &mut Context<Self>) {
        match doc.barred {
            Some(Barred::Dynamic) => self.tell(self.words.form_dynamic, cx),
            Some(Barred::Forbidden) => self.tell(self.words.form_forbidden, cx),
            None => {}
        }
    }

    /// Whether something is written that no file has.
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        self.filling.edits != self.filling.saved || self.typed(cx).is_some() || self.noting_now(cx)
    }

    /// Whether what is written goes in a copy, and not in the file being read.
    fn needs_copy(&self) -> bool {
        // A copy made here is written over again.
        !self.copied
            && matches!(&self.state, State::Open(doc) if doc.draft.as_ref().is_none_or(|d| d.filled || d.signed))
    }

    /// What is being typed, if it is not what the field has already.
    fn typed(&self, cx: &App) -> Option<(usize, String)> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let (at, form) = (self.filling.at?, doc.form()?);
        let text = self.filling.editor.as_ref()?.text(cx);
        (text != form.text(at)).then_some((at, text))
    }

    /// Whether the keyboard is on the form.
    fn on_form(&self, window: &Window, cx: &App) -> bool {
        self.filling.focus.is_focused(window) || self.filling.editor.as_ref().is_some_and(|e| e.focused(window, cx))
    }

    fn spot_bounds(&self, ix: usize) -> Option<Bounds<Pixels>> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let (spot, _) = doc.form()?.at(ix)?;
        self.bounds_of(spot.page, spot.rect)
    }

    /// Where a part of a page is in the window, if its row is laid out.
    pub(super) fn bounds_of(&self, page: usize, rect: [f32; 4]) -> Option<Bounds<Pixels>> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let sheets = self.sheets(self.rows.of(page))?;
        let (_, sheet) = sheets.into_iter().find(|(ix, _)| *ix == page)?;
        let scale = f32::from(sheet.size.width) / doc.pages.get(page)?.0;
        let [x0, y0, x1, y1] = doc.seen(page, rect).map(|v| px(v * scale));
        let from = sheet.origin + point(x0, y0);
        Some(Bounds::new(from, gpui_kit::size(x1 - x0, y1 - y0)))
    }

    /// The field under a point of the window.
    pub(super) fn spot_under(&self, at: Point<Pixels>) -> Option<usize> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        if self.presenting.is_some() {
            return None;
        }
        let spots = &doc.form()?.spots;
        let bottom = self.list.viewport_bounds().bottom();
        let (page, _) = (self.list.logical_scroll_top().item_ix..self.rows.count())
            .map_while(|row| self.sheets(row))
            .take_while(|row| row.first().is_some_and(|(_, b)| b.top() < bottom))
            .flatten()
            .find(|(_, sheet)| sheet.contains(&at))?;
        let first = spots.partition_point(|s| s.page < page);
        // The last drawn is the one on top.
        (first..spots.len())
            .take_while(|&ix| spots[ix].page == page)
            .filter(|&ix| self.spot_bounds(ix).is_some_and(|b| b.contains(&at)))
            .last()
    }

    /// The mouse went down on the pages: whether the form has taken it.
    pub(super) fn press_form(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.spot_under(at) else {
            // Elsewhere: done with the field, unless what is in it will not do.
            let left = self.leave_field(window, cx);
            if !left {
                window.prevent_default();
            }
            return !left;
        };
        if self.filling.at == Some(ix) && self.filling.editor.is_some() {
            // For the editor, to put the caret there.
            return true;
        }
        if self.enter(ix, window, cx) {
            self.act(ix, window, cx);
        }
        // Or the window would take the keyboard back from the field.
        window.prevent_default();
        true
    }

    /// Goes to a field, and to its text if it has any. Not if the one before will not do.
    fn enter(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.commit(window, cx) {
            return false;
        }
        self.filling.at = Some(ix);
        self.show_spot(ix);
        self.filling.focus.focus(window, cx);
        self.edit(ix, window, cx);
        cx.notify();
        true
    }

    /// The Tab key came into the form.
    pub(super) fn enter_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filling.at.is_none()
            && let Some(ix) = self.filling.entry
        {
            self.enter(ix, window, cx);
        }
    }

    pub(super) fn step_field(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let (Some(at), Some(form)) = (self.filling.at, doc.form()) else {
            return;
        };
        let to = if forward {
            Some(at + 1).filter(|&ix| ix < form.spots.len())
        } else {
            at.checked_sub(1)
        };
        match to {
            Some(ix) => {
                self.enter(ix, window, cx);
            }
            None => {
                self.leave_field(window, cx);
            }
        }
    }

    /// Space or Enter on the field one is at.
    pub(super) fn press_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.filling.at {
            self.edit(ix, window, cx);
            self.act(ix, window, cx);
        }
    }

    /// Opens the text of a field, if text is what it has.
    fn edit(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some((form, (_, field))) = doc.form().and_then(|form| Some((form, form.at(ix)?))) else {
            return;
        };
        if typed_in(field) {
            self.open_editor(form.text(ix), field.flags, field.max_len, window, cx);
        }
    }

    fn open_editor(
        &mut self,
        text: String,
        kind: u32,
        most: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = if kind & flags::MULTILINE != 0 {
            Editor::Lines(cx.new(|cx| TextareaState::new(window, cx).default_value(text)))
        } else {
            let state = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(kind & flags::PASSWORD != 0)
                    .validate(move |text, _| most.is_none_or(|most| text.chars().count() <= most))
                    .default_value(text)
            });
            let heard = cx.subscribe_in(&state, window, |app, _, e: &InputEvent, window, cx| match e {
                InputEvent::PressEnter { .. } => {
                    app.commit(window, cx);
                }
                InputEvent::Change => app.filling.error = None,
                _ => {}
            });
            self.filling.hearing = Some(heard);
            Editor::Line(state)
        };
        editor.focus(window, cx);
        self.filling.editor = Some(editor);
        self.filling.error = None;
        cx.notify();
    }

    /// Writes what was typed in the field. If it will not do the editor stays, and says why.
    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.settle_notes(window, cx);
        if let Some((at, text)) = self.typed(cx)
            && let Err(why) = self.write(at, FieldValue::Text(text), window, cx)
        {
            self.filling.error = Some(why);
            if let Some(editor) = &self.filling.editor {
                editor.focus(window, cx);
            }
            cx.notify();
            return false;
        }
        self.close_editor(window, cx);
        true
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The keyboard may be elsewhere already, as in the field to find.
        let here = self.on_form(window, cx);
        if self.filling.editor.take().is_some() {
            self.filling.hearing = None;
            self.filling.error = None;
            if here {
                self.filling.focus.focus(window, cx);
            }
            cx.notify();
        }
    }

    /// Done with the form, for now: whether it could be.
    pub(super) fn leave_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.settle_notes(window, cx);
        if self.filling.at.is_none() {
            return true;
        }
        if !self.commit(window, cx) {
            return false;
        }
        if self.on_form(window, cx) {
            self.focus.focus(window, cx);
        }
        self.filling.at = None;
        cx.notify();
        true
    }

    /// Escape on the form: what was typed is kept if it will do, and either way one is out of the field.
    pub(super) fn dismiss_form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.filling.asking {
            self.filling.asking = false;
            self.focus.focus(window, cx);
            cx.notify();
            return true;
        }
        if !self.on_form(window, cx) {
            return false;
        }
        if !self.leave_field(window, cx) {
            self.close_editor(window, cx);
            self.leave_field(window, cx);
        }
        true
    }

    /// A field out of sight does not keep the keyboard: its page is not even laid out.
    pub(super) fn follow_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some(form) = doc.form() else {
            return;
        };
        let here = self.page_seen();
        self.filling.entry = Some(form.spots.partition_point(|s| s.page < here)).filter(|&ix| ix < form.spots.len());
        let Some((spot, _)) = self.filling.at.and_then(|at| form.at(at)) else {
            return;
        };
        if !self.in_view(self.rows.of(spot.page)) && self.on_form(window, cx) && !self.leave_field(window, cx) {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn in_view(&self, row: usize) -> bool {
        let top = self.list.logical_scroll_top();
        let by = self.tops.get(top.item_ix).copied().unwrap_or(0.0) + f32::from(top.offset_in_item);
        match (self.tops.get(row), self.tops.get(row + 1)) {
            (Some(&from), Some(&to)) => to > by && from < by + f32::from(self.laid.1),
            _ => false,
        }
    }

    /// Brings a field into view, if it is not there already.
    fn show_spot(&mut self, ix: usize) {
        if let State::Open(doc) = &self.state
            && let Some((spot, _)) = doc.form().and_then(|form| form.at(ix))
        {
            let (page, rect) = (spot.page, spot.rect);
            self.show(page, rect);
        }
    }

    /// Brings a part of a page into view, if it is not there already.
    pub(super) fn show(&mut self, page: usize, rect: [f32; 4]) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let turned = doc.seen(page, rect);
        let view = self.list.viewport_bounds();
        let seen = self.bounds_of(page, rect).is_some_and(|b| {
            b.top() >= view.top() && b.bottom() <= view.bottom() && b.left() >= view.left() && b.right() <= view.right()
        });
        if !seen {
            self.bring(page, turned);
        }
    }

    /// Presses a box or a button, or opens the choices.
    fn act(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some((form, (_, field))) = doc.form().and_then(|form| Some((form, form.at(ix)?))) else {
            return;
        };
        match field.kind {
            FieldKind::CheckBox | FieldKind::Radio => {
                if let Some(value) = form.pressed(ix) {
                    self.choose_value(ix, value, window, cx);
                }
            }
            FieldKind::Combo | FieldKind::List => self.open_choices(ix, window, cx),
            _ => {}
        }
    }

    fn choose_value(&mut self, ix: usize, value: FieldValue, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(why) = self.write(ix, value, window, cx) {
            self.tell(why, cx);
        }
    }

    fn open_choices(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (State::Open(doc), Some(bounds)) = (&self.state, self.spot_bounds(ix)) else {
            return;
        };
        let Some((_, field)) = doc.form().and_then(|form| form.at(ix)) else {
            return;
        };
        let (w, app, back) = (self.words, cx.entity().downgrade(), self.filling.focus.clone());
        let (options, selected) = (field.options.clone(), field.selected.clone());
        let many = field.kind == FieldKind::List && field.has(flags::MULTI_SELECT);
        let free = field.kind == FieldKind::Combo && field.has(flags::EDIT);
        let written = !field.value.is_empty();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let pick = |name: SharedString, on: bool, value: FieldValue| {
                let app = app.clone();
                PopupMenuItem::new(name).checked(on).on_click(move |_, window, cx| {
                    let (app, value) = (app.clone(), value.clone());
                    // Once the menu has gone. Nothing to do if the window has too.
                    window.defer(cx, move |window, cx| {
                        let _ = app.update(cx, |app, cx| app.choose_value(ix, value, window, cx));
                    });
                })
            };
            let mut menu = menu
                .action_context(back)
                .scrollable(true)
                .max_h(px(360.0))
                .min_w(bounds.size.width);
            for (i, (_, name)) in options.iter().enumerate() {
                let on = selected.contains(&i);
                let value = if many {
                    let others = selected.iter().copied().filter(|&other| other != i);
                    others.chain((!on).then_some(i)).collect()
                } else {
                    vec![i]
                };
                menu = menu.item(pick(name.clone().into(), on, FieldValue::ChoiceIndices(value)));
            }
            if free {
                let app = app.clone();
                menu = menu
                    .separator()
                    .item(PopupMenuItem::new(w.form_other).on_click(move |_, window, cx| {
                        let app = app.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = app.update(cx, |app, cx| {
                                let State::Open(doc) = &app.state else { return };
                                let text = doc.form().map(|form| form.text(ix)).unwrap_or_default();
                                app.filling.at = Some(ix);
                                app.open_editor(text, 0, None, window, cx);
                            });
                        });
                    }));
            }
            if written && !many {
                menu = menu
                    .separator()
                    .item(pick(w.form_none.into(), false, FieldValue::Choice(Vec::new())));
            }
            menu
        });
        Focusable::focus_handle(menu.read(cx), cx).focus(window, cx);
        self.filling.hearing = Some(cx.subscribe(&menu, |app, _, _: &DismissEvent, cx| {
            app.filling.menu = None;
            cx.notify();
        }));
        self.filling.menu = Some((bounds.bottom_left(), menu));
        cx.notify();
    }

    pub(super) fn choices(&self) -> Option<AnyElement> {
        let (at, menu) = self.filling.menu.as_ref()?;
        let menu = anchored()
            .position(*at)
            .snap_to_window_with_margin(px(8.0))
            .child(menu.clone());
        Some(deferred(menu).with_priority(1).into_any_element())
    }

    fn write(
        &mut self,
        ix: usize,
        value: FieldValue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let w = self.words;
        let State::Open(doc) = &mut self.state else {
            return Ok(());
        };
        let was = doc.draft.clone();
        let pages = doc.fill(ix, &value).map_err(|why| match why {
            Refusal::Number { comma } => w.form_number.replace('#', if comma { "12,50" } else { "12.50" }).into(),
            Refusal::Like(like) => {
                let like = like.replace('d', w.form_day).replace('y', w.form_year);
                w.form_like.replace('#', &like).into()
            }
            Refusal::Between(Some(min), Some(max)) => {
                let limits = w.form_between.replace('#', &min.to_string());
                limits.replace('@', &max.to_string()).into()
            }
            Refusal::Between(Some(min), None) => w.form_least.replace('#', &min.to_string()).into(),
            Refusal::Between(None, Some(max)) => w.form_most.replace('#', &max.to_string()).into(),
            Refusal::Long(most) => w.form_long.replace('#', &most.to_string()).into(),
            Refusal::Between(None, None) | Refusal::Other => SharedString::from(w.form_refused),
        })?;
        let undrawn = doc.form().and_then(|form| form.undrawn(ix));
        if let Some(was) = was {
            self.changed(was, pages, window);
        }
        if let FieldValue::Text(text) = value
            && let State::Open(doc) = &self.state
            && let Some((spot, field)) = doc.form().and_then(|form| form.at(ix))
        {
            let secret = field.has(flags::PASSWORD);
            let text = if secret {
                "•".repeat(text.chars().count())
            } else {
                text
            };
            let (page, edition) = (spot.page, self.filling.edition(spot.page));
            self.filling.settling.retain(|s| s.spot != ix);
            self.filling.settling.push(Settling {
                page,
                spot: ix,
                edition,
                text: text.into(),
            });
        }
        if let Some(letter) = undrawn {
            self.tell(w.form_undrawn.replace('#', &letter.to_string()), cx);
        }
        cx.notify();
        Ok(())
    }

    /// Something was written on these pages, and can be undone.
    pub(super) fn changed(&mut self, was: Draft, pages: Vec<usize>, window: &Window) {
        self.redraw(&pages, window);
        let filling = &mut self.filling;
        filling.before.push(Step {
            number: filling.edits,
            draft: was,
            pages,
        });
        if filling.before.len() > UNDONE {
            filling.before.remove(0);
        }
        filling.after.clear();
        filling.given += 1;
        filling.edits = filling.given;
    }

    fn redraw(&mut self, pages: &[usize], window: &Window) {
        self.noting.forget_phrases();
        for &page in pages {
            *self.filling.editions.entry(page).or_default() += 1;
            self.ask_small(page, window);
        }
    }

    /// The number of what is written now.
    pub(super) fn edits(&self) -> u32 {
        self.filling.edits
    }

    pub(super) fn may_undo(&self) -> bool {
        !self.filling.before.is_empty()
    }

    /// Takes back the last thing written, or puts it back, and goes where it was.
    pub(super) fn undo(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A drawing not yet finished goes one line at a time.
        if (back && self.unstroke(cx)) || !self.commit(window, cx) {
            return;
        }
        let State::Open(doc) = &mut self.state else {
            return;
        };
        let filling = &mut self.filling;
        let (from, to) = if back {
            (&mut filling.before, &mut filling.after)
        } else {
            (&mut filling.after, &mut filling.before)
        };
        let Some(Step { number, draft, pages }) = from.pop() else {
            return;
        };
        let Some(was) = doc.redraft(draft) else {
            return;
        };
        let field = doc.draft.as_ref().and_then(|draft| draft.differs(&was));
        to.push(Step {
            number: filling.edits,
            draft: was,
            pages: pages.clone(),
        });
        filling.edits = number;
        filling.settling.clear();
        self.noting.forget_wet();
        self.redraw(&pages, window);
        if let Some(at) = field {
            self.filling.at = Some(at);
            self.show_spot(at);
            self.filling.focus.focus(window, cx);
        } else if let Some(&page) = pages.first()
            && !pages.iter().any(|&page| self.in_view(self.rows.of(page)))
        {
            self.jump(page, cx);
        }
        cx.notify();
    }

    /// The fields of a page, over its picture.
    pub(super) fn spots(&self, page: usize, scale: f32, window: &Window, cx: &App) -> Vec<AnyElement> {
        let State::Open(doc) = &self.state else {
            return Vec::new();
        };
        let Some(form) = doc.form().filter(|_| self.presenting.is_none()) else {
            return Vec::new();
        };
        let p = pal(cx);
        let f = &self.filling;
        // One writes on the page, not on the window: in a dark window the page is still white.
        let paper: gpui_kit::Hsla = gpui_kit::rgb(self.toned.paper(false)).into();
        let ink: gpui_kit::Hsla = gpui_kit::rgb(if self.toned == Tone::Night { 0xd8d8d8 } else { 0x1c1e20 }).into();
        let first = form.spots.partition_point(|s| s.page < page);
        let mut out = Vec::new();
        for ix in first..form.spots.len() {
            let Some((spot, field)) = form.at(ix).filter(|(s, _)| s.page == page) else {
                break;
            };
            let [x0, y0, x1, y1] = doc.seen(page, spot.rect).map(|v| px(v * scale));
            let at = |el: Div| el.absolute().left(x0).top(y0).w(x1 - x0).h(y1 - y0);
            let size = size_of(field, spot, scale);
            let here = f.at == Some(ix);
            if let Some(editor) = f.editor.as_ref().filter(|_| here) {
                // On a page turned on its side the field stands up, but one types lying down.
                let (wide, tall) = (x1 - x0, y1 - y0);
                let upright = tall > wide * 1.5 && matches!(editor, Editor::Line(_));
                let (wide, tall) = if upright { (tall, wide) } else { (wide, tall) };
                let sheet = doc.pages.get(page).map_or(px(0.0), |&(w, _)| px(w * scale));
                let left = if upright { x0.min(sheet - wide).max(px(0.0)) } else { x0 };
                let field = match editor {
                    Editor::Line(state) => {
                        let input = Input::new(state)
                            .aria_label(called(field))
                            .appearance(false)
                            .text_color(ink)
                            .px(px(3.0))
                            .py(px(0.0))
                            .text_size(size);
                        Styled::h(input, tall).into_any_element()
                    }
                    Editor::Lines(state) => {
                        let input = Textarea::new(state)
                            .aria_label(called(field))
                            .appearance(false)
                            .text_color(ink)
                            .px(px(3.0))
                            .py(px(2.0))
                            .text_size(size);
                        Styled::h(input, tall).into_any_element()
                    }
                };
                let error = f.error.clone().map(|why| {
                    let said = div()
                        .mt(u(6.0))
                        .px(u(10.0))
                        .py(u(6.0))
                        .rounded(u(8.0))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.warn)
                        .shadow_md()
                        .child(text(why, 13.0, p.warn).whitespace_nowrap());
                    let under = anchored().snap_to_window_with_margin(px(8.0)).child(said);
                    div().absolute().left_0().top(tall).child(deferred(under))
                });
                out.push(
                    div()
                        .absolute()
                        .left(left)
                        .top(y0)
                        .w(wide)
                        .h(tall)
                        .key_context("Field")
                        .cursor_text()
                        .bg(paper)
                        .shadow(look::ring(p))
                        .child(field)
                        .children(error)
                        .into_any_element(),
                );
                continue;
            }
            let (role, on) = match field.kind {
                FieldKind::CheckBox => (Role::CheckBox, Some(field.widget_on(spot.widget))),
                FieldKind::Radio => (Role::RadioButton, Some(field.widget_on(spot.widget))),
                FieldKind::Combo => (Role::ComboBox, None),
                FieldKind::List => (Role::ListBox, None),
                _ => (Role::TextInput, None),
            };
            let waiting = f.settling.iter().find(|s| s.spot == ix).map(|s| s.text.clone());
            let lines = field.has(flags::MULTILINE);
            let stop = f.at.or(f.entry) == Some(ix);
            let ring = here && f.focus.is_focused(window);
            let el = at(div())
                .id(("field", ix))
                .role(role)
                .aria_label(called(field))
                .when_some(on, |s, on| {
                    s.aria_toggled(if on { Toggled::True } else { Toggled::False })
                })
                .map(|s| {
                    if typed_in(field) {
                        s.cursor_text()
                    } else {
                        s.cursor_pointer()
                    }
                })
                .map(|s| match waiting {
                    Some(words) => s
                        .flex()
                        .when(!lines, |s| s.items_center().whitespace_nowrap())
                        .overflow_hidden()
                        .px(px(3.0))
                        .py(px(if lines { 2.0 } else { 0.0 }))
                        .bg(paper)
                        .child(div().text_size(size).text_color(ink).child(words)),
                    // Faint, not to hide what is on the page.
                    None => s.bg(p.accent.opacity(0.12)).hover(move |s| s.bg(p.accent.opacity(0.2))),
                })
                .when(ring, |s| s.border_2().border_color(look::on_page(self.toned, cx)))
                .when(stop, |s| s.track_focus(&f.focus).key_context("Field"))
                .when_some(field.tooltip.clone(), |s, tip| s.tooltip(look::tip(tip)));
            out.push(el.into_any_element());
        }
        out
    }

    /// Whether there is a copy to save: of a comic there is none.
    pub(super) fn may_save(&self) -> bool {
        matches!(&self.state, State::Open(doc) if doc.has_text())
    }

    /// Writes the notes in the file; what was written in a form goes in a copy, and so does all of a signed file.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filling.asking = false;
        if !self.may_save() || self.filling.saving {
            return;
        }
        if !self.commit(window, cx) {
            self.filling.closing = false;
            return;
        }
        let State::Open(doc) = &self.state else {
            return;
        };
        if !self.unsaved(cx) {
            if doc.turn() == self.baked {
                self.tell(self.words.save_nothing, cx);
            } else {
                self.save_as(window, cx);
            }
            return;
        }
        if self.needs_copy() {
            if doc.draft.as_ref().is_some_and(|draft| draft.signed) {
                self.tell(self.words.save_signed, cx);
            }
            self.save_as(window, cx);
            return;
        }
        let (Some(path), Some(mut copy)) = (self.path.clone(), doc.copy()) else {
            return;
        };
        // A page turned to be read is not turned in the file, unless a turned copy was asked for.
        copy.turn = self.baked;
        let then = self.stamp;
        self.write_down(copy, path, move |copy, path| copy.save_over(path, then), window, cx);
    }

    /// Asks where to save the copy, filled, noted and turned as it is, and saves it there.
    pub(super) fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filling.asking = false;
        if !self.may_save() || self.filling.saving {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        if !self.commit(window, cx) {
            self.filling.closing = false;
            return;
        }
        let w = self.words;
        let turned = matches!(&self.state, State::Open(doc) if doc.turn() != self.baked);
        let beside = beside(
            &path,
            match &self.state {
                State::Open(doc) if doc.draft.as_ref().is_some_and(|draft| draft.filled) => w.form_filled,
                _ if self.filling.edits != 0 => w.noted,
                _ if turned => w.turned,
                _ => w.copy,
            },
            "pdf",
        );
        let folder = beside.parent().unwrap_or(Path::new("/")).to_owned();
        let name = beside.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        self.filling.saving = true;
        cx.spawn_in(window, async move |this, cx| {
            let to = match picked.await {
                Ok(Ok(to)) => to.map(with_extension),
                // A desktop without file dialogs: next to the file it comes from, under a name nobody has.
                _ => Some(beside),
            };
            // The window may have been closed while the file dialog was up.
            let _ = this.update_in(cx, |app, window, cx| app.save_to(to, window, cx));
        })
        .detach();
    }

    fn save_to(&mut self, to: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.filling.saving = false;
        let State::Open(doc) = &self.state else {
            return;
        };
        let (Some(to), Some(copy)) = (to, doc.copy()) else {
            // Thought better of it.
            self.filling.closing = false;
            return;
        };
        if copy.is_original(&to) {
            self.filling.closing = false;
            self.tell(self.words.form_original, cx);
            return;
        }
        self.write_down(copy, to, |copy, to| copy.save(to), window, cx);
    }

    fn write_down(
        &mut self,
        copy: Copy,
        to: PathBuf,
        write: impl FnOnce(&Copy, &Path) -> Result<Stamp, Unsaved> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (edits, turn, path) = (self.filling.edits, copy.turn, to.clone());
        let writing = cx.background_executor().spawn(async move { write(&copy, &path) });
        self.filling.saving = true;
        cx.spawn_in(window, async move |this, cx| {
            let done = writing.await;
            // The window may have been closed in the meantime, and the file is saved all the same.
            let _ = this.update_in(cx, |app, window, cx| {
                app.filling.saving = false;
                let closing = std::mem::take(&mut app.filling.closing);
                match done {
                    Ok(stamp) => {
                        app.filling.saved = edits;
                        app.stamp = stamp;
                        if app.path.as_ref() == Some(&to) {
                            app.tell(app.words.saved, cx);
                        } else {
                            app.baked = turn;
                            app.copied = true;
                            app.moved(to, window, cx);
                        }
                        // Something may have been written while it was being saved.
                        if closing {
                            app.close(window, cx);
                        }
                    }
                    Err(why) => {
                        let why = match why {
                            Unsaved::Forbidden => app.words.turn_forbidden.into(),
                            Unsaved::Changed => app.words.save_changed.into(),
                            Unsaved::Failed(why) => why,
                        };
                        eprintln!("Velina: cannot save: {why}");
                        app.tell(app.words.form_not_saved.replace('#', &why), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// From here on, the window is on the copy.
    fn moved(&mut self, to: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name: SharedString = to.file_name().unwrap_or_default().to_string_lossy().into_owned().into();
        self.tell(self.words.form_saved.replace('#', &name), cx);
        window.set_window_title(&format!("{name} – Velina"));
        self.name = Some(name);
        self.path = Some(to);
        self.saved = None;
        self.remember();
        // The copy has the same pages, and so the same bookmarks.
        let marks = std::mem::take(&mut self.marks);
        self.change_marks(|all| *all = marks, cx);
    }

    /// Closes the window, unless there is something to ask first.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            self.finish();
            window.remove_window();
        }
    }

    pub(super) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.commit(window, cx) && !self.unsaved(cx) {
            return true;
        }
        if self.presenting.is_some() {
            self.cycle_screen(window, cx);
        }
        self.filling.asking = true;
        self.filling.ask.focus(window, cx);
        window.activate_window();
        cx.notify();
        false
    }

    /// Before closing with something not saved.
    pub(super) fn question(&self, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.filling.asking {
            return None;
        }
        let w = self.words;
        let filled = matches!(&self.state, State::Open(doc) if doc.draft.as_ref().is_some_and(|draft| draft.filled));
        let ask = if filled { w.form_ask } else { w.notes_ask };
        let app = cx.entity().downgrade();
        let answer = |id: &'static str, name: &'static str, main: bool| {
            control(id, Role::Button, name, true, p)
                .h(u(34.0))
                .px(u(16.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .map(|s| {
                    if main {
                        s.bg(p.fill).hover(move |s| s.bg(p.fill_hover))
                    } else {
                        s.border_1().border_color(p.edge).hover(move |s| s.bg(p.hover))
                    }
                })
                .child(text(name, 14.0, if main { gpui_kit::white() } else { p.text }))
        };
        let (save, leave) = (app.clone(), app.clone());
        let save = press(
            answer(
                "ask-save",
                if self.needs_copy() {
                    w.form_save_short
                } else {
                    w.save_short
                },
                true,
            )
            .track_focus(&self.filling.ask),
            true,
            None,
            move |_, window, cx| {
                let _ = save.update(cx, |app, cx| {
                    app.filling.closing = true;
                    app.save(window, cx);
                });
            },
        );
        let leave = press(
            answer("ask-leave", w.form_leave, false),
            true,
            None,
            move |_, window, cx| {
                let _ = leave.update(cx, |app, _| app.finish());
                window.remove_window();
            },
        );
        let cancel = press(
            answer("ask-cancel", w.cancel, false),
            true,
            None,
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.dismiss_form(window, cx));
            },
        );
        let card = v_flex()
            .id("ask")
            .role(Role::AlertDialog)
            .aria_label(ask)
            .max_w(u(420.0))
            .m(u(MARGIN))
            .p(u(20.0))
            .gap(u(8.0))
            .rounded(u(14.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .child(text(ask, 16.0, p.text).font_weight(gpui_kit::FontWeight::SEMIBOLD))
            .child(text(w.form_ask_more, 13.5, p.muted))
            .child(
                h_flex()
                    .mt(u(12.0))
                    .gap(u(8.0))
                    .flex_wrap()
                    .justify_end()
                    .child(cancel)
                    .child(leave)
                    .child(save),
            );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .bg(gpui_kit::black().opacity(0.35))
                .flex()
                .items_center()
                .justify_center()
                .child(card)
                .into_any_element(),
        )
    }

    /// In the toolbar, as long as something is not saved.
    pub(super) fn save_button(&self, wide: bool, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.unsaved(cx) {
            return None;
        }
        let w = self.words;
        let (name, short) = if self.needs_copy() {
            (w.form_save, w.form_save_short)
        } else {
            (w.save, w.save_short)
        };
        let app = cx.entity().downgrade();
        let el = control("save", Role::Button, name, true, p)
            .h(u(28.0))
            .px(u(if wide { 10.0 } else { 5.0 }))
            .mr(u(8.0))
            .gap(u(6.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .rounded(u(6.0))
            .bg(p.fill)
            .hover(move |s| s.bg(p.fill_hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(icon("save", 18.0, gpui_kit::white()))
            .when(wide, |s| {
                s.child(text(short, 13.0, gpui_kit::white()).whitespace_nowrap())
            });
        Some(press(el, true, Some(name.into()), move |_, window, cx| {
            // Nothing to do if the window is already gone.
            let _ = app.update(cx, |app, cx| app.save(window, cx));
        }))
    }
}

/// A name typed without its ending gets it, unless that is another file, which nobody was asked about.
fn with_extension(to: PathBuf) -> PathBuf {
    if to.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return to;
    }
    let mut name = to.file_name().unwrap_or_default().to_owned();
    name.push(".pdf");
    let named = to.with_file_name(name);
    if named.exists() { to } else { named }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gets_its_ending() {
        let at = |name: &str| with_extension(PathBuf::from("/nowhere").join(name));
        assert_eq!(at("a.pdf"), Path::new("/nowhere/a.pdf"));
        assert_eq!(at("a.PDF"), Path::new("/nowhere/a.PDF"));
        assert_eq!(at("n. 3"), Path::new("/nowhere/n. 3.pdf"));
    }
}
