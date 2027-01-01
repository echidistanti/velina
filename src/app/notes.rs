//! Writing notes on the pages: the tools, the box of a note, and the list of them all.

use super::*;
use crate::draft::{Draft, beside};
use crate::look::{control, icon};
use crate::notes::{self, Face, Kind, New, Note, Picture, Point, ROOM, RUBBER, Rect, SIZES, STICKY, THICK};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::{
    CursorStyle, Focusable, MouseButton, UniformListScrollHandle, anchored, canvas, deferred, point, uniform_list,
};
use std::ops::Range;

/// How wide the box of a note is.
const BOX: f32 = 288.0;
/// The room the smallest text field of the library leaves on each side.
const INSET: f32 = 4.0;
/// How wide the words on a page can be, in points.
const WIDEST_WORDS: f32 = 320.0;
/// The lines of a drawing made without stopping are one note.
const PAUSE: Duration = Duration::from_millis(1200);
/// How big a picture is put down, in points: about a signature. From there it is sized by its corners.
const SIGNATURE: (f32, f32) = (170.0, 120.0);
const SMALLEST: f32 = 12.0;
/// How far from a corner it is still taken, on the screen.
const REACH: f32 = 9.0;
/// A longer comment is cut where the pointer only rests on it.
const LONGEST: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Highlight,
    Underline,
    Strike,
    Comment,
    Words,
    Draw,
    Erase,
    Picture,
}

impl Tool {
    const ALL: [Self; 8] = [
        Self::Highlight,
        Self::Underline,
        Self::Strike,
        Self::Comment,
        Self::Words,
        Self::Draw,
        Self::Erase,
        Self::Picture,
    ];

    /// What it makes.
    fn kind(self) -> Option<Kind> {
        Some(match self {
            Self::Highlight => Kind::Highlight,
            Self::Underline => Kind::Underline,
            Self::Strike => Kind::Strike,
            Self::Comment => Kind::Comment,
            Self::Words => Kind::Words,
            Self::Draw => Kind::Drawing,
            Self::Erase | Self::Picture => return None,
        })
    }

    /// The mark it leaves on the text, if that is where it writes.
    fn mark(self) -> Option<Kind> {
        self.kind().filter(|kind| kind.marks())
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Highlight => "highlight",
            Self::Underline => "underline",
            Self::Strike => "strike",
            Self::Comment => "comment",
            Self::Words => "words",
            Self::Draw => "draw",
            Self::Erase => "eraser",
            Self::Picture => "picture",
        }
    }

    fn name(self, w: &Words) -> &'static str {
        match self {
            Self::Highlight => w.pen_highlight,
            Self::Underline => w.pen_underline,
            Self::Strike => w.pen_strike,
            Self::Comment => w.pen_comment,
            Self::Words => w.pen_words,
            Self::Draw => w.pen_draw,
            Self::Erase => w.pen_erase,
            Self::Picture => w.pen_picture,
        }
    }
}

fn kind_name(kind: Kind, w: &Words) -> &'static str {
    match kind {
        Kind::Highlight => w.kind_highlight,
        Kind::Underline => w.kind_underline,
        Kind::Strike => w.kind_strike,
        Kind::Comment => w.kind_comment,
        Kind::Words => w.kind_words,
        Kind::Drawing => w.kind_drawing,
        Kind::Picture => w.kind_picture,
        Kind::Other => w.kind_other,
    }
}

/// What the words being typed are for.
#[derive(Clone, Copy, PartialEq)]
enum About {
    /// A note there is: its page, and its place there.
    Note(usize, usize),
    /// A comment to be made at a point of a page.
    Comment(usize, Point),
    /// Words to be written there.
    Words(usize, Point),
}

struct Writing {
    about: About,
    state: Entity<TextareaState>,
    was: String,
    /// The number of the change that marked some text only to comment it: with no comment, the mark goes too.
    fresh: Option<u32>,
}

/// Something just made, shown over the page until the page is drawn with it.
struct Wet {
    page: usize,
    edition: u32,
    kind: Kind,
    colour: usize,
    what: Fresh,
}

enum Fresh {
    Parts(Vec<Rect>),
    Lines(Vec<Vec<Point>>),
    Words(Point, SharedString, Face, f32),
}

/// The menu of the right button, on a page.
struct PagesMenu {
    at: gpui_kit::Point<Pixels>,
    page: usize,
    point: Point,
    /// The note it was asked on, if no text was selected.
    note: Option<(usize, usize)>,
}

/// A drawing not yet finished.
struct Sketch {
    page: usize,
    colour: usize,
    lines: Vec<Vec<Point>>,
}

/// A note being moved, or a picture sized by a corner.
struct Grip {
    on: (usize, usize),
    from: Point,
    was: Rect,
    now: Rect,
    /// The corner that stays where it is.
    fixed: Option<Point>,
}

/// Where a note goes when the mouse that took it comes to a point, on a page this big.
fn moved(was: Rect, from: Point, to: Point, fixed: Option<Point>, (w, h): (f32, f32)) -> Rect {
    let [x0, y0, x1, y1] = was;
    let Some([ax, ay]) = fixed else {
        // Never off the page, where it could not be taken back.
        let across = (to[0] - from[0]).clamp((-x0).min(0.0), (w - x1).max(0.0));
        let down = (to[1] - from[1]).clamp((-y0).min(0.0), (h - y1).max(0.0));
        return [x0 + across, y0 + down, x1 + across, y1 + down];
    };
    // As wide for its height as it was.
    let shape = (y1 - y0) / (x1 - x0).max(0.1);
    let (right, below) = (ax < (x0 + x1) * 0.5, ay < (y0 + y1) * 0.5);
    let room = if right { w - ax } else { ax };
    let room = room.min(if below { h - ay } else { ay } / shape);
    let along = if right { to[0] - ax } else { ax - to[0] };
    let away = if below { to[1] - ay } else { ay - to[1] };
    let wide = along.max(away / shape).min(room).max(SMALLEST);
    let tall = wide * shape;
    let (x0, x1) = if right { (ax, ax + wide) } else { (ax - wide, ax) };
    let (y0, y1) = if below { (ay, ay + tall) } else { (ay - tall, ay) };
    [x0, y0, x1, y1]
}

/// The letters of the system nearest to those of a face, to show on the page what is being written.
fn family(face: Face, cx: &App) -> Option<SharedString> {
    static FOUND: std::sync::OnceLock<[Option<&'static str>; 2]> = std::sync::OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let all = cx.text_system().all_font_names();
        let first = |names: [&'static str; 5]| names.into_iter().find(|name| all.iter().any(|one| one == name));
        [
            first([
                "Liberation Serif",
                "Times New Roman",
                "Tinos",
                "Noto Serif",
                "DejaVu Serif",
            ]),
            first([
                "Liberation Mono",
                "Courier New",
                "Cousine",
                "Noto Sans Mono",
                "DejaVu Sans Mono",
            ]),
        ]
    });
    match face {
        Face::Sans => None,
        Face::Serif => found[0].map(Into::into),
        Face::Mono => found[1].map(Into::into),
    }
}

#[derive(Default)]
pub struct Noting {
    /// The bar with the tools shows.
    open: bool,
    tool: Option<Tool>,
    /// The colour last chosen for each tool.
    colours: [Option<usize>; Tool::ALL.len()],
    /// The button of the mouse went down on the pages.
    down: bool,
    /// The note it went down on.
    pressed: Option<(usize, usize)>,
    /// The way of the pen or of the eraser, on a page.
    path: Option<(usize, Vec<Point>)>,
    sketch: Option<Sketch>,
    /// Counts the lines drawn, to know if one more came in the meantime.
    lines: u64,
    writing: Option<Writing>,
    menu: Option<PagesMenu>,
    wet: Vec<Wet>,
    /// What each mark is on, once found.
    phrases: HashMap<(usize, usize), SharedString>,
    list: UniformListScrollHandle,
    /// The name being written: of who makes the notes, or of a bookmark.
    naming: Option<(Entity<InputState>, Subscription, Option<usize>)>,
    /// The picture in hand, ready to be put down.
    picture: Option<Arc<Picture>>,
    /// The picture on a page that shows its corners.
    picked: Option<(usize, usize)>,
    grip: Option<Grip>,
}

impl Noting {
    pub fn open(&self) -> bool {
        self.open
    }

    pub fn tool(&self) -> Option<Tool> {
        self.tool
    }

    /// The pointer over a page.
    pub fn cursor(&self) -> CursorStyle {
        match self.tool {
            Some(Tool::Comment | Tool::Words | Tool::Draw | Tool::Erase | Tool::Picture) => CursorStyle::Crosshair,
            _ => CursorStyle::IBeam,
        }
    }

