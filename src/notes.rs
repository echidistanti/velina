//! The notes of a PDF, written in it as any other program would: marks on the text, comments, words and drawings. All
//! the places here are in points from the top left corner of the page, as its text has them.

use crate::draft::Draft;
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageFormat, ImageReader};
use pdfcraft_annot::{self as annot, AnnotError, Markup, Meta, NewAnnotation, NoteIcon, Shape, Style, StyleChange};
use pdfcraft_annot::{Summary, appearance, text_style};
use pdfcraft_cos::{Dict, Document as Cos, ObjRef, Object, PdfString, Stream, pdf_date};
use pdfcraft_render::{PageInfo, PageText};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::io::Cursor;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Point = [f32; 2];
/// Left, top, right and bottom.
pub type Rect = [f32; 4];
/// The corners of a line of text as it is read: top left, top right, bottom left, bottom right.
pub type Quad = [Point; 4];

/// The sizes of letters to choose from for what is written on a page, in points.
pub const SIZES: [u32; 12] = [8, 9, 10, 11, 12, 14, 16, 18, 24, 32, 48, 72];

/// The letters to write with on a page: the ones every PDF program has, so that nothing has to be put in the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Face {
    #[default]
    Sans,
    Serif,
    Mono,
}

impl Face {
    pub const ALL: [Self; 3] = [Self::Sans, Self::Serif, Self::Mono];

    /// What the file calls it.
    fn code(self) -> &'static str {
        match self {
            Self::Sans => "Helv",
            Self::Serif => "TiRo",
            Self::Mono => "Cour",
        }
    }

    fn of(code: &str) -> Self {
        // Bold and slanted ones have names of their own, that begin in the same way.
        match code.get(..2) {
            Some("Ti") => Self::Serif,
            Some("Co") => Self::Mono,
            _ => Self::Sans,
        }
    }

    fn long(self, line: &str, size: f64) -> f64 {
        match text_style::resource_face(self.code()) {
            Some(face) => appearance::text_width_in(face, line, size),
            None => appearance::text_width(line, size),
        }
    }
}

/// The room around them in their box, on each side.
pub const ROOM: f32 = 2.0;
/// How thick a drawing is, in points.
pub const THICK: f32 = 1.6;
/// How far the eraser reaches from its middle, in points.
pub const RUBBER: f32 = 6.0;
/// The side of the mark of a comment, in points.
pub const STICKY: f32 = annot::NOTE_SIZE as f32;

/// The colours to choose from. Light behind the text: at night they turn dark, and the letters are still read.
const SOFT: [u32; 5] = [0xffe88f, 0xb9efaa, 0xa9dcff, 0xffbbdc, 0xffcd9c];
/// The same for words and drawings, which on white have to be darker.
const STRONG: [u32; 6] = [0x000000, 0xa66300, 0x1f7a3a, 0x1d5fd1, 0xc2186b, 0xc8371b];
/// A line under some text, or through it, is black as in a book.
const LINE: [u32; 1] = [0x000000];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Highlight,
    Underline,
    Strike,
    /// A comment on its own, shown as a small mark.
    Comment,
    /// Written on the page.
    Words,
    Drawing,
    /// Put on the page, as a signature in a PNG; or a stamp of another program.
    Picture,
    /// Made by another program: read, but not made here.
    Other,
}

impl Kind {
    /// The colours to choose from, for this kind of note.
    pub fn colours(self) -> &'static [u32] {
        match self {
            Self::Highlight | Self::Comment => &SOFT,
            Self::Underline | Self::Strike => &LINE,
            Self::Words | Self::Drawing => &STRONG,
            Self::Picture | Self::Other => &[],
        }
    }

    pub fn colour(self, which: usize) -> u32 {
        let all = self.colours();
        all.get(which % all.len().max(1)).copied().unwrap_or_default()
    }

    fn markup(self) -> Option<Markup> {
        match self {
            Self::Highlight => Some(Markup::Highlight),
            Self::Underline => Some(Markup::Underline),
            Self::Strike => Some(Markup::StrikeOut),
            _ => None,
        }
    }

    /// Whether it is on the text of the page.
    pub fn marks(self) -> bool {
        self.markup().is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub page: usize,
    /// Its place among the ones of its page: with that, what it is called by.
    pub index: usize,
    pub kind: Kind,
    pub rect: Rect,
    /// The lines of text it marks.
    pub parts: Vec<Rect>,
    pub colour: Option<u32>,
    pub author: String,
    /// The comment, or what is written on the page.
    pub words: String,
    /// Who answered, and what.
    pub replies: Vec<(String, String)>,
    /// Not to be changed, says who made it.
    pub locked: bool,
    /// The letters of what is written on the page, and their size in points.
    pub letters: Option<(Face, f32)>,
}

/// A picture is not kept bigger than this on either side: more would only weigh on the file.
const SHARPEST: u32 = 2000;

/// A picture ready to be put in a file.
pub struct Picture {
    pub wide: u32,
    pub high: u32,
    colours: Vec<u8>,
    /// Whether the colours are a JPEG, and not one after the other.
    jpeg: bool,
    /// How much each point covers what is under it, if any lets something through.
    cover: Option<Vec<u8>>,
}

/// Whether a file is a picture, by its name.
pub fn picture(path: &Path) -> bool {
    ImageFormat::from_path(path).is_ok_and(|format| format.reading_enabled())
}