    fn colour(&self, tool: Tool) -> usize {
        self.colours[tool as usize].unwrap_or(match tool {
            Tool::Draw => 3,
            _ => 0,
        })
    }

    /// The page is drawn with what was written on it up to there.
    pub fn settled(&mut self, page: usize, edition: u32) {
        self.wet.retain(|wet| wet.page != page || wet.edition > edition);
    }

    pub fn forget_wet(&mut self) {
        self.wet.clear();
        self.picked = None;
        self.grip = None;
    }

    pub fn forget_phrases(&mut self) {
        self.phrases.clear();
    }
}

impl Velina {
    pub(super) fn has_notes(&self) -> bool {
        matches!(&self.state, State::Open(doc) if !doc.notes().is_empty())
    }

    fn notable(&self) -> bool {
        matches!(&self.state, State::Open(doc) if doc.draft.as_ref().is_some_and(|draft| draft.notable))
    }

    /// Whether notes can be made here; if not, says why.
    fn may_note(&mut self, cx: &mut Context<Self>) -> bool {
        let State::Open(doc) = &self.state else {
            return false;
        };
        if !doc.has_text() || self.presenting.is_some() {
            return false;
        }
        if self.notable() {
            return true;
        }
        self.tell(self.why_no_notes(), cx);
        false
    }