impl Picture {
    /// Slow with a big one: not for the thread of the window.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::read(std::fs::read(path).map_err(|e| e.to_string())?, false)
    }

    /// `as_is` keeps a photograph as it came, with all that is written in it besides: not for one's own pictures, which
    /// may say where they were taken.
    pub fn read(bytes: Vec<u8>, as_is: bool) -> Result<Self, String> {
        fn said(why: impl Display) -> String {
            why.to_string()
        }
        let reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(said)?;
        let photo = reader.format() == Some(ImageFormat::Jpeg);
        let mut decoder = reader.into_decoder().map_err(said)?;
        // A camera held on its side writes that down, and turns nothing.
        let way = decoder.orientation().map_err(said)?;
        let (wide, high) = decoder.dimensions();
        if as_is
            && photo
            && way == Orientation::NoTransforms
            && decoder.original_color_type() == ExtendedColorType::Rgb8
            && (1..=SHARPEST).contains(&wide.max(high))
        {
            drop(decoder);
            return Ok(Self {
                wide,
                high,
                colours: bytes,
                jpeg: true,
                cover: None,
            });
        }
        let mut picture = DynamicImage::from_decoder(decoder).map_err(said)?;
        picture.apply_orientation(way);
        if picture.width().max(picture.height()) > SHARPEST {
            picture = picture.resize(SHARPEST, SHARPEST, image::imageops::FilterType::Lanczos3);
        }
        let (wide, high) = (picture.width(), picture.height());
        if wide == 0 || high == 0 {
            return Err("an empty picture".into());
        }
        if photo {
            let mut colours = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut colours, 92)
                .encode_image(&picture.to_rgb8())
                .map_err(said)?;
            return Ok(Self {
                wide,
                high,
                colours,
                jpeg: true,
                cover: None,
            });
        }
        Ok(Self::drawn(&picture.to_rgba8()))
    }

    pub fn drawn(all: &image::RgbaImage) -> Self {
        let cover: Vec<u8> = all.pixels().map(|p| p.0[3]).collect();
        Self {
            wide: all.width(),
            high: all.height(),
            colours: all.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect(),
            jpeg: false,
            cover: cover.iter().any(|&a| a < 255).then_some(cover),
        }
    }

    /// Writes it in the file, and says under what number.
    pub fn put(&self, cos: &mut Cos) -> pdfcraft_cos::ObjRef {
        let about = |colours: &str| {
            let mut dict = Dict::new();
            dict.set(b"Type".to_vec(), Object::name("XObject"));
            dict.set(b"Subtype".to_vec(), Object::name("Image"));
            dict.set(b"Width".to_vec(), Object::Int(i64::from(self.wide)));
            dict.set(b"Height".to_vec(), Object::Int(i64::from(self.high)));
            dict.set(b"BitsPerComponent".to_vec(), Object::Int(8));
            dict.set(b"ColorSpace".to_vec(), Object::name(colours));
            dict
        };
        let mut dict = about("DeviceRGB");
        if let Some(cover) = &self.cover {
            let mask = cos.add(Object::Stream(Stream::flate(about("DeviceGray"), cover)));
            dict.set(b"SMask".to_vec(), Object::Ref(mask));
        }
        let stream = if self.jpeg {
            dict.set(b"Filter".to_vec(), Object::name("DCTDecode"));
            Stream::from_raw(dict, self.colours.clone())
        } else {
            Stream::flate(dict, &self.colours)
        };
        cos.add(Object::Stream(stream))
    }
}

/// A note to be made.
pub enum New {
    Mark(Kind, Vec<Quad>),
    Comment(Point),
    /// Where the words begin, how wide they can be, and in what letters.
    Words(Point, f32, Face, f32),
    Drawing(Vec<Vec<Point>>),
}

fn hex([r, g, b]: [f32; 3]) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    u32::from_be_bytes([0, byte(r), byte(g), byte(b)])
}

fn rgb(hex: u32) -> [f64; 3] {
    let [_, r, g, b] = hex.to_be_bytes();
    [r, g, b].map(|v| f64::from(v) / 255.0)
}

fn around(points: &[f32], sheet: &PageInfo) -> Rect {
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in points.as_chunks::<2>().0 {
        let [x, y] = sheet.user_to_view(x, y);
        rect = [rect[0].min(x), rect[1].min(y), rect[2].max(x), rect[3].max(y)];
    }
    rect
}