    fn why_no_notes(&self) -> &'static str {
        match &self.state {
            State::Open(doc) if doc.book => self.words.notes_book,
            State::Open(doc) if doc.draft.is_some() => self.words.notes_forbidden,
            _ => self.words.notes_cannot,
        }
    }

    pub(super) fn toggle_pens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.noting.open {
            self.drop_tool(window, cx);
            self.noting.open = false;
        } else if self.may_note(cx) {
            self.noting.open = true;
        }
        cx.notify();
    }

    /// Takes a tool, or puts it down if it is the one in hand. With some text selected, it only does its work on that.
    pub(super) fn take_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_note(cx) {
            return;
        }
        if self.selecting() {
            if let Some(kind) = tool.mark() {
                self.mark(kind, self.noting.colour(tool), window, cx);
                return;
            }
            if tool == Tool::Comment {
                self.comment_chosen(window, cx);
                return;
            }
        }
        if !self.leave_field(window, cx) {
            return;
        }
        self.unselect();
        self.noting.picked = None;
        self.noting.open = true;
        self.noting.tool = (self.noting.tool != Some(tool)).then_some(tool);
        self.noting.picture = None;
        if self.noting.tool == Some(Tool::Picture) {
            self.choose_picture(None, window, cx);
        }
        cx.notify();
    }

    pub(super) fn drop_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_notes(window, cx);
        self.noting.tool = None;
        self.noting.picture = None;
        self.noting.path = None;
        cx.notify();
    }

    /// Asks for a picture, to be put there or to be held until one says where.
    fn choose_picture(&mut self, there: Option<(usize, Point)>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            // The window may have been closed while the file dialog was up.
            let _ = this.update_in(cx, |app, window, cx| match path {
                Some(path) => app.load_picture(path, there, window, cx),
                // Thought better of it.
                None => app.no_picture(window, cx),
            });
        })
        .detach();
    }

    fn load_picture(
        &mut self,
        path: PathBuf,
        there: Option<(usize, Point)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reading = cx.background_executor().spawn(async move { Picture::open(&path) });
        cx.spawn_in(window, async move |this, cx| {
            let read = reading.await;
            // The window may have been closed in the meantime.
            let _ = this.update_in(cx, |app, window, cx| match (read, there) {
                (Ok(picture), Some((page, at))) => app.put_picture(&picture, page, at, window, cx),
                (Ok(picture), None) => {
                    // The tool may have been put down while it was read.
                    if app.noting.tool == Some(Tool::Picture) {
                        app.noting.picture = Some(Arc::new(picture));
                        cx.notify();
                    }
                }
                (Err(why), _) => {
                    eprintln!("Velina: cannot read the picture: {why}");
                    app.tell(app.words.picture_failed, cx);
                    app.no_picture(window, cx);
                }
            });
        })
        .detach();
    }

    /// With nothing to put down, the tool goes too.
    fn no_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.noting.tool == Some(Tool::Picture) && self.noting.picture.is_none() {
            self.drop_tool(window, cx);
        }
    }

    /// Whether a file dragged over the window is a picture to be put on the page.
    pub(super) fn takes_picture(&self, path: &Path) -> bool {
        let text = matches!(&self.state, State::Open(doc) if doc.has_text());
        text && self.presenting.is_none() && self.printing.is_none() && notes::picture(path)
    }

    /// Puts the pictures dropped where they were let go; beside the page, in the middle of it.
    pub(super) fn drop_pictures(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_note(cx) || !self.leave_field(window, cx) {
            return;
        }
        let (page, [x, y]) = self.point_under(window.mouse_position()).unwrap_or_else(|| {
            let page = self.page_seen();
            let (w, h) = self.sheet_size(page);
            (page, [w * 0.5, h * 0.5])
        });
        for (ix, path) in paths.into_iter().enumerate() {
            // One does not hide the other.
            let aside = 24.0 * ix as f32;
            self.load_picture(path, Some((page, [x + aside, y + aside])), window, cx);
        }
    }

    /// Puts a picture on a page, around a point. It is not kept for another time: it may well be a signature.
    fn put_picture(
        &mut self,
        picture: &Picture,
        page: usize,
        [x, y]: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (w, h) = self.sheet_size(page);
        let (wide, high) = (picture.wide as f32, picture.high as f32);
        let fit = (SIGNATURE.0.min(w * 0.8) / wide).min(SIGNATURE.1.min(h * 0.8) / high);
        let (wide, high) = ((wide * fit).max(1.0), (high * fit).max(1.0));
        let left = (x - wide * 0.5).clamp(0.0, (w - wide).max(0.0));
        let top = (y - high * 0.5).clamp(0.0, (h - high).max(0.0));
        let rect = [left, top, left + wide, top + high];
        let author = cx.global::<Settings>().author.clone();
        let put = |draft: &mut Draft| draft.stamp(page, picture, rect, &author).map(Some);
        if let Some(index) = self.mend(vec![page], put, window, cx) {
            // Now it is to be put in its place.
            self.noting.tool = None;
            self.noting.picture = None;
            self.noting.picked = Some((page, index));
            self.tell(self.words.picture_told, cx);
        }
    }

    pub(super) fn delete_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((page, index)) = self.noting.picked.take() {
            self.noting.grip = None;
            let delete = |draft: &mut Draft| draft.delete(page, index).map(Some);
            self.mend(vec![page], delete, window, cx);
            cx.notify();
        }
    }

    /// Whether a note is a picture that can be sized.
    fn sizable(&self, note: &Note) -> bool {
        note.kind == Kind::Picture && !note.locked && self.notable()
    }

    /// Whether a note can be dragged from there. A mark is part of the text, and stays with it.
    fn movable(&self, note: &Note, at: Point) -> bool {
        let free = match note.kind {
            Kind::Picture | Kind::Comment | Kind::Words => true,
            // Around some text, that is still to be selected.
            Kind::Drawing => !self.reading.on_letter(note.page, at),
            _ => false,
        };
        free && !note.locked && self.notable()
    }

    /// Takes hold of a note there, or of a corner of the picture picked.
    fn take_hold(&mut self, page: usize, at: Point) -> bool {
        let State::Open(doc) = &self.state else {
            return false;
        };
        if let Some(note) = self
            .noting
            .picked
            .filter(|(on, _)| *on == page)
            .and_then(|(page, index)| self.note_at(page, index))
        {
            let [x0, y0, x1, y1] = note.rect;
            let reach = REACH * self.sheet_size(page).0.min(self.sheet_size(page).1)
                / f32::from(self.size(page).0.min(self.size(page).1)).max(1.0);
            let corners = [
                ([x0, y0], [x1, y1]),
                ([x1, y0], [x0, y1]),
                ([x0, y1], [x1, y0]),
                ([x1, y1], [x0, y0]),
            ];
            let near = |[x, y]: Point| (at[0] - x).abs() <= reach && (at[1] - y).abs() <= reach;
            if let Some((_, fixed)) = corners.into_iter().find(|(corner, _)| near(*corner)) {
                self.noting.grip = Some(Grip {
                    on: (note.page, note.index),
                    from: at,
                    was: note.rect,
                    now: note.rect,
                    fixed: Some(fixed),
                });
                return true;
            }
        }
        let Some(note) = notes::under(doc.notes(), page, at).filter(|note| self.movable(note, at)) else {
            return false;
        };
        let (on, rect) = ((note.page, note.index), note.rect);
        self.noting.picked = self.sizable(note).then_some(on);
        self.noting.grip = Some(Grip {
            on,
            from: at,
            was: rect,
            now: rect,
            fixed: None,
        });
        true
    }

    /// Changes the notes of some pages, in one step to undo. None if nothing changed.
    fn mend<T>(
        &mut self,
        pages: Vec<usize>,
        work: impl FnOnce(&mut Draft) -> Result<Option<T>, String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        let State::Open(doc) = &mut self.state else {
            return None;
        };
        let mut draft = doc.draft.clone()?;
        match work(&mut draft) {
            Ok(done) => {
                let done = done?;
                let was = doc.redraft(draft)?;
                self.changed(was, pages, window);
                cx.notify();
                Some(done)
            }
            Err(why) => {
                eprintln!("Velina: cannot change the note: {why}");
                self.tell(self.words.note_failed, cx);
                None
            }
        }
    }

    fn dry(&mut self, page: usize, kind: Kind, colour: usize, what: Fresh) {
        let edition = self.filling.edition(page);
        self.noting.wet.push(Wet {
            page,
            edition,
            kind,
            colour,
            what,
        });
    }

    /// Marks the text selected, and says which is the first mark: there is one for each page.
    fn mark(
        &mut self,
        kind: Kind,
        colour: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(usize, usize)> {
        let chosen = self.chosen();
        let (first, _) = *chosen.first()?;
        self.unselect();
        let author = cx.global::<Settings>().author.clone();
        let pages = chosen.iter().map(|(page, _)| *page).collect();
        let done = self.mend(
            pages,
            |draft| {
                let mut marks = Vec::new();
                for (page, lines) in &chosen {
                    marks.push(draft.note(*page, New::Mark(kind, lines.clone()), colour, "", &author)?);
                }
                Ok(marks.first().copied())
            },
            window,
            cx,
        );
        if done.is_some() {
            for (page, lines) in chosen {
                let part = |[a, b, c, d]: notes::Quad| {
                    let (xs, ys) = ([a[0], b[0], c[0], d[0]], [a[1], b[1], c[1], d[1]]);
                    let least = |all: [f32; 4]| all.into_iter().fold(f32::MAX, f32::min);
                    let most = |all: [f32; 4]| all.into_iter().fold(f32::MIN, f32::max);
                    [least(xs), least(ys), most(xs), most(ys)]
                };
                self.dry(page, kind, colour, Fresh::Parts(lines.into_iter().map(part).collect()));
            }
        }
        done.map(|index| (first, index))
    }

    /// Marks the text selected, and opens the comment on it.
    fn comment_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colour = self.noting.colour(Tool::Highlight);
        let Some((page, index)) = self.mark(Kind::Highlight, colour, window, cx) else {
            return;
        };
        self.open_note(page, index, window, cx);
        let edits = self.edits();
        if let Some(writing) = &mut self.noting.writing {
            writing.fresh = Some(edits);
        }
    }

    /// Whether something is being written or drawn that is not a note yet.
    pub(super) fn noting_now(&self, cx: &App) -> bool {
        let typed = |w: &Writing| w.state.read(cx).value().trim_end() != w.was.trim_end();
        self.noting.sketch.is_some() || self.noting.writing.as_ref().is_some_and(typed)
    }

    /// Makes a note of what is being written or drawn.
    pub(super) fn settle_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_sketch(window, cx);
        self.settle_writing(window, cx);
    }

    fn settle_sketch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sketch { page, colour, lines }) = self.noting.sketch.take() else {
            return;
        };
        let author = cx.global::<Settings>().author.clone();
        let new = New::Drawing(lines.clone());
        let made = |draft: &mut Draft| draft.note(page, new, colour, "", &author).map(Some);
        if self.mend(vec![page], made, window, cx).is_some() {
            self.dry(page, Kind::Drawing, colour, Fresh::Lines(lines));
        }
        cx.notify();
    }

    fn settle_writing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Writing {
            about,
            state,
            was,
            fresh,
        }) = self.noting.writing.take()
        else {
            return;
        };
        if Focusable::focus_handle(state.read(cx), cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        cx.notify();
        let words = state.read(cx).value().trim_end().to_owned();
        let author = cx.global::<Settings>().author.clone();
        if words.trim().is_empty() && fresh == Some(self.edits()) {
            // Nothing was said of it: as if it had never been marked.
            self.undo(true, window, cx);
            return;
        }
        match about {
            About::Note(page, index) => {
                if words != was.trim_end() {
                    let words = &words;
                    let change = |draft: &mut Draft| draft.reword(page, index, words).map(Some);
                    self.mend(vec![page], change, window, cx);
                }
            }
            _ if words.trim().is_empty() => {}
            About::Comment(page, at) => {
                let colour = self.noting.colour(Tool::Comment);
                let make = |draft: &mut Draft| draft.note(page, New::Comment(at), colour, &words, &author).map(Some);
                self.mend(vec![page], make, window, cx);
            }
            About::Words(page, at) => {
                let (colour, wide) = (self.noting.colour(Tool::Words), self.room_for_words(page, at));
                let (face, size) = self.letters(cx);
                let new = New::Words(at, wide, face, size);
                let make = |draft: &mut Draft| draft.note(page, new, colour, &words, &author).map(Some);
                if self.mend(vec![page], make, window, cx).is_some() {
                    self.dry(
                        page,
                        Kind::Words,
                        colour,
                        Fresh::Words(at, words.clone().into(), face, size),
                    );
                }
            }
        }
        let on_page = match about {
            About::Words(..) => true,
            About::Note(page, index) => self.note_at(page, index).is_some_and(|note| note.kind == Kind::Words),
            About::Comment(..) => false,
        };
        if on_page && let Some(letter) = notes::undrawn(&words) {
            self.tell(self.words.form_undrawn.replace('#', &letter.to_string()), cx);
        }
    }

    /// The letters to write with on a page.
    fn letters(&self, cx: &App) -> (Face, f32) {
        let settings = cx.global::<Settings>();
        (settings.face, settings.letters as f32)
    }

    /// Changes the letters of the note open, if it is written on the page, and of the next ones.
    fn set_letters(&mut self, face: Face, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        let on = match self.noting.writing.as_ref().map(|writing| writing.about) {
            Some(About::Note(page, index)) => self.note_at(page, index).map(|note| (page, index, note.rect)),
            _ => None,
        };
        if let Some((page, index, rect)) = on {
            let wide = self.room_for_words(page, [rect[0], rect[1]]);
            let letter = |draft: &mut Draft| draft.letter(page, index, face, size, wide).map(Some);
            self.mend(vec![page], letter, window, cx);
        }
        menu::set(
            |settings| {
                settings.face = face;
                settings.letters = size.round() as u32;
            },
            cx,
        );
        cx.notify();
    }

    /// How wide words that begin there can be.
    fn room_for_words(&self, page: usize, [x, _]: Point) -> f32 {
        (self.sheet_size(page).0 - x - 8.0).clamp(48.0, WIDEST_WORDS)
    }

    /// The size of a page before it is turned.
    fn sheet_size(&self, page: usize) -> (f32, f32) {
        let State::Open(doc) = &self.state else {
            return (0.0, 0.0);
        };
        doc.turn().size(doc.pages.get(page).copied().unwrap_or_default())
    }

    fn note_at(&self, page: usize, index: usize) -> Option<&Note> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        doc.draft.as_ref()?.find(page, index)
    }

    fn write_about(
        &mut self,
        about: About,
        was: String,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = was.clone();
        let state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .placeholder(hint)
                .default_value(text)
        });
        state.update(cx, |state, cx| state.focus(window, cx));
        self.noting.writing = Some(Writing {
            about,
            state,
            was,
            fresh: None,
        });
        cx.notify();
    }

    fn open_note(&mut self, page: usize, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.commit(window, cx) {
            return;
        }
        let Some(note) = self.note_at(page, index) else {
            return;
        };
        if self.sizable(note) {
            self.noting.picked = Some((page, index));
            cx.notify();
            return;
        }
        let words = note.words.clone();
        self.write_about(About::Note(page, index), words, self.words.note_hint, window, cx);
    }

    /// Escape: whether there was something to leave.
    pub(super) fn dismiss_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.noting.menu.take().is_some() {
            // The rest stays as it is.
        } else if self.noting.naming.take().is_some() {
            self.focus.focus(window, cx);
        } else if self.noting.writing.is_some() {
            self.settle_writing(window, cx);
        } else if self.noting.tool.is_some() {
            self.drop_tool(window, cx);
        } else if self.noting.picked.take().is_some() {
            self.noting.grip = None;
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// The point of a page there, if there is a page.
    fn point_under(&self, at: gpui_kit::Point<Pixels>) -> Option<(usize, Point)> {
        self.point_at(at).filter(|&(page, [x, y])| {
            let (w, h) = self.sheet_size(page);
            (0.0..=w).contains(&x) && (0.0..=h).contains(&y)
        })
    }

    /// The mouse went down on the pages: whether that was for a note.
    pub(super) fn press_note(
        &mut self,
        at: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let busy = self.noting.writing.is_some();
        self.settle_writing(window, cx);
        self.noting.pressed = None;
        self.noting.down = true;
        let on = self.point_under(at);
        if self.noting.tool.is_none()
            && let Some((page, at)) = on
            && !self.on_link(page, at)
            && self.take_hold(page, at)
        {
            self.leave_field(window, cx);
            window.prevent_default();
            self.focus.focus(window, cx);
            cx.notify();
            return true;
        }
        self.noting.picked = None;
        let Some(tool) = self.noting.tool else {
            // On a link, that comes first.
            self.noting.pressed = on.filter(|&(page, at)| !self.on_link(page, at)).and_then(|(page, at)| {
                let State::Open(doc) = &self.state else {
                    return None;
                };
                notes::under(doc.notes(), page, at).map(|note| (note.page, note.index))
            });
            return false;
        };
        if tool.mark().is_some() {
            // The text is selected as always, and marked when the button comes up. A field is not to be filled now.
            if !self.leave_field(window, cx) {
                window.prevent_default();
                return true;
            }
            return false;
        }
        // A field is drawn over the notes, and would hide them.
        let field = self.spot_under(at);
        if tool == Tool::Words && field.is_some() {
            return false;
        }
        // Or the window would take the keyboard back from what is written.
        window.prevent_default();
        self.focus.focus(window, cx);
        let Some((page, mut at)) = on else {
            return true;
        };
        if let State::Open(doc) = &self.state
            && let Some((spot, _)) = field.and_then(|ix| doc.form()?.at(ix))
            && tool == Tool::Comment
        {
            at[0] = spot.rect[2] + 4.0;
        }
        match tool {
            // The first press is to be done with the one before.
            Tool::Comment if !busy => self.comment_there(page, at, window, cx),
            Tool::Words if !busy => self.write_there(page, at, window, cx),
            Tool::Picture => {
                if let Some(picture) = self.noting.picture.clone() {
                    self.put_picture(&picture, page, at, window, cx);
                }
            }
            Tool::Draw | Tool::Erase => {
                let colour = self.noting.colour(tool);
                let same = |sketch: &Sketch| tool == Tool::Draw && sketch.page == page && sketch.colour == colour;
                if !self.noting.sketch.as_ref().is_some_and(same) {
                    self.settle_sketch(window, cx);
                }
                self.noting.path = Some((page, vec![at]));
                cx.notify();
            }
            _ => {}
        }
        true
    }

    fn comment_there(&mut self, page: usize, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        let about = About::Comment(page, at);
        self.write_about(about, String::new(), self.words.note_hint, window, cx);
    }

    fn write_there(&mut self, page: usize, [x, y]: Point, window: &mut Window, cx: &mut Context<Self>) {
        // The point is where the letters stand, and not the top of their box.
        let (_, size) = self.letters(cx);
        let about = About::Words(page, [x - ROOM, (y - size * 0.7).max(0.0)]);
        self.write_about(about, String::new(), self.words.words_hint, window, cx);
    }

    fn on_link(&self, page: usize, [x, y]: Point) -> bool {
        let State::Open(doc) = &self.state else {
            return false;
        };
        let first = doc.links.partition_point(|link| link.page < page);
        let here = doc.links[first..].iter().take_while(|link| link.page == page);
        here.flat_map(|link| &link.parts)
            .any(|&[x0, y0, x1, y1]| (x0..=x1).contains(&x) && (y0..=y1).contains(&y))
    }

    /// The mouse moved with the button down: whether that was for a tool.
    pub(super) fn drag_note(&mut self, to: gpui_kit::Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.noting.grip.is_some() {
            if let Some((page, at)) = self.point_at(to)
                && self.noting.grip.as_ref().is_some_and(|grip| grip.on.0 == page)
            {
                let size = self.sheet_size(page);
                if let Some(grip) = &mut self.noting.grip {
                    grip.now = moved(grip.was, grip.from, at, grip.fixed, size);
                    cx.notify();
                }
            }
            return true;
        }
        let Some(tool) = self.noting.tool.filter(|tool| tool.mark().is_none()) else {
            return false;
        };
        if matches!(tool, Tool::Draw | Tool::Erase)
            && let Some((page, [x, y])) = self.point_at(to)
        {
            let (w, h) = self.sheet_size(page);
            if let Some((on, path)) = &mut self.noting.path
                && *on == page
            {
                let at = [x.clamp(0.0, w), y.clamp(0.0, h)];
                // Closer than this, points say nothing more.
                if path.last().is_none_or(|&[u, v]| (at[0] - u).hypot(at[1] - v) > 0.4) {
                    path.push(at);
                    cx.notify();
                }
            }
        }
        true
    }

    /// The button of the mouse came up, wherever that was.
    pub(super) fn released_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.noting.down) {
            return;
        }
        if let Some(grip) = self.noting.grip.take() {
            let ((page, index), was, now) = (grip.on, grip.was, grip.now);
            let by = [now[0] - was[0], now[1] - was[1]];
            if self.noting.picked == Some(grip.on) {
                if now != was {
                    let place = |draft: &mut Draft| draft.reshape(page, index, now).map(Some);
                    self.mend(vec![page], place, window, cx);
                }
            } else if by[0].hypot(by[1]) > 2.0 {
                let place = |draft: &mut Draft| draft.shift(page, index, by).map(Some);
                self.mend(vec![page], place, window, cx);
            } else {
                // The hand did not move: it was only pressed.
                self.open_note(page, index, window, cx);
            }
            cx.notify();
            return;
        }
        let pressed = self.noting.pressed.take();
        match self.noting.tool {
            Some(Tool::Draw) => self.end_line(window, cx),
            Some(Tool::Erase) => {
                if let Some((page, path)) = self.noting.path.take() {
                    let rub = |draft: &mut Draft| Ok(draft.rub(page, &path)?.then_some(()));
                    self.mend(vec![page], rub, window, cx);
                    cx.notify();
                }
            }
            Some(tool) => {
                if let Some(kind) = tool.mark().filter(|_| self.selecting()) {
                    self.mark(kind, self.noting.colour(tool), window, cx);
                }
            }
            None if self.selecting() => {}
            None => {
                if let Some((page, index)) = pressed {
                    self.open_note(page, index, window, cx);
                }
            }
        }
    }

    fn end_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, path)) = self.noting.path.take() else {
            return;
        };
        let colour = self.noting.colour(Tool::Draw);
        let sketch = self.noting.sketch.get_or_insert_with(|| Sketch {
            page,
            colour,
            lines: Vec::new(),
        });
        sketch.lines.push(path);
        self.noting.lines += 1;
        let this_one = self.noting.lines;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The window may be gone, or the hand be drawing on.
            let _ = this.update_in(cx, |app, window, cx| {
                if app.noting.lines == this_one && app.noting.path.is_none() {
                    app.settle_sketch(window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Takes back the last line of a drawing not yet finished: whether there was one.
    pub(super) fn unstroke(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(sketch) = &mut self.noting.sketch else {
            return false;
        };
        sketch.lines.pop();
        if sketch.lines.is_empty() {
            self.noting.sketch = None;
        }
        cx.notify();
        true
    }

    /// The colours of a kind of note, one to choose. Not for those that have only one.
    fn dots(
        &self,
        id: &'static str,
        kind: Kind,
        on: Option<usize>,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, usize, &mut Window, &mut Context<Self>) + Copy + 'static,
    ) -> AnyElement {
        let all = kind.colours();
        let dots = (0..all.len()).map(|ix| {
            // Where there is black, it comes before the others.
            let name = match ix.checked_sub(all.len().saturating_sub(self.words.colours.len())) {
                Some(ix) => self.words.colours[ix],
                None => self.words.black,
            };
            let app = cx.entity().downgrade();
            let el = control((id, ix), Role::Button, name, true, p)
                .size(u(26.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .aria_selected(on == Some(ix))
                // Told by its shape too, not only by its colour.
                .when(on == Some(ix), |s| s.bg(p.dim).border_1().border_color(p.accent))
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(
                    div()
                        .size(u(15.0))
                        .rounded_full()
                        .bg(gpui_kit::rgb(kind.colour(ix)))
                        .border_1()
                        .border_color(p.edge),
                );
            press(el, true, Some(name.into()), move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| act(app, ix, window, cx));
            })
        });
        h_flex().flex_shrink_0().children(dots).into_any_element()
    }

    /// The second bar, with the tools.
    pub(super) fn pens_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.noting.open || !matches!(&self.state, State::Open(doc) if doc.has_text()) {
            return None;
        }
        let (p, w) = (pal(cx), self.words);
        let wide = window.viewport_size().width * (16.0 / f32::from(window.rem_size()));
        let tools: Vec<AnyElement> = Tool::ALL
            .into_iter()
            .map(|tool| {
                let on = Some(self.noting.tool == Some(tool));
                self.tool(
                    tool.icon(),
                    tool.icon(),
                    tool.name(&w),
                    on,
                    p,
                    cx,
                    move |app, window, cx| app.take_tool(tool, window, cx),
                )
            })
            .collect();
        let line = || div().w(px(1.0)).h(u(20.0)).mx(u(6.0)).bg(p.line).flex_shrink_0();
        let held = self.noting.tool;
        let colours = held
            .and_then(|tool| Some((tool, tool.kind()?)))
            .filter(|(_, kind)| kind.colours().len() > 1);
        let colours = colours.map(|(tool, kind)| {
            let on = Some(self.noting.colour(tool));
            self.dots("colour", kind, on, p, cx, |app, ix, window, cx| {
                // What is being drawn keeps the colour it has.
                app.settle_sketch(window, cx);
                if let Some(tool) = app.noting.tool {
                    app.noting.colours[tool as usize] = Some(ix);
                }
                cx.notify();
            })
        });
        let hint = match held {
            Some(Tool::Picture) => w.picture_hint,
            Some(_) => w.pen_down,
            None => w.pen_hint,
        };
        let letters = (held == Some(Tool::Words)).then(|| self.letters_row("pens", self.letters(cx), p, cx));
        let app = cx.entity().downgrade();
        let another = (held == Some(Tool::Picture)).then(|| {
            let el = control("picture-other", Role::Button, w.picture_other, true, p)
                .h(u(26.0))
                .px(u(10.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .rounded(u(6.0))
                .border_1()
                .border_color(p.edge)
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(text(w.picture_other, 12.5, p.text).whitespace_nowrap());
            press(el, true, None, move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.choose_picture(None, window, cx));
            })
        });
        Some(
            h_flex()
                .id("pens")
                .flex_shrink_0()
                .w_full()
                .h(u(38.0))
                .px(u(12.0))
                .gap(u(2.0))
                .bg(p.panel)
                .border_b_1()
                .border_color(p.line)
                .children(tools)
                .when_some(colours, |row, colours| row.child(line()).child(colours))
                .when_some(letters, |row, letters| row.child(line()).child(letters))
                .when_some(another, |row, another| row.child(line()).child(another))
                .child(div().flex_1().min_w(u(8.0)))
                .when(wide >= px(620.0), |row| {
                    row.child(text(hint, 12.0, p.muted).whitespace_nowrap().px(u(6.0)))
                })
                .into_any_element(),
        )
    }

    /// What there is to say about the notes of a page, over its picture.
    pub(super) fn notes_on(&self, page: usize, scale: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let State::Open(doc) = &self.state else {
            return Vec::new();
        };
        let (p, n) = (pal(cx), &self.noting);
        let mut out = Vec::new();
        let place = |rect: Rect| doc.seen(page, rect).map(|v| px(v * scale));
        let over = |rect: Rect| {
            let [x0, y0, x1, y1] = place(rect);
            div().absolute().left(x0).top(y0).w(x1 - x0).h(y1 - y0)
        };
        let ink = |kind: Kind, colour: usize| gpui_kit::Hsla::from(gpui_kit::rgb(self.toned.ink(kind.colour(colour))));

        // The comments can be read by resting on them, unless a tool is in hand.
        if n.tool.is_none() && n.writing.is_none() && self.presenting.is_none() {
            let first = doc.notes().partition_point(|note| note.page < page);
            for note in doc.notes()[first..].iter().take_while(|note| note.page == page) {
                if note.words.trim().is_empty() || note.kind == Kind::Words {
                    continue;
                }
                let said: String = note.words.trim().chars().take(LONGEST + 1).collect();
                let said: SharedString = if said.chars().count() > LONGEST {
                    format!("{}…", said.chars().take(LONGEST).collect::<String>()).into()
                } else {
                    said.into()
                };
                let whole = [note.rect];
                let parts = if note.parts.is_empty() {
                    &whole[..]
                } else {
                    &note.parts[..]
                };
                for (part, &rect) in parts.iter().enumerate() {
                    let id = SharedString::from(format!("note-{page}-{}-{part}", note.index));
                    let el = over(rect)
                        .id(id)
                        .when(note.kind == Kind::Comment, |s| s.cursor_pointer())
                        .tooltip(look::tip(said.clone()));
                    out.push(el.into_any_element());
                }
            }
        }

        // What was just made, until it is in the picture; and what is being made.
        let mut lines: Vec<(Vec<Point>, f32, gpui_kit::Hsla)> = Vec::new();
        for wet in n.wet.iter().filter(|wet| wet.page == page) {
            let color = ink(wet.kind, wet.colour);
            match &wet.what {
                Fresh::Parts(parts) => out.extend(parts.iter().map(|&rect| {
                    let el = over(rect);
                    let el = match wet.kind {
                        Kind::Highlight => el.bg(color.opacity(0.5)),
                        Kind::Underline => el.border_b_1().border_color(color),
                        _ => el.flex().items_center().child(div().w_full().h(px(1.0)).bg(color)),
                    };
                    el.into_any_element()
                })),
                Fresh::Lines(all) => lines.extend(all.iter().map(|line| (line.clone(), THICK, color))),
                Fresh::Words([x, y], words, face, size) => {
                    let [x, y] = doc.seen_point(page, [x + ROOM, y + ROOM]);
                    let el = div().absolute().left(px(x * scale)).top(px(y * scale));
                    let words = div()
                        .text_size(px(size * scale))
                        .when_some(family(*face, cx), |s, family| s.font_family(family))
                        .text_color(color)
                        .child(words.clone());
                    out.push(el.child(words).into_any_element());
                }
            }
        }
        if let Some(sketch) = n.sketch.as_ref().filter(|sketch| sketch.page == page) {
            let color = ink(Kind::Drawing, sketch.colour);
            lines.extend(sketch.lines.iter().map(|line| (line.clone(), THICK, color)));
        }
        if let Some((_, path)) = n.path.as_ref().filter(|(on, _)| *on == page) {
            let rubbing = n.tool == Some(Tool::Erase);
            let color = if rubbing {
                p.edge.opacity(0.35)
            } else {
                ink(Kind::Drawing, n.colour(Tool::Draw))
            };
            lines.push((path.clone(), if rubbing { 2.0 * RUBBER } else { THICK }, color));
        }
        if !lines.is_empty() {
            let lines: Vec<_> = lines
                .into_iter()
                .map(|(line, thick, color)| {
                    // A point alone has no length to be drawn.
                    let dot = line.first().filter(|_| line.len() == 1).map(|[x, y]| [x + 0.5, *y]);
                    let points: Vec<_> = line
                        .iter()
                        .copied()
                        .chain(dot)
                        .map(|at| doc.seen_point(page, at).map(|v| px(v * scale)))
                        .collect();
                    (points, thick * scale, color)
                })
                .collect();
            let paint = canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    for (points, thick, color) in &lines {
                        let points: Vec<_> = points.iter().map(|&[x, y]| bounds.origin + point(x, y)).collect();
                        look::stroke(window, &points, *thick, *color);
                    }
                },
            );
            out.push(paint.absolute().top_0().left_0().size_full().into_any_element());
        }

        if let Some(grip) = n
            .grip
            .as_ref()
            .filter(|grip| grip.on.0 == page && n.picked != Some(grip.on))
        {
            let ring = look::on_page(self.toned, cx);
            let ghost = over(grip.now).rounded(px(3.0)).border_2().border_color(ring);
            out.push(ghost.bg(ring.opacity(0.12)).into_any_element());
        }
        out.extend(self.picked_on(page, scale, p, cx));
        out.extend(self.writing_on(page, scale, p, cx));
        out
    }

    /// The corners of the picture picked, if it is on this page, and the way to be rid of it.
    fn picked_on(&self, page: usize, scale: f32, p: Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (State::Open(doc), Some((on, index))) = (&self.state, self.noting.picked) else {
            return Vec::new();
        };
        let Some(note) = self
            .note_at(on, index)
            .filter(|_| on == page && self.presenting.is_none())
        else {
            return Vec::new();
        };
        let grip = self.noting.grip.as_ref();
        let rect = grip.map_or(note.rect, |grip| grip.now);
        let [x0, y0, x1, y1] = doc.seen(page, rect).map(|v| px(v * scale));
        let ink = look::on_page(self.toned, cx);
        let mut out = vec![
            div()
                .id("picked")
                .absolute()
                .left(x0)
                .top(y0)
                .w(x1 - x0)
                .h(y1 - y0)
                .border_1()
                .border_color(ink)
                .cursor(CursorStyle::OpenHand)
                .into_any_element(),
        ];
        let paper = gpui_kit::rgb(self.toned.paper(false));
        for (ix, (x, y)) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].into_iter().enumerate() {
            let cursor = if ix == 0 || ix == 3 {
                CursorStyle::ResizeUpLeftDownRight
            } else {
                CursorStyle::ResizeUpRightDownLeft
            };
            out.push(
                div()
                    .id(("corner", ix))
                    .absolute()
                    .left(x - px(5.0))
                    .top(y - px(5.0))
                    .size(px(10.0))
                    .rounded(px(2.0))
                    .bg(paper)
                    .border_2()
                    .border_color(ink)
                    .cursor(cursor)
                    .into_any_element(),
            );
        }
        // Out of the way while it moves.
        if grip.is_none() {
            let w = self.words;
            let app = cx.entity().downgrade();
            let el = control("picture-delete", Role::Button, w.picture_delete, true, p)
                .size(u(30.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(8.0))
                .bg(p.panel)
                .border_1()
                .border_color(p.line)
                .shadow_md()
                .occlude()
                .cursor_default()
                .hover(move |s| s.bg(p.hover))
                .child(icon("delete", 17.0, p.text));
            let delete = press(el, true, Some(w.picture_delete.into()), move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.delete_picked(window, cx));
            });
            let delete = anchored().snap_to_window_with_margin(px(8.0)).child(delete);
            let el = div().absolute().left(x0).top(y1 + px(10.0));
            out.push(el.child(deferred(delete)).into_any_element());
        }
        out
    }

    /// Where words are being typed, if it is on this page.
    fn writing_on(&self, page: usize, scale: f32, p: Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (State::Open(doc), Some(Writing { about, state, .. })) = (&self.state, &self.noting.writing) else {
            return Vec::new();
        };
        let hung = |rect: Rect, card: AnyElement| {
            let [x0, _, _, y1] = doc.seen(page, rect).map(|v| px(v * scale));
            let card = anchored().snap_to_window_with_margin(px(8.0)).child(card);
            let el = div().absolute().left(x0).top(y1 + px(6.0));
            el.child(deferred(card)).into_any_element()
        };
        let ring = |[x0, y0, x1, y1]: Rect| {
            let [x0, y0, x1, y1] = doc
                .seen(page, [x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0])
                .map(|v| px(v * scale));
            let el = div().absolute().left(x0).top(y0).w(x1 - x0).h(y1 - y0);
            el.rounded(px(3.0))
                .border_2()
                .border_color(look::on_page(self.toned, cx))
                .into_any_element()
        };
        match *about {
            About::Note(on, index) if on == page => {
                let Some(note) = self.note_at(on, index) else {
                    return Vec::new();
                };
                vec![
                    ring(note.rect),
                    hung(note.rect, self.note_card(Some(note), state, p, cx)),
                ]
            }
            About::Comment(on, [x, y]) if on == page => {
                let rect = [x, y, x + STICKY, y + STICKY];
                vec![ring(rect), hung(rect, self.note_card(None, state, p, cx))]
            }
            About::Words(on, at) if on == page => {
                let [x, y] = doc.seen_point(page, at);
                let (face, size) = self.letters(cx);
                let paper: gpui_kit::Hsla = gpui_kit::rgb(self.toned.paper(false)).into();
                let colour = self.noting.colour(Tool::Words);
                let ink = gpui_kit::rgb(self.toned.ink(Kind::Words.colour(colour)));
                let field = Textarea::new(state)
                    .aria_label(self.words.kind_words)
                    .appearance(false)
                    // The library's own room is then this on the sides, and none above and below.
                    .with_size(Size::XSmall)
                    .text_color(ink)
                    .px(px(0.0))
                    .py(px(0.0))
                    .text_size(px((size * scale).max(6.0)))
                    .when_some(family(face, cx), |s, family| s.font_family(family));
                let field = div()
                    .w(px(self.room_for_words(page, at) * scale + 2.0 * INSET))
                    .key_context("Note")
                    .occlude()
                    .cursor_text()
                    .bg(paper)
                    .shadow(look::ring(p))
                    .child(field);
                // With the tool in hand these are in the bar; without, there is nowhere else to choose them.
                let choice = (self.noting.tool != Some(Tool::Words)).then(|| {
                    let colours = self.dots("here-colour", Kind::Words, Some(colour), p, cx, |app, ix, _, cx| {
                        app.noting.colours[Tool::Words as usize] = Some(ix);
                        cx.notify();
                    });
                    v_flex()
                        .occlude()
                        .cursor_default()
                        .flex_shrink_0()
                        .p(u(6.0))
                        .gap(u(4.0))
                        .rounded(u(10.0))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.line)
                        .shadow_lg()
                        .child(self.letters_row("here", (face, size), p, cx))
                        .child(colours)
                });
                let field = v_flex().items_start().gap(u(8.0)).child(field).children(choice);
                // The letters are where they will stay.
                let left = px((x + ROOM) * scale - INSET);
                let el = div().absolute().left(left).top(px((y + ROOM) * scale));
                vec![el.child(deferred(field)).into_any_element()]
            }
            _ => Vec::new(),
        }
    }

    /// The box of a note: its comment, its colour, and the way to be rid of it.
    fn note_card(
        &self,
        note: Option<&Note>,
        state: &Entity<TextareaState>,
        p: Pal,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let w = self.words;
        let kind = note.map_or(Kind::Comment, |note| note.kind);
        let open = self.notable() && note.is_none_or(|note| !note.locked);
        let mut title = kind_name(kind, &w).to_owned();
        if let Some(note) = note.filter(|note| !note.author.trim().is_empty()) {
            title = format!("{title} · {}", note.author.trim());
        }
        let title: SharedString = title.into();
        let delete = note.filter(|_| open).map(|note| {
            let (app, page, index) = (cx.entity().downgrade(), note.page, note.index);
            let el = control("note-delete", Role::Button, w.note_delete, true, p)
                .size(u(26.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                .child(icon("delete", 17.0, p.text));
            press(el, true, Some(w.note_delete.into()), move |_, window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.noting.writing = None;
                    app.focus.focus(window, cx);
                    let delete = |draft: &mut Draft| draft.delete(page, index).map(Some);
                    app.mend(vec![page], delete, window, cx);
                    cx.notify();
                });
            })
        });
        let field = Textarea::new(state)
            .aria_label(kind_name(kind, &w))
            .readonly(!open)
            .px(px(0.0))
            .py(px(0.0))
            .rounded(u(8.0))
            .bg(p.field)
            .text_size(u(13.5));
        let replies = note.into_iter().flat_map(|note| &note.replies).map(|(author, words)| {
            v_flex()
                .pl(u(8.0))
                .border_l_2()
                .border_color(p.line)
                .when(!author.is_empty(), |s| s.child(text(author.clone(), 12.0, p.muted)))
                .child(text(words.clone(), 13.0, p.text))
        });
        let colours = (open && kind.colours().len() > 1).then(|| {
            let on = match note {
                Some(note) => kind.colours().iter().position(|&c| Some(c) == note.colour),
                None => Some(self.noting.colour(Tool::Comment)),
            };
            self.dots("note-colour", kind, on, p, cx, |app, ix, window, cx| {
                match app.noting.writing.as_ref().map(|writing| writing.about) {
                    Some(About::Note(page, index)) => app.paint(page, index, ix, window, cx),
                    _ => app.noting.colours[Tool::Comment as usize] = Some(ix),
                }
                cx.notify();
            })
        });
        let letters = note
            .filter(|_| open)
            .and_then(|note| note.letters)
            .map(|letters| self.letters_row("note", letters, p, cx));
        v_flex()
            .id("note")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .key_context("Note")
            .occlude()
            .cursor_default()
            .w(u(BOX))
            .p(u(10.0))
            .gap(u(8.0))
            .rounded(u(12.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .child(
                h_flex()
                    .w_full()
                    .h(u(26.0))
                    .justify_between()
                    .child(
                        text(title, 12.0, p.muted)
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    )
                    .children(delete),
            )
            .child(field)
            .children(replies)
            .children(letters)
            .children(colours)
            .into_any_element()
    }

    /// The letters to write with on a page: three kinds, and their size.
    fn letters_row(&self, id: &'static str, (face, size): (Face, f32), p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let button = |ix: usize, name: &'static str, on: bool| {
            control((id, ix), Role::Button, name, true, p)
                .size(u(26.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .aria_selected(on)
                .when(on, |s| s.bg(p.dim).border_1().border_color(p.accent))
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        };
        let names = [w.face_sans, w.face_serif, w.face_mono];
        let mut out = Vec::new();
        for (ix, (each, name)) in Face::ALL.into_iter().zip(names).enumerate() {
            let app = cx.entity().downgrade();
            let sample = text("Aa", 14.0, p.text).when_some(family(each, cx), |s, family| s.font_family(family));
            let el = button(ix, name, each == face).child(sample);
            out.push(press(el, true, Some(name.into()), move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| app.set_letters(each, size, window, cx));
            }));
        }
        // Another program may have written in a size that is not among these.
        let smaller = SIZES.into_iter().rev().map(|s| s as f32).find(|s| *s < size - 0.4);
        let bigger = SIZES.into_iter().map(|s| s as f32).find(|s| *s > size + 0.4);
        let step = |ix: usize, sign: &'static str, name: &'static str, to: Option<f32>| {
            let app = cx.entity().downgrade();
            let el = button(ix, name, false).child(icon(sign, 15.0, p.text));
            press(el, to.is_some(), Some(name.into()), move |_, window, cx| {
                if let Some(to) = to {
                    let _ = app.update(cx, |app, cx| app.set_letters(face, to, window, cx));
                }
            })
        };
        let (less, more) = (
            step(3, "zoom-out", w.smaller, smaller),
            step(4, "zoom-in", w.bigger, bigger),
        );
        h_flex()
            .flex_shrink_0()
            .gap(u(2.0))
            .children(out)
            .child(div().w(u(8.0)))
            .child(less)
            .child(text(format!("{size:.0}"), 13.0, p.text).w(u(24.0)).text_center())
            .child(more)
            .into_any_element()
    }

    /// The right button on a page.
    pub(super) fn open_pages_menu(&mut self, at: gpui_kit::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(&self.state, State::Open(doc) if doc.has_text()) || self.presenting.is_some() {
            return;
        }
        // What was being typed is kept, and so is the text selected: the menu is about that.
        if !self.commit(window, cx) {
            return;
        }
        let Some((page, point)) = self.point_at(at) else {
            return;
        };
        let note = match &self.state {
            State::Open(doc) if !self.selecting() => notes::under(doc.notes(), page, point),
            _ => None,
        };
        let sizable = note.is_some_and(|note| self.sizable(note));
        let note = note.map(|note| (note.page, note.index));
        self.noting.picked = note.filter(|_| sizable);
        self.noting.menu = Some(PagesMenu { at, page, point, note });
        cx.notify();
    }

    pub(super) fn close_pages_menu(&mut self, cx: &mut Context<Self>) {
        if self.noting.menu.take().is_some() {
            cx.notify();
        }
    }

    /// One line of that menu: what it does, and the key that does the same.
    fn menu_line(
        &self,
        id: &'static str,
        name: &'static str,
        key: &'static str,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        let el = control(id, Role::MenuItem, name, true, p)
            .w_full()
            .h(u(30.0))
            .px(u(10.0))
            .gap(u(24.0))
            .flex()
            .items_center()
            .justify_between()
            .rounded(u(6.0))
            .hover(move |s| s.bg(p.hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(text(name, 13.5, p.text).whitespace_nowrap())
            .child(text(key, 12.0, p.muted).whitespace_nowrap());
        press(el, true, None, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| {
                app.close_pages_menu(cx);
                act(app, window, cx);
            });
        })
    }

    /// The menu of the right button: what can be done with the text selected, with a note, or there on the page.
    pub(super) fn pages_menu(&self, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.noting.menu.as_ref()?;
        let (page, point) = (menu.page, menu.point);
        let w = self.words;
        let line = || div().w_full().h(px(1.0)).my(u(4.0)).flex_shrink_0().bg(p.line);
        let mut rows: Vec<AnyElement> = Vec::new();
        if self.selecting() {
            rows.push(
                self.menu_line("menu-copy", w.menu_copy, crate::i18n::COPY, p, cx, |app, _, cx| {
                    app.copy(cx)
                }),
            );
            if self.notable() {
                let colours = self.dots("menu-colour", Kind::Highlight, None, p, cx, |app, ix, window, cx| {
                    app.close_pages_menu(cx);
                    app.noting.colours[Tool::Highlight as usize] = Some(ix);
                    app.mark(Kind::Highlight, ix, window, cx);
                });
                rows.push(line().into_any_element());
                rows.push(
                    h_flex()
                        .px(u(10.0))
                        .py(u(2.0))
                        .gap(u(8.0))
                        .child(icon("highlight", 17.0, p.text))
                        .child(colours)
                        .into_any_element(),
                );
                // One press is enough for these: they are always black.
                let under = |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    app.mark(Kind::Underline, 0, window, cx);
                };
                rows.push(self.menu_line("menu-underline", w.menu_underline, "U", p, cx, under));
                let through = |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    app.mark(Kind::Strike, 0, window, cx);
                };
                rows.push(self.menu_line("menu-strike", w.menu_strike, "K", p, cx, through));
                rows.push(line().into_any_element());
                let comment = |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    app.comment_chosen(window, cx);
                };
                rows.push(self.menu_line("menu-comment", w.menu_comment, "N", p, cx, comment));
            }
        } else if let Some((page, index)) = menu.note {
            let note = self.note_at(page, index)?;
            let open = self.notable() && !note.locked;
            if !self.sizable(note) {
                rows.push(
                    self.menu_line("menu-open", w.menu_open, "", p, cx, move |app, window, cx| {
                        app.open_note(page, index, window, cx)
                    }),
                );
            }
            if open && note.kind.colours().len() > 1 {
                let on = note.kind.colours().iter().position(|&c| Some(c) == note.colour);
                let colours = self.dots("menu-paint", note.kind, on, p, cx, |app, ix, window, cx| {
                    let on = app.noting.menu.take().and_then(|menu| menu.note);
                    let Some((page, index)) = on else {
                        return;
                    };
                    app.paint(page, index, ix, window, cx);
                });
                rows.push(div().px(u(5.0)).child(colours).into_any_element());
            }
            if open {
                rows.push(line().into_any_element());
                rows.push(
                    self.menu_line("menu-delete", w.note_delete, "", p, cx, move |app, window, cx| {
                        app.noting.picked = None;
                        let delete = |draft: &mut Draft| draft.delete(page, index).map(Some);
                        app.mend(vec![page], delete, window, cx);
                    }),
                );
            }
        } else if self.notable() {
            rows.push(self.menu_line(
                "menu-comment-here",
                w.menu_comment_here,
                "N",
                p,
                cx,
                move |app, window, cx| app.comment_there(page, point, window, cx),
            ));
            rows.push(
                self.menu_line("menu-write", w.menu_write_here, "T", p, cx, move |app, window, cx| {
                    app.write_there(page, point, window, cx)
                }),
            );
            rows.push(
                self.menu_line("menu-picture", w.menu_picture, "I", p, cx, move |app, window, cx| {
                    app.choose_picture(Some((page, point)), window, cx);
                }),
            );
        } else {
            rows.push(text(self.why_no_notes(), 13.0, p.muted).p(u(8.0)).into_any_element());
        }
        let app = cx.entity().downgrade();
        let card = v_flex()
            .id("pages-menu")
            .role(Role::Menu)
            .aria_label(w.pens)
            .occlude()
            .cursor_default()
            .min_w(u(200.0))
            .p(u(5.0))
            .rounded(u(10.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .on_mouse_down_out(move |_, _, cx| {
                let _ = app.update(cx, |app, cx| app.close_pages_menu(cx));
            })
            .children(rows);
        let card = anchored()
            .position(menu.at)
            .snap_to_window_with_margin(px(8.0))
            .child(card);
        Some(deferred(card).with_priority(2).into_any_element())
    }

    /// Gives a note another colour.
    fn paint(&mut self, page: usize, index: usize, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.note_at(page, index).map(|note| note.kind) else {
            return;
        };
        let paint = |draft: &mut Draft| draft.recolour(page, index, kind.colour(ix)).map(Some);
        self.mend(vec![page], paint, window, cx);
        cx.notify();
    }

    /// The third tab of the column.
    pub(super) fn notes_list(&mut self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let State::Open(doc) = &self.state else {
            return div().into_any_element();
        };
        let count = doc.notes().len();
        if count == 0 {
            return div()
                .p(u(16.0))
                .child(text(if doc.book { w.notes_book } else { w.no_notes }, 13.0, p.muted))
                .into_any_element();
        }
        let app = cx.entity();
        let list = uniform_list("notes", count, move |range, _, cx| {
            app.update(cx, |app, cx| app.note_rows(range, cx))
        })
        .track_scroll(&self.noting.list)
        .size_full();
        let app = cx.entity().downgrade();
        let export = press(
            control("export", Role::Button, w.export, true, p)
                .mx(u(8.0))
                .mb(u(8.0))
                .h(u(30.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .gap(u(6.0))
                .rounded(u(8.0))
                .border_1()
                .border_color(p.edge)
                .hover(move |s| s.bg(p.hover))
                .child(icon("save", 16.0, p.text))
                .child(text(w.export, 13.0, p.text)),
            true,
            None,
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.export_notes(window, cx));
            },
        );
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().w_full().child(list))
            .child(
                div()
                    .flex_shrink_0()
                    .pt(u(8.0))
                    .border_t_1()
                    .border_color(p.line)
                    .child(export),
            )
            .into_any_element()
    }

    fn note_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range.filter_map(|ix| self.note_row(ix, cx)).collect()
    }

    /// What a mark is on, once its page has been read.
    fn phrase_of(&mut self, note: &Note) -> Option<SharedString> {
        let key = (note.page, note.index);
        if let Some(phrase) = self.noting.phrases.get(&key) {
            return Some(phrase.clone());
        }
        let text = self.text_for(note.page)?;
        let phrase: SharedString = notes::phrase(&text, &note.parts).into();
        self.noting.phrases.insert(key, phrase.clone());
        Some(phrase)
    }

    fn note_row(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (p, w) = (pal(cx), self.words);
        let State::Open(doc) = &self.state else {
            return None;
        };
        let note = doc.notes().get(ix)?.clone();
        let phrase = if note.kind.marks() { self.phrase_of(&note) } else { None };
        let phrase = phrase.filter(|phrase| !phrase.is_empty());
        let words: String = note.words.split_whitespace().collect::<Vec<_>>().join(" ");
        let kind = kind_name(note.kind, &w);
        // First what it is on, or else what it says; then the rest.
        let (first, second): (SharedString, SharedString) = match phrase {
            Some(phrase) if words.is_empty() || words == phrase.as_ref() => (phrase, kind.into()),
            Some(phrase) => (phrase, words.into()),
            None if words.is_empty() => (kind.into(), note.author.clone().into()),
            None => (words.into(), kind.into()),
        };
        let on = matches!(&self.noting.writing, Some(w) if w.about == About::Note(note.page, note.index))
            || self.noting.picked == Some((note.page, note.index));
        let app = cx.entity().downgrade();
        let line = |words: SharedString, size: f32, color| {
            text(words, size, color)
                .w_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        let colour = match note.colour {
            // Black would not be seen in a dark window.
            Some(0) => p.text,
            Some(colour) => gpui_kit::rgb(colour).into(),
            None => p.edge,
        };
        let (page, index, rect) = (note.page, note.index, note.rect);
        let row = control(("note-row", ix), Role::Button, first.clone(), true, p)
            .w_full()
            .h(u(48.0))
            .px(u(8.0))
            .gap(u(8.0))
            .flex()
            .items_center()
            .rounded(u(6.0))
            .aria_selected(on)
            .when(on, |s| s.bg(p.dim).border_1().border_color(p.accent))
            .when(!on, |s| s.hover(move |s| s.bg(p.hover)))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(div().w(u(4.0)).h(u(32.0)).flex_shrink_0().rounded(u(2.0)).bg(colour))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(u(2.0))
                    .child(line(first.clone(), 13.0, p.text))
                    .child(line(second, 12.0, p.muted)),
            )
            .child(text((page + 1).to_string(), 12.0, p.muted).flex_shrink_0());
        let row = press(row, true, None, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| {
                app.leave();
                app.show(page, rect);
                app.done_with_side(cx);
                app.open_note(page, index, window, cx);
            });
        });
        Some(div().w_full().h(u(52.0)).px(u(6.0)).child(row).into_any_element())
    }

    /// Writes all the notes in a text of their own, for whoever writes from them.
    pub(super) fn export_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.commit(window, cx) {
            return;
        }
        let (State::Open(doc), Some(path)) = (&self.state, self.path.clone()) else {
            return;
        };
        let Some(draft) = doc.draft.clone().filter(|draft| !draft.notes.is_empty()) else {
            return;
        };
        let mut pages: Vec<usize> = draft.notes.iter().filter(|n| n.kind.marks()).map(|n| n.page).collect();
        pages.dedup();
        let (texts, w) = (doc.texts(pages), self.words);
        let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let beside = beside(&path, w.export_word, "md");
        let folder = beside.parent().unwrap_or(std::path::Path::new("/")).to_owned();
        let name = beside.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let to = match picked.await {
                Ok(Ok(to)) => to,
                // A desktop without file dialogs: next to the file it comes from, under a name nobody has.
                _ => Some(beside),
            };
            // Thought better of it.
            let Some(to) = to else {
                return;
            };
            let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let writing = cx.background_executor().spawn(async move {
                let named = |kind| kind_name(kind, &w);
                let out = notes::markdown(&title, &draft.notes, draft.sheets(), &texts(), w.page_name, named);
                std::fs::write(to, out)
            });
            let done = writing.await;
            // The window may have been closed in the meantime.
            let _ = this.update(cx, |app, cx| match done {
                Ok(()) => app.tell(w.form_saved.replace('#', &name), cx),
                Err(why) => app.tell(w.form_not_saved.replace('#', &why.to_string()), cx),
            });
        })
        .detach();
    }

    /// Asks for the name to sign the notes with, or for that of a bookmark.
    pub(super) fn ask_name(&mut self, mark: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.commit(window, cx) {
            return;
        }
        let name = match mark {
            Some(ix) => self.marks.get(ix).map(|mark| mark.name.clone()).unwrap_or_default(),
            None => cx.global::<Settings>().author.clone(),
        };
        let field = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let heard = cx.subscribe_in(&field, window, |app, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                app.keep_name(window, cx);
            }
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        self.noting.naming = Some((field, heard, mark));
        cx.notify();
    }

    fn keep_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((field, _, mark)) = self.noting.naming.take() {
            let name = field.read(cx).value().trim().to_owned();
            match mark {
                Some(ix) => self.rename_mark(ix, name, cx),
                None => menu::set(|settings| settings.author = name, cx),
            }
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn name_card(&self, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (field, _, mark) = self.noting.naming.as_ref()?;
        let w = self.words;
        let title = if mark.is_some() { w.mark_rename } else { w.name_title };
        let app = cx.entity().downgrade();
        let keep = look::primary("name-keep", w.save_short, None, p, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.keep_name(window, cx));
        });
        let app = cx.entity().downgrade();
        let cancel = control("name-cancel", Role::Button, w.cancel, true, p)
            .h(u(34.0))
            .px(u(16.0))
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(p.edge)
            .hover(move |s| s.bg(p.hover))
            .child(text(w.cancel, 14.0, p.text));
        let cancel = press(cancel, true, None, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.dismiss_note(window, cx));
        });
        let input = Input::new(field)
            .aria_label(title)
            .px(u(8.0))
            .py(px(0.0))
            .rounded(px(8.0))
            .bg(p.field)
            .text_size(u(13.5));
        let card = v_flex()
            .id("name")
            .role(Role::Dialog)
            .aria_label(title)
            .w(u(380.0))
            .m(u(MARGIN))
            .p(u(20.0))
            .gap(u(8.0))
            .rounded(u(14.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .child(text(title, 16.0, p.text).font_weight(gpui_kit::FontWeight::SEMIBOLD))
            .when(mark.is_none(), |s| s.child(text(w.name_more, 13.5, p.muted)))
            .child(div().w_full().mt(u(4.0)).child(Styled::h(input, u(34.0))))
            .child(h_flex().mt(u(12.0)).gap(u(8.0)).justify_end().child(cancel).child(keep));
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui_kit::black().opacity(0.35))
            .flex()
            .items_center()
            .justify_center();
        Some(veil.child(card).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: (f32, f32) = (600.0, 800.0);

    #[test]
    fn a_picture_moves_but_not_off_the_page() {
        let was = [100.0, 100.0, 200.0, 150.0];
        let to = |x, y| moved(was, [150.0, 120.0], [x, y], None, PAGE);
        assert_eq!(to(160.0, 100.0), [110.0, 80.0, 210.0, 130.0]);
        assert_eq!(to(-900.0, 9000.0), [0.0, 750.0, 100.0, 800.0]);
    }

    #[test]
    fn a_picture_keeps_its_shape_from_every_corner() {
        let was = [100.0, 100.0, 200.0, 150.0];
        let to = |x, y, fixed| moved(was, [0.0, 0.0], [x, y], Some(fixed), PAGE);
        assert_eq!(to(300.0, 160.0, [100.0, 100.0]), [100.0, 100.0, 300.0, 200.0]);
        assert_eq!(to(50.0, 130.0, [200.0, 150.0]), [50.0, 75.0, 200.0, 150.0]);
        // Pulled past the corner that stays, it is only small; past the page, it stops there.
        assert_eq!(to(0.0, 0.0, [100.0, 100.0]), [100.0, 100.0, 112.0, 106.0]);
        assert_eq!(to(9000.0, 160.0, [100.0, 100.0]), [100.0, 100.0, 600.0, 350.0]);
    }
}