/// A part of a page in the units of the file.
fn user_rect([x0, y0, x1, y1]: Rect, sheet: &PageInfo) -> [f64; 4] {
    let user = |x: f32, y: f32| sheet.view_to_user_f64(f64::from(x), f64::from(y));
    let ([ax, ay], [bx, by]) = (user(x0, y0), user(x1, y1));
    [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
}

/// How long a point of the page is in the units of the file: not one in some very big drawings.
fn unit(sheet: &PageInfo) -> f64 {
    let ([ax, ay], [bx, by]) = (sheet.view_to_user_f64(0.0, 0.0), sheet.view_to_user_f64(1.0, 0.0));
    let long = (bx - ax).hypot(by - ay);
    if long.is_finite() && long > 0.0 { long } else { 1.0 }
}

fn place(s: &Summary, sheet: &PageInfo) -> Rect {
    if !s.no_rotate {
        return around(&s.rect, sheet);
    }
    // Upright however the page is turned, hanging from its top left corner.
    let [x0, y0, x1, y1] = s.rect;
    let ([x, y], unit) = (sheet.user_to_view(x0, y1), unit(sheet) as f32);
    [x, y, x + (x1 - x0) / unit, y + (y1 - y0) / unit]
}

/// Where a note is in the file.
fn reference(cos: &Cos, pages: &[ObjRef], page: usize, index: usize) -> Option<ObjRef> {
    let page = cos.get(*pages.get(page)?);
    let notes = cos.resolve(page.as_dict()?.get(b"Annots")?);
    notes.as_array()?.get(index)?.as_ref()
}

fn place_of(cos: &Cos, pages: &[ObjRef], page: usize, note: ObjRef) -> Option<usize> {
    let page = cos.get(*pages.get(page)?);
    let notes = cos.resolve(page.as_dict()?.get(b"Annots")?);
    notes.as_array()?.iter().position(|one| one.as_ref() == Some(note))
}

/// The notes of the file, down the pages. The answers go with what they answer to.
pub fn list(cos: &Cos, sheets: &[PageInfo]) -> Vec<Note> {
    let all = annot::summaries(cos);
    let written = all.iter().any(|s| s.subtype == "FreeText");
    let pages = if written {
        annot::page_refs(cos).unwrap_or_default()
    } else {
        Vec::new()
    };
    let letters = |s: &Summary, sheet: &PageInfo| {
        let note = cos.get(reference(cos, &pages, s.page, s.index)?);
        let note = note.as_dict()?;
        let style = text_style::text_style(note, text_style::dr_face(cos, note));
        let face = Face::of(text_style::resource_name(style.face));
        Some((face, (style.size / unit(sheet)) as f32))
    };
    let mut notes: Vec<Note> = all
        .iter()
        .filter(|s| s.parent.is_none())
        .filter_map(|s| {
            let sheet = sheets.get(s.page)?;
            Some(Note {
                page: s.page,
                index: s.index,
                kind: match s.subtype.as_str() {
                    "Highlight" => Kind::Highlight,
                    "Underline" | "Squiggly" => Kind::Underline,
                    "StrikeOut" => Kind::Strike,
                    "Text" => Kind::Comment,
                    "FreeText" => Kind::Words,
                    "Ink" => Kind::Drawing,
                    "Stamp" => Kind::Picture,
                    _ => Kind::Other,
                },
                rect: place(s, sheet),
                parts: s.quads.iter().map(|quad| around(quad, sheet)).collect(),
                colour: s.color.map(hex),
                author: s.author.clone().unwrap_or_default(),
                words: s.contents.clone().unwrap_or_default(),
                replies: Vec::new(),
                locked: s.locked,
                letters: if s.subtype == "FreeText" {
                    letters(s, sheet)
                } else {
                    None
                },
            })
        })
        .collect();
    let parents: HashMap<_, _> = all
        .iter()
        .filter_map(|s| Some(((s.page, s.index), s.parent?)))
        .collect();
    for s in all.iter().filter(|s| !s.grouped && s.state.is_none()) {
        let (Some(mut to), Some(words)) = (s.parent, &s.contents) else {
            continue;
        };
        // An answer to an answer. A file may have them go round in a circle.
        for _ in 0..64 {
            match parents.get(&to) {
                Some(&up) => to = up,
                None => break,
            }
        }
        if let Some(note) = notes.iter_mut().find(|note| (note.page, note.index) == to) {
            note.replies.push((s.author.clone().unwrap_or_default(), words.clone()));
        }
    }
    notes.sort_by(|a, b| {
        let down = |note: &Note| (note.page, note.rect[1], note.rect[0]);
        let ((p, y, x), (q, v, u)) = (down(a), down(b));
        p.cmp(&q).then(y.total_cmp(&v)).then(x.total_cmp(&u))
    });
    notes
}

/// The lines of some letters, each with its corners in the order they are read.
pub fn quads(text: &PageText, letters: Range<usize>) -> Vec<Quad> {
    text.line_rects(letters.clone())
        .into_iter()
        .map(|rect| {
            let [x0, y0, x1, y1] = rect;
            let way = letters
                .clone()
                .filter_map(|i| text.glyphs.get(i))
                .find(|g| inside(middle(g.rect), rect, 0.0))
                .map_or([1.0, 0.0], |g| g.direction);
            match (way[0].abs() >= way[1].abs(), way[0] >= 0.0, way[1] >= 0.0) {
                (true, true, _) => [[x0, y0], [x1, y0], [x0, y1], [x1, y1]],
                (true, false, _) => [[x1, y1], [x0, y1], [x1, y0], [x0, y0]],
                (false, _, true) => [[x1, y0], [x1, y1], [x0, y0], [x0, y1]],
                (false, _, false) => [[x0, y1], [x0, y0], [x1, y1], [x1, y0]],
            }
        })
        .collect()
}

fn middle([x0, y0, x1, y1]: Rect) -> Point {
    [(x0 + x1) * 0.5, (y0 + y1) * 0.5]
}

fn inside([x, y]: Point, [x0, y0, x1, y1]: Rect, more: f32) -> bool {
    x >= x0 - more && x <= x1 + more && y >= y0 - more && y <= y1 + more
}

/// Whether a path comes within that much of a part of the page.
fn touches(path: &[Point], rect: Rect, more: f32) -> bool {
    let steps = path.windows(2).flat_map(|pair| {
        let [[ax, ay], [bx, by]] = [pair[0], pair[1]];
        // Between two points of a quick hand there may be a whole line of text.
        let many = ((bx - ax).hypot(by - ay) / 2.0).ceil().clamp(1.0, 500.0);
        (0..many as u16).map(move |i| {
            let along = f32::from(i) / many;
            [ax + (bx - ax) * along, ay + (by - ay) * along]
        })
    });
    steps.chain(path.last().copied()).any(|at| inside(at, rect, more))
}

/// The note at a point of a page: the last drawn is the one on top.
pub fn under(notes: &[Note], page: usize, at: Point) -> Option<&Note> {
    let here = |note: &&Note| {
        note.page == page
            && if note.parts.is_empty() {
                inside(at, note.rect, 2.0)
            } else {
                note.parts.iter().any(|&part| inside(at, part, 1.0))
            }
    };
    notes.iter().filter(here).max_by_key(|note| note.index)
}

/// What is under a mark, on one line.
pub fn phrase(text: &PageText, parts: &[Rect]) -> String {
    let marked = |i: usize| {
        let at = text.glyphs.get(i).map(|g| middle(g.rect));
        at.is_some_and(|at| parts.iter().any(|&part| inside(at, part, 0.0)))
    };
    let mut pieces = Vec::new();
    let mut from = None;
    for i in 0..=text.glyphs.len() {
        match (marked(i), from) {
            (true, None) => from = Some(i),
            (false, Some(start)) => {
                pieces.push(text.text_of(start..i));
                from = None;
            }
            _ => {}
        }
    }
    let all = pieces.join(" ");
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// All the notes in a text of their own: page by page, what is marked and what is said of it.
pub fn markdown(
    title: &str,
    notes: &[Note],
    sheets: &[PageInfo],
    texts: &HashMap<usize, Arc<PageText>>,
    page_name: &str,
    kind_name: impl Fn(Kind) -> &'static str,
) -> String {
    let mut out = format!("# {}\n", title.trim());
    let mut last = None;
    // A signature is no note to write from.
    let said = |note: &&Note| note.kind != Kind::Picture || !note.words.trim().is_empty();
    for note in notes.iter().filter(said) {
        if last.replace(note.page) != Some(note.page) {
            let number = (note.page + 1).to_string();
            let label = sheets.get(note.page).map_or("", |sheet| sheet.label.trim());
            out += &format!("\n## {page_name} {number}");
            // What is printed on it, where it is not the same: that is the one to quote.
            if !label.is_empty() && label != number {
                out += &format!(" ({label})");
            }
            out.push('\n');
        }
        let marked = texts.get(&note.page).filter(|_| note.kind.marks());
        let marked = marked.map(|text| phrase(text, &note.parts)).unwrap_or_default();
        let words = note.words.trim();
        if !marked.is_empty() {
            out += &format!("\n> “{marked}”\n");
        } else if note.kind.marks() || words.is_empty() {
            out += &format!("\n*{}*\n", kind_name(note.kind));
        }
        // Some programs copy what is marked in the comment.
        if !words.is_empty() && words != marked {
            out += &format!("\n{words}\n");
        }
        for (author, words) in &note.replies {
            let author = if author.is_empty() { "–" } else { author };
            out += &format!("\n- {author}: {}\n", words.trim());
        }
    }
    out
}

/// The box of what is written on a page, no wider than the room there is.
fn boxed(words: &str, face: Face, letters: f64, wide: f64) -> (f64, f64) {
    let room = 2.0 * f64::from(ROOM);
    let longest = words
        .lines()
        .map(|line| face.long(line, letters))
        .fold(letters, f64::max);
    // A little more than they take, or the last word would go on a line of its own.
    let inner = (longest + 0.5).min((wide - room).max(letters));
    // The engine divides the lines as if they were in its own letters: where they all fit, there is nothing to divide.
    let lines: Vec<String> = if inner > longest {
        words.lines().map(str::to_owned).collect()
    } else {
        appearance::wrap(words, letters, inner)
    };
    (inner + room, appearance::text_lines_height(&lines, letters) + room)
}

/// Writes down the letters of a note, to be drawn anew with them.
fn in_letters(cos: &mut Cos, page: usize, index: usize, face: Face, size: f64) -> Result<(), AnnotError> {
    let missing = AnnotError::NoSuchAnnotation { page, index };
    let place = reference(cos, &annot::page_refs(cos)?, page, index).ok_or(missing)?;
    cos.update_dict(place, |note| {
        let look = note.get(b"DA").and_then(Object::as_string).map(PdfString::to_text);
        // "0 0 1 rg /Helv 12 Tf": the two words before the last are the ones to change.
        let mut look: Vec<String> = look.unwrap_or_default().split_whitespace().map(str::to_owned).collect();
        let name = look
            .iter()
            .position(|word| word == "Tf")
            .and_then(|at| at.checked_sub(2));
        if let Some([name, high, ..]) = name.and_then(|at| look.get_mut(at..)) {
            *name = format!("/{}", face.code());
            *high = format!("{size:.3}");
        }
        note.set(b"DA".to_vec(), PdfString::text(&look.join(" ")));
        // These say the same in other words, and are written again with the size.
        note.remove(b"DS");
        note.remove(b"RC");
    })?;
    Ok(())
}

/// A letter that cannot be drawn among what is written on a page: there, "?" would be seen.
pub fn undrawn(words: &str) -> Option<char> {
    let mut note = Dict::new();
    note.set(b"Subtype".to_vec(), Object::name("FreeText"));
    note.set(b"Contents".to_vec(), PdfString::text(words));
    appearance::undrawable_text(&note).map(|(_, letter)| letter)
}

/// Counts what is made here.
static MADE: AtomicU32 = AtomicU32::new(1);

/// When a change is made, and a name nobody else has for what is made.
fn meta() -> Meta {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Meta {
        date: Some(pdf_date(now.as_secs() as i64)),
        id: format!("velina-{:x}-{}", now.as_nanos(), MADE.fetch_add(1, Ordering::Relaxed)),
    }
}

impl Draft {
    /// Changes the notes, all or nothing.
    fn change<T>(&mut self, work: impl FnOnce(&mut Cos, &Meta) -> Result<T, AnnotError>) -> Result<T, String> {
        let mut cos = self.cos.clone();
        let done = catch_unwind(AssertUnwindSafe(|| {
            let out = work(&mut cos, &meta())?;
            let notes = list(&cos, &self.sheets);
            Ok::<_, AnnotError>((out, notes))
        }));
        let (out, notes) = done
            .map_err(|_| "the file is damaged".to_owned())?
            .map_err(|why| why.to_string())?;
        self.cos = cos;
        self.notes = Arc::new(notes);
        Ok(out)
    }

    pub fn sheets(&self) -> &[PageInfo] {
        &self.sheets
    }

    pub fn find(&self, page: usize, index: usize) -> Option<&Note> {
        self.notes.iter().find(|note| (note.page, note.index) == (page, index))
    }

    /// Makes a note, and says its place among the ones of its page.
    pub fn note(&mut self, page: usize, new: New, colour: usize, words: &str, author: &str) -> Result<usize, String> {
        let Some(sheet) = self.sheets.get(page).cloned() else {
            return Err("no such page".into());
        };
        let user = |[x, y]: Point| sheet.view_to_user_f64(f64::from(x), f64::from(y));
        let unit = unit(&sheet);
        let mut style = Style::default();
        let mut lettered = None;
        let (kind, shape) = match new {
            New::Mark(kind, quads) => {
                let quads = quads.into_iter().map(|quad| {
                    let [[a, b], [c, d], [e, f], [g, h]] = quad.map(user);
                    [a, b, c, d, e, f, g, h]
                });
                let markup = kind.markup().unwrap_or(Markup::Highlight);
                (
                    kind,
                    Shape::TextMarkup {
                        kind: markup,
                        quads: quads.collect(),
                    },
                )
            }
            New::Comment([x, y]) => {
                // Not past the edge, where only half of it would be seen.
                let at = [
                    x.min(sheet.width - STICKY).max(0.0),
                    y.min(sheet.height - STICKY).max(0.0),
                ];
                let icon = NoteIcon::Comment;
                (Kind::Comment, Shape::Note { at: user(at), icon })
            }
            New::Words([x, y], wide, face, size) => {
                lettered = Some((face, size));
                let (w, h) = boxed(words, face, f64::from(size), f64::from(wide));
                style.width = 0.0;
                (
                    Kind::Words,
                    Shape::TextBox {
                        rect: user_rect([x, y, x + w as f32, y + h as f32], &sheet),
                        font_size: f64::from(size) * unit,
                    },
                )
            }
            New::Drawing(strokes) => {
                style.width = f64::from(THICK) * unit;
                let strokes = strokes.into_iter().map(|stroke| {
                    // One point alone is a dot: a line with no length would not be drawn.
                    let dot = stroke.first().filter(|_| stroke.len() == 1).map(|[x, y]| [x + 0.1, *y]);
                    stroke.iter().copied().chain(dot).map(user).collect()
                });
                (
                    Kind::Drawing,
                    Shape::Ink {
                        strokes: strokes.collect(),
                    },
                )
            }
        };
        style.color = rgb(kind.colour(colour));
        let new = NewAnnotation {
            page,
            shape,
            style,
            contents: words.to_owned(),
            author: author.to_owned(),
        };
        self.change(|cos, meta| {
            let index = annot::add_annotation(cos, &new, meta)?;
            if let Some((face, size)) = lettered.filter(|(face, _)| *face != Face::Sans) {
                let size = f64::from(size) * unit;
                in_letters(cos, page, index, face, size)?;
                annot::set_font_size(cos, page, index, size, meta)?;
            }
            Ok(index)
        })
    }

    /// Writes the words of a note in other letters, no wider than that.
    pub fn letter(&mut self, page: usize, index: usize, face: Face, size: f32, wide: f32) -> Result<(), String> {
        let (Some(sheet), Some(note)) = (self.sheets.get(page).cloned(), self.find(page, index).cloned()) else {
            return Err("no such note".into());
        };
        let (w, h) = boxed(&note.words, face, f64::from(size), f64::from(wide));
        let [x, y, ..] = note.rect;
        let rect = user_rect([x, y, x + w as f32, y + h as f32], &sheet);
        self.change(|cos, meta| {
            let size = f64::from(size) * unit(&sheet);
            in_letters(cos, page, index, face, size)?;
            // Only then as big as it needs to be: measured in the old ones, a line may not fit, and by itself a box
            // grows but never gets smaller.
            annot::set_rect(cos, page, index, rect, meta)?;
            annot::set_font_size(cos, page, index, size, meta)
        })
    }

    /// Moves a note by so much across and down the page.
    pub fn shift(&mut self, page: usize, index: usize, by: Point) -> Result<(), String> {
        let Some(sheet) = self.sheets.get(page).cloned() else {
            return Err("no such page".into());
        };
        let [ax, ay] = sheet.view_to_user_f64(0.0, 0.0);
        let [bx, by] = sheet.view_to_user_f64(f64::from(by[0]), f64::from(by[1]));
        self.change(|cos, meta| annot::move_annotation(cos, page, index, bx - ax, by - ay, meta))?;
        // Never the same twice, not even after going back and moving something else.
        self.moved = MADE.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Puts a picture on a page, upright as the page is seen.
    pub fn stamp(&mut self, page: usize, picture: &Picture, rect: Rect, author: &str) -> Result<usize, String> {
        let Some(sheet) = self.sheets.get(page).cloned() else {
            return Err("no such page".into());
        };
        self.change(|cos, meta| {
            let shape = Shape::CustomStamp {
                rect: user_rect(rect, &sheet),
                // Under this name the engine keeps it upright on a page that lies on its side.
                name: "Signature".into(),
                picture: picture.put(cos),
                image: true,
                size: (f64::from(picture.wide), f64::from(picture.high)),
                line: None,
            };
            let new = NewAnnotation {
                page,
                shape,
                style: Style::default(),
                contents: String::new(),
                author: author.to_owned(),
            };
            annot::add_annotation(cos, &new, meta)
        })
    }

    /// Moves a picture, or makes it bigger or smaller.
    pub fn reshape(&mut self, page: usize, index: usize, rect: Rect) -> Result<(), String> {
        let Some(sheet) = self.sheets.get(page).cloned() else {
            return Err("no such page".into());
        };
        self.change(|cos, meta| annot::set_rect(cos, page, index, user_rect(rect, &sheet), meta))
    }

    pub fn reword(&mut self, page: usize, index: usize, words: &str) -> Result<(), String> {
        self.change(|cos, meta| annot::set_contents(cos, page, index, words, meta))
    }

    pub fn recolour(&mut self, page: usize, index: usize, colour: u32) -> Result<(), String> {
        let style = StyleChange::new(Some(rgb(colour)), None, None, None);
        self.change(|cos, meta| annot::set_style(cos, page, index, style, meta))
    }

    pub fn delete(&mut self, page: usize, index: usize) -> Result<(), String> {
        self.change(|cos, _| annot::delete_annotation(cos, page, index))
    }

    /// Passes the eraser on a page: a drawing loses what is under it, a mark goes whole. Says if anything went.
    pub fn rub(&mut self, page: usize, path: &[Point]) -> Result<bool, String> {
        let Some(sheet) = self.sheets.get(page).cloned() else {
            return Ok(false);
        };
        let inner: Vec<[f64; 2]> = path
            .iter()
            .map(|&[x, y]| sheet.view_to_user_f64(f64::from(x), f64::from(y)))
            .collect();
        let reach = f64::from(RUBBER) * unit(&sheet);
        let pages = annot::page_refs(&self.cos).unwrap_or_default();
        let under = |note: &&Note| match note.kind {
            Kind::Drawing => touches(path, note.rect, RUBBER),
            _ => note.kind.marks() && note.parts.iter().any(|&part| touches(path, part, 0.0)),
        };
        // shortcut: a note written straight in the list of its page has no reference, and is only deleted by its menu.
        let victims: Vec<(ObjRef, Kind)> = self
            .notes
            .iter()
            .filter(|note| note.page == page && !note.locked)
            .filter(under)
            .filter_map(|note| Some((reference(&self.cos, &pages, page, note.index)?, note.kind)))
            .collect();
        if victims.is_empty() {
            return Ok(false);
        }
        self.change(|cos, meta| {
            let mut rubbed = false;
            for (victim, kind) in victims {
                // What went before it may have moved it along.
                let Some(index) = place_of(cos, &pages, page, victim) else {
                    continue;
                };
                if kind == Kind::Drawing {
                    rubbed |= annot::erase_ink(cos, page, index, &inner, reach, meta)?;
                } else {
                    annot::delete_annotation(cos, page, index)?;
                    rubbed = true;
                }
            }
            Ok(rubbed)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::{Copy, Paper, Unsaved, stamp};
    use crate::turn::Turn;
    use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind, inspect};
    use std::path::{Path, PathBuf};

    fn file(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
    }

    fn read(path: &Path) -> Draft {
        let bytes = Arc::new(std::fs::read(path).expect("it is there"));
        let info = inspect(bytes.clone(), None).expect("it is a PDF");
        Draft::open(&bytes, None, &info).0.expect("it can be written on")
    }

    fn text(path: &Path, page: usize) -> Arc<PageText> {
        let bytes = Arc::new(std::fs::read(path).expect("it is there"));
        let mut renderer = PageRenderer::new(bytes, RenderConfig::default());
        let request = RenderRequest {
            page,
            kind: RequestKind::Text,
            scale: 1.0,
            ..Default::default()
        };
        renderer.render(request).text.expect("it has text")
    }

    /// Written in a copy of the file, and read again from there.
    fn saved(draft: &Draft, from: &Path) -> Draft {
        let home = tempfile::tempdir().expect("a folder");
        let mine = home.path().join("mine.pdf");
        std::fs::copy(from, &mine).expect("copied");
        let bytes = Arc::new(std::fs::read(&mine).expect("it is there"));
        let copy = Copy {
            draft: Some(draft.clone()),
            paper: Arc::new(Paper::new(bytes.clone(), None)),
            password: None,
            pages: draft.sheets.len(),
            original: mine.clone(),
            turn: Turn::default(),
        };
        copy.save_over(&mine, stamp(&mine)).expect("it is saved");
        let now = std::fs::read(&mine).expect("it is there");
        // Only added to: what was there is there, to the letter.
        assert!(now.starts_with(&bytes) && now.len() > bytes.len());
        read(&mine)
    }

    fn close(a: Rect, b: Rect) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1)
    }

    #[test]
    fn a_phrase_is_marked_and_found_again() {
        let path = file("sample.pdf");
        let (mut draft, text) = (read(&path), text(&path, 0));
        let found = text.find("line 3").first().cloned().expect("it is written there");
        let corners = quads(&text, found.clone());
        for (colour, kind) in [Kind::Highlight, Kind::Underline, Kind::Strike].into_iter().enumerate() {
            let new = New::Mark(kind, corners.clone());
            draft.note(0, new, colour, "mine", "Emiliano").expect("it is made");
        }
        let after = saved(&draft, &path);
        let kinds: Vec<_> = after.notes.iter().map(|n| n.kind).collect();
        assert_eq!(kinds, [Kind::Highlight, Kind::Underline, Kind::Strike]);
        for (colour, note) in after.notes.iter().enumerate() {
            assert!(close(note.parts[0], text.line_rects(found.clone())[0]));
            assert_eq!(phrase(&text, &note.parts), text.text_of(found.clone()));
            assert_eq!((note.words.as_str(), note.author.as_str()), ("mine", "Emiliano"));
            assert_eq!(note.colour, Some(note.kind.colour(colour)));
        }
    }

    #[test]
    fn comments_words_and_drawings_stay_where_they_are_put() {
        let path = file("sample.pdf");
        let mut draft = read(&path);
        draft
            .note(1, New::Comment([100.0, 200.0]), 0, "why?", "")
            .expect("made");
        let words = New::Words([50.0, 300.0], 200.0, Face::Serif, 14.0);
        draft.note(1, words, 2, "è così\nor not", "").expect("made");
        let line = vec![vec![[60.0, 400.0], [160.0, 400.0]], vec![[80.0, 420.0]]];
        draft.note(1, New::Drawing(line), 3, "", "").expect("made");
        let after = saved(&draft, &path);
        let kinds: Vec<_> = after.notes.iter().map(|n| (n.page, n.kind)).collect();
        assert_eq!(kinds, [(1, Kind::Comment), (1, Kind::Words), (1, Kind::Drawing)]);
        assert!(close(after.notes[0].rect, [100.0, 200.0, 120.0, 220.0]));
        let [x, y, right, _] = after.notes[1].rect;
        assert!((x - 50.0).abs() < 0.1 && (y - 300.0).abs() < 0.1 && right < 120.0);
        assert_eq!(after.notes[1].words, "è così\nor not");
        assert_eq!(after.notes[1].letters, Some((Face::Serif, 14.0)));
        assert!(under(&after.notes, 1, [110.0, 210.0]).is_some_and(|n| n.kind == Kind::Comment));
        assert!(under(&after.notes, 0, [110.0, 210.0]).is_none());
    }

    #[test]
    fn a_note_changes_and_goes() {
        let mut draft = read(&file("sample.pdf"));
        let at = draft.note(0, New::Comment([10.0, 10.0]), 0, "one", "").expect("made");
        draft.reword(0, at, "two").expect("changed");
        draft.recolour(0, at, Kind::Comment.colour(3)).expect("changed");
        let note = draft.find(0, at).expect("it is there");
        assert_eq!(
            (note.words.as_str(), note.colour),
            ("two", Some(Kind::Comment.colour(3)))
        );
        draft.delete(0, at).expect("deleted");
        assert!(draft.notes.is_empty());
        assert!(draft.reword(0, at, "three").is_err());
    }

    #[test]
    fn a_note_moves_and_its_letters_change() {
        let path = file("noted.pdf");
        for page in [0, 1] {
            let mut draft = read(&path);
            let new = New::Words([100.0, 300.0], 200.0, Face::Sans, 24.0);
            let at = draft.note(page, new, 0, "Testo libero", "").expect("made");
            let big = draft.find(page, at).expect("it is there").rect;
            draft.letter(page, at, Face::Mono, 10.0, 200.0).expect("changed");
            draft.shift(page, at, [30.0, -50.0]).expect("moved");
            let after = saved(&draft, &path);
            let note = after.find(page, at).expect("it is there");
            assert_eq!(note.letters, Some((Face::Mono, 10.0)));
            let [x0, y0, x1, y1] = note.rect;
            assert!((x0 - 130.0).abs() < 0.2 && (y0 - 250.0).abs() < 0.2, "{note:?}");
            assert!(
                x1 - x0 < big[2] - big[0] && y1 - y0 < big[3] - big[1],
                "{note:?} {big:?}"
            );
        }
        // A comment too, on a page that lies on its side.
        let mut draft = read(&path);
        let (at, was) = draft
            .notes
            .iter()
            .find(|n| n.page == 1 && n.kind == Kind::Comment)
            .map(|n| (n.index, n.rect))
            .expect("it is there");
        draft.shift(1, at, [15.0, 25.0]).expect("moved");
        let now = draft.find(1, at).expect("it is there").rect;
        assert!(close(now, [was[0] + 15.0, was[1] + 25.0, was[2] + 15.0, was[3] + 25.0]));
    }

    #[test]
    fn a_note_with_no_drawing_of_its_own_is_seen_where_it_is_moved() {
        let mut draft = read(&file("noted.pdf"));
        let paper = Paper::new(
            Arc::new(std::fs::read(file("noted.pdf")).expect("it is there")),
            Some(&draft),
        );
        let draw = |paper: &Paper| {
            let mut renderer = PageRenderer::new(paper.latest().1, RenderConfig::default());
            let request = RenderRequest {
                page: 1,
                scale: 1.0,
                ..Default::default()
            };
            renderer.render(request).rgba.to_vec()
        };
        let before = draw(&paper);
        let first = draft.clone();
        let at = draft.notes.iter().find(|n| n.page == 1 && n.kind == Kind::Comment);
        let at = at.expect("it is there").index;
        draft.shift(1, at, [100.0, 60.0]).expect("moved");
        paper.change(&draft);
        let after = draw(&paper);
        assert!(after != before);
        // As if drawn for the first time, and the same going back.
        assert!(after == draw(&Paper::new(Arc::default(), Some(&draft))));
        paper.change(&first);
        assert!(draw(&paper) == before);
    }

    #[test]
    fn the_eraser_cuts_a_drawing_and_takes_a_mark() {
        let path = file("sample.pdf");
        let (mut draft, text) = (read(&path), text(&path, 0));
        let across: Vec<Point> = (0..=20).map(|i| [100.0 + 10.0 * i as f32, 500.0]).collect();
        draft.note(0, New::Drawing(vec![across]), 0, "", "").expect("made");
        let found = text.find("line 3").first().cloned().expect("it is written there");
        let corners = quads(&text, found.clone());
        draft
            .note(0, New::Mark(Kind::Highlight, corners), 0, "", "")
            .expect("made");
        assert_eq!(draft.rub(0, &[[400.0, 500.0], [400.0, 520.0]]), Ok(false));
        assert_eq!(draft.rub(0, &[[200.0, 480.0], [200.0, 520.0]]), Ok(true));
        assert_eq!(draft.notes.len(), 2, "cut in two, it is still one drawing");
        let [x0, y0, x1, y1] = text.line_rects(found)[0];
        // Across the line in one quick move, with no point on it.
        let quick = [[(x0 + x1) / 2.0, y0 - 30.0], [(x0 + x1) / 2.0, y1 + 30.0]];
        assert_eq!(draft.rub(0, &quick), Ok(true));
        assert!(draft.notes.iter().all(|n| n.kind == Kind::Drawing));
    }

    #[test]
    fn the_notes_of_other_programs_are_read() {
        let draft = read(&file("noted.pdf"));
        let kinds: Vec<_> = draft.notes.iter().map(|n| (n.page, n.kind)).collect();
        assert_eq!(
            kinds,
            [
                (0, Kind::Highlight),
                (0, Kind::Comment),
                (1, Kind::Comment),
                (1, Kind::Other)
            ]
        );
        assert_eq!(draft.notes[0].words, "A remark");
        assert_eq!(
            draft.notes[0].replies,
            [("Ann".into(), "I agree".into()), ("Bob".into(), "Me too".into())]
        );
        // Its page lies on its side in the file: a comment stands up all the same.
        let [x0, y0, x1, y1] = draft.notes[2].rect;
        assert!((x1 - x0 - 20.0).abs() < 0.1 && (y1 - y0 - 20.0).abs() < 0.1);
        assert!(x0 > 0.0 && y0 > 0.0 && x1 < draft.sheets[1].width && y1 < draft.sheets[1].height);
    }

    #[test]
    fn a_page_on_its_side_is_marked_as_it_is_read() {
        let path = file("noted.pdf");
        let (mut draft, text) = (read(&path), text(&path, 1));
        let found = text.find("sideways").first().cloned().expect("it is written there");
        let index = draft
            .note(1, New::Mark(Kind::Underline, quads(&text, found.clone())), 0, "", "")
            .expect("made");
        let note = draft.find(1, index).expect("it is there");
        assert!(close(note.parts[0], text.line_rects(found.clone())[0]));
        assert_eq!(phrase(&text, &note.parts), text.text_of(found));
        let words = New::Words([40.0, 60.0], 300.0, Face::Sans, 12.0);
        let index = draft.note(1, words, 0, "written here", "").expect("made");
        let [x0, y0, x1, y1] = draft.find(1, index).expect("it is there").rect;
        assert!((x0 - 40.0).abs() < 0.1 && (y0 - 60.0).abs() < 0.1 && x1 - x0 > y1 - y0);
    }

    #[test]
    fn who_made_the_file_has_a_say() {
        assert!(!read(&file("closed.pdf")).notable);
        assert!(read(&file("signed.pdf")).signed);
        let plain = read(&file("sample.pdf"));
        assert!(plain.notable && !plain.signed);
        // The one being looked at has gone in the meantime.
        let copy = Copy {
            draft: Some(plain),
            paper: Arc::new(Paper::new(Arc::default(), None)),
            password: None,
            pages: 3,
            original: PathBuf::new(),
            turn: Turn::default(),
        };
        let gone = copy.save_over(Path::new("/nowhere/gone.pdf"), None);
        assert!(matches!(gone, Err(Unsaved::Failed(_))));
    }

    #[test]
    fn a_picture_goes_on_the_page_and_lets_it_through() {
        let home = tempfile::tempdir().expect("a folder");
        let mine = home.path().join("mine.png");
        // Black on the left, and nothing on the right.
        let half = image::RgbaImage::from_fn(40, 20, |x, _| image::Rgba([0, 0, 0, if x < 20 { 255 } else { 0 }]));
        half.save(&mine).expect("written");
        let picture = Picture::open(&mine).expect("it is a picture");
        assert!(picture.cover.is_some() && (picture.wide, picture.high) == (40, 20));
        assert!(Picture::open(&file("sample.pdf")).is_err());
        let path = file("noted.pdf");
        for page in [0, 1] {
            let mut draft = read(&path);
            let at = draft
                .stamp(page, &picture, [100.0, 400.0, 180.0, 440.0], "")
                .expect("it is put there");
            draft.reshape(page, at, [200.0, 500.0, 360.0, 580.0]).expect("it moves");
            let after = saved(&draft, &path);
            let note = after
                .notes
                .iter()
                .find(|n| n.kind == Kind::Picture)
                .expect("it is there");
            assert!(close(note.rect, [200.0, 500.0, 360.0, 580.0]), "{note:?}");
            // On both pages it is black on the left as they are seen, one of them on its side.
            let bytes = pdfcraft_cos::write_incremental(&draft.cos, &Default::default()).expect("written");
            let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
            let out = renderer.render(RenderRequest {
                page,
                scale: 1.0,
                ..Default::default()
            });
            let light = |x: usize, y: usize| out.rgba[(y * out.width as usize + x) * 4];
            assert!(light(220, 540) < 40 && light(340, 540) > 215, "page {page}");
        }
    }

    #[test]
    fn a_letter_that_cannot_be_drawn_is_told() {
        assert_eq!(undrawn("perché – “così” 12 €"), None);
        assert_eq!(undrawn("λόγος"), Some('λ'));
    }

    #[test]
    fn the_notes_become_a_text() {
        let path = file("noted.pdf");
        let draft = read(&path);
        let texts = [(0, text(&path, 0)), (1, text(&path, 1))].into();
        let out = markdown(
            " A book ",
            &draft.notes,
            draft.sheets(),
            &texts,
            "Page",
            |_| "something",
        );
        let expected = "# A book\n\n## Page 1 (iv)\n\n> “some marked words”\n\nA remark\n\n- Ann: I agree\n\n- Bob: Me \
                        too\n\nOn its own\n\n## Page 2 (v)\n\nStanding\n\n*something*\n";
        assert_eq!(out, expected);
    }
}
