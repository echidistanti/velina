//! Sets the chapters of a book on pages: one column of text in the Times that every PDF reader has, with its pictures. Of
//! the style sheets it takes what changes how one reads, and leaves the colours and the typefaces.

use super::{Zip, bytes, first, is, place, text};
use crate::notes::Picture;
use crate::sheets::dict;
use pdfcraft_cos::{Dict, Document as Cos, ObjRef, Object, SaveOptions, Stream, write_full};
use pdfcraft_fonts::pdf::Metrics;
use pdfcraft_fonts::{INTER_REGULAR, Std14, embedding, inter_width, latin_has, literal, win_ansi_byte};
use roxmltree::{Document as Xml, Node};
use simplecss::{AttributeOperator, Declaration, DeclarationTokenizer, PseudoClass, StyleSheet};
use std::collections::HashMap;
use std::rc::Rc;

/// A page, in points, and the white around the text: near to those of a novel, with some sixty letters to a line.
const PAGE: (f64, f64) = (432.0, 648.0);
const AROUND: (f64, f64) = (50.0, 54.0);
const ROOM: (f64, f64) = (PAGE.0 - 2.0 * AROUND.0, PAGE.1 - 2.0 * AROUND.1);
/// The size of the text, where the book asks for nothing else.
const BODY: f64 = 11.5;
/// From one line to the next, in sizes of the text, and how much of it is over the foot of the letters.
const LINE: f64 = 1.36;
const OVER: f64 = 0.98;
/// Deeper than this a page is read no more: each level takes room on the stack.
const DEEPEST: usize = 120;

/// The eight of every PDF reader: with one more for bold, two for italic, four for the typewriter.
const FACES: [Std14; 8] = [
    Std14::TimesRoman,
    Std14::TimesBold,
    Std14::TimesItalic,
    Std14::TimesBoldItalic,
    Std14::Courier,
    Std14::CourierBold,
    Std14::CourierOblique,
    Std14::CourierBoldOblique,
];
/// For the letters those do not have, such as the Greek ones.
const OTHER: usize = FACES.len();

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Left,
    Middle,
    Right,
    Both,
}

#[derive(Clone)]
struct Style {
    size: f64,
    bold: bool,
    italic: bool,
    typed: bool,
    /// Spaces and lines count as they are written.
    kept: bool,
    /// How much it is over the line, for the numbers of the notes.
    rise: f64,
    way: Way,
    indent: f64,
    /// Where it goes if pressed, as the book says it.
    link: Option<Rc<str>>,
    /// Not to be left alone at the foot of a page.
    title: bool,
}

/// What an element asks for around itself.
#[derive(Default)]
struct Asks {
    above: f64,
    below: f64,
    left: f64,
    right: f64,
    gone: bool,
    fresh: bool,
    wide: Option<f64>,
    block: Option<bool>,
}

enum Piece {
    Words(String, Style),
    Picture(usize, (f64, f64)),
    Break,
}

/// Letters in the same hand, one after the other.
#[derive(Clone)]
struct Run {
    face: usize,
    size: f64,
    rise: f64,
    link: Option<Rc<str>>,
    words: String,
    wide: f64,
}

impl Run {
    fn goes_with(&self, other: &Self) -> bool {
        self.face == other.face && self.size == other.size && self.rise == other.rise && self.link == other.link
    }
}

/// What is not to be cut at the end of a line, and the space before it.
#[derive(Default)]
struct Word {
    runs: Vec<Run>,
    picture: Option<Shown>,
    space: f64,
    wide: f64,
    /// It begins a line whatever room there is.
    down: bool,
}

enum What {
    /// With how much more room each space takes.
    Words(Run, f64),
    Picture(usize, (f64, f64)),
    Rule(f64),
}

/// Something on a row: how far from the left, and how far down its foot is.
struct Ink {
    x: f64,
    foot: f64,
    what: What,
}

/// A line of text, or anything that stays whole on a page.
#[derive(Default)]
struct Row {
    high: f64,
    ink: Vec<Ink>,
    names: Vec<String>,
    /// Only white: at the top of a page it is left out.
    white: bool,
    title: bool,
    fresh: bool,
}

/// Which picture, and how wide and high it is.
type Shown = (usize, (f64, f64));

/// A link on a page: where it is seen, and what it goes to, as the book says it.
pub type Pressed = (usize, Vec<[f32; 4]>, String);

pub struct Press {
    cos: Cos,
    tree: ObjRef,
    fonts: ObjRef,
    faces: Dict,
    other: Option<(Vec<u8>, Metrics)>,
    kids: Vec<Object>,
    /// The page being set: what is on it, its pictures, and how full it is.
    ink: Vec<u8>,
    on: Vec<usize>,
    down: f64,
    pictures: Vec<ObjRef>,
    known: HashMap<String, Option<Shown>>,
    places: HashMap<String, (usize, f32)>,
    links: Vec<(usize, Vec<[f32; 4]>, Rc<str>)>,
    /// How wide each letter is that only the other typeface may have, or None if not even that.
    rare: HashMap<char, Option<f64>>,
    /// Letters there is no typeface for, out of how many.
    missing: (usize, usize),
}

impl Press {
    pub fn new() -> Result<Self, String> {
        let mut cos = Cos::new_empty();
        let (tree, fonts) = (cos.add(Object::Null), cos.add(Object::Null));
        let mut faces = Dict::new();
        for (ix, face) in FACES.iter().enumerate() {
            let about = dict([
                ("Type", Object::name("Font")),
                ("Subtype", Object::name("Type1")),
                ("BaseFont", Object::name(face.base_font())),
                ("Encoding", Object::name("WinAnsiEncoding")),
            ]);
            faces.set(format!("F{ix}").into_bytes(), Object::Ref(cos.add(Object::Dict(about))));
        }
        Ok(Self {
            cos,
            tree,
            fonts,
            faces,
            other: None,
            kids: Vec::new(),
            ink: Vec::new(),
            on: Vec::new(),
            down: 0.0,
            pictures: Vec::new(),
            known: HashMap::new(),
            places: HashMap::new(),
            links: Vec::new(),
            rare: HashMap::new(),
            missing: (0, 0),
        })
    }

    /// Sets a chapter, from the top of a new page.
    pub fn chapter(&mut self, zip: &mut Zip, name: &str, xml: &Xml, sheets: &mut HashMap<String, String>) {
        let root = xml.root_element();
        for link in root.descendants().filter(|node| is(node, "link")) {
            if let Some(sheet) = link.attribute("href").map(|address| place(name, address))
                && !sheets.contains_key(&sheet)
            {
                let words = text(zip, &sheet).unwrap_or_default();
                sheets.insert(sheet, words);
            }
        }
        let mut rules = StyleSheet::new();
        for node in root.descendants() {
            if is(&node, "link") {
                let sheet = node
                    .attribute("href")
                    .and_then(|address| sheets.get(&place(name, address)));
                rules.parse_more(sheet.map_or("", String::as_str));
            } else if is(&node, "style") {
                rules.parse_more(node.text().unwrap_or_default());
            }
        }
        // Most of a style sheet is about what is not taken from it, and every rule is held against every element.
        for rule in &mut rules.rules {
            rule.declarations.retain(|said| TAKEN.contains(&said.name));
        }
        rules.rules.retain(|rule| !rule.declarations.is_empty());
        if !self.ink.is_empty() {
            self.turn();
        }
        self.places.insert(name.to_owned(), (self.kids.len(), 0.0));
        let mut flow = Flow {
            press: self,
            zip,
            name,
            rules: &rules,
            rows: Vec::new(),
            pieces: Vec::new(),
            names: Vec::new(),
            marker: None,
            x: 0.0,
            wide: ROOM.0,
            deep: 0,
        };
        let style = Style {
            size: BODY,
            bold: false,
            italic: false,
            typed: false,
            kept: false,
            rise: 0.0,
            way: Way::Left,
            indent: 0.0,
            link: None,
            title: false,
        };
        flow.element(first(root, "body").unwrap_or(root), &style);
        flow.flush(&style);
        let rows = flow.done();
        self.lay(rows);
    }

    fn lay(&mut self, rows: Vec<Row>) {
        for ix in 0..rows.len() {
            let row = &rows[ix];
            if row.white {
                if self.down > 0.0 {
                    self.down += row.high;
                }
                continue;
            }
            // A title goes with what comes after it.
            let mut need = row.high;
            for next in rows.iter().skip(ix + 1).take(if row.title { 3 } else { 0 }) {
                need += next.high;
                if !next.white && !next.title {
                    break;
                }
            }
            let need = if need < ROOM.1 { need } else { row.high };
            let full = self.down + need > ROOM.1 + 0.01;
            if self.down > 0.0 && (row.fresh || full) {
                self.turn();
            }
            let (page, top) = (self.kids.len(), AROUND.1 + self.down);
            for name in &row.names {
                let at = (page, (top / PAGE.1) as f32);
                self.places.entry(name.clone()).or_insert(at);
            }
            for ink in &row.ink {
                self.draw(ink, page, top, row.high);
            }
            self.down += row.high;
        }
    }

    fn draw(&mut self, ink: &Ink, page: usize, top: f64, high: f64) {
        let (x, y) = (AROUND.0 + ink.x, PAGE.1 - top - ink.foot);
        match &ink.what {
            What::Rule(wide) => {
                self.ink
                    .extend(format!("0.6 G 0.5 w {x:.2} {y:.2} m {:.2} {y:.2} l S\n", x + wide).bytes());
            }
            What::Picture(ix, (w, h)) => {
                self.ink
                    .extend(format!("q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /I{ix} Do Q\n").bytes());
                if !self.on.contains(ix) {
                    self.on.push(*ix);
                }
            }
            What::Words(run, more) => {
                let colour = if run.link.is_some() { "0.05 0.25 0.6 rg" } else { "0 g" };
                let (font, words) = if run.face == OTHER {
                    let Some((name, letters)) = self.other() else {
                        return;
                    };
                    let hex = letters.encode(&run.words).unwrap_or_default();
                    let hex: String = hex.iter().map(|byte| format!("{byte:02x}")).collect();
                    (
                        String::from_utf8_lossy(name).into_owned(),
                        format!("<{hex}>").into_bytes(),
                    )
                } else {
                    let bytes: Vec<u8> = run.words.chars().filter_map(win_ansi_byte).collect();
                    (format!("F{}", run.face), literal(&bytes))
                };
                let set = format!(
                    "BT {colour} /{font} {:.2} Tf {more:.3} Tw {x:.2} {:.2} Td ",
                    run.size,
                    y + run.rise
                );
                self.ink.extend(set.bytes());
                self.ink.extend(words);
                self.ink.extend(b" Tj ET\n");
                if let Some(link) = &run.link {
                    let spaces = run.words.matches(' ').count() as f64;
                    let part = [x, top, x + run.wide + spaces * more, top + high].map(|side| side as f32);
                    match self.links.last_mut() {
                        // Over more lines, or in more hands.
                        Some((on, parts, to)) if *on == page && Rc::ptr_eq(to, link) => parts.push(part),
                        _ => self.links.push((page, vec![part], link.clone())),
                    }
                }
            }
        }
    }

    /// The typeface for the other letters, put in the book only once one is met.
    fn other(&mut self) -> Option<&(Vec<u8>, Metrics)> {
        if self.other.is_none() {
            let mut fonts = Dict::new();
            let name = embedding::embed(&mut self.cos, &mut fonts, INTER_REGULAR, "Inter").ok()?;
            let font = fonts.get(name.as_bytes())?.clone();
            let about = self.cos.resolve(&font).as_dict()?.clone();
            let letters = Metrics::from_dict(&self.cos, &about);
            self.faces.set(name.clone().into_bytes(), font);
            self.other = Some((name.into_bytes(), letters));
        }
        self.other.as_ref()
    }

    /// Ends the page.
    fn turn(&mut self) {
        let mut pictures = Dict::new();
        for ix in self.on.drain(..) {
            pictures.set(format!("I{ix}").into_bytes(), Object::Ref(self.pictures[ix]));
        }
        let ink = self.cos.add(Object::Stream(Stream::flate(Dict::new(), &self.ink)));
        let with = dict([("Font", Object::Ref(self.fonts)), ("XObject", Object::Dict(pictures))]);
        let size = [0.0, 0.0, PAGE.0, PAGE.1].map(Object::Real).to_vec();
        let page = dict([
            ("Type", Object::name("Page")),
            ("Parent", Object::Ref(self.tree)),
            ("MediaBox", Object::Array(size)),
            ("Resources", Object::Dict(with)),
            ("Contents", Object::Ref(ink)),
        ]);
        self.kids.push(Object::Ref(self.cos.add(Object::Dict(page))));
        self.ink.clear();
        self.down = 0.0;
    }

    /// Where each chapter, and each place with a name in it, has come to be: the page, and how far down it.
    pub fn places(&self) -> HashMap<String, (usize, f32)> {
        let last = (self.kids.len() + usize::from(!self.ink.is_empty())).saturating_sub(1);
        // An empty chapter at the end has no page of its own.
        let there = |(name, at): (&String, &(usize, f32))| (name.clone(), (at.0.min(last), at.1));
        self.places.iter().map(there).collect()
    }

    pub fn links(&self) -> Vec<Pressed> {
        let links = self.links.iter();
        links
            .map(|(page, parts, to)| (*page, parts.clone(), to.to_string()))
            .collect()
    }

    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        if self.missing.0 * 4 > self.missing.1 {
            return Err(super::LETTERS.into());
        }
        if !self.ink.is_empty() {
            self.turn();
        }
        if self.kids.is_empty() {
            return Err("an empty book".into());
        }
        let pages = dict([
            ("Type", Object::name("Pages")),
            ("Count", Object::Int(self.kids.len() as i64)),
            ("Kids", Object::Array(self.kids)),
        ]);
        self.cos.set(self.tree, Object::Dict(pages));
        self.cos.set(self.fonts, Object::Dict(self.faces));
        let root = dict([("Type", Object::name("Catalog")), ("Pages", Object::Ref(self.tree))]);
        let root = self.cos.add(Object::Dict(root));
        self.cos.trailer_mut().set(b"Root".to_vec(), Object::Ref(root));
        write_full(&self.cos, &SaveOptions::default()).map_err(|e| e.to_string())
    }

    /// A picture of the book, and its size on the page before anything is asked of it.
    // shortcut: every picture is read when the book is opened, for books of hundreds of big ones do it while one reads.
    fn picture(&mut self, zip: &mut Zip, name: &str) -> Option<Shown> {
        if let Some(known) = self.known.get(name) {
            return *known;
        }
        let read = bytes(zip, name).and_then(|bytes| Picture::read(bytes, true).ok());
        let found = read.map(|picture| {
            self.pictures.push(picture.put(&mut self.cos));
            // As many points as the browsers give it.
            let size = (f64::from(picture.wide) * 0.75, f64::from(picture.high) * 0.75);
            (self.pictures.len() - 1, size)
        });
        self.known.insert(name.to_owned(), found);
        found
    }

    /// The hand a letter is written in, and how wide it is at the size of one point.
    fn letter(&mut self, c: char, style: &Style) -> (usize, char, f64) {
        let face = usize::from(style.bold) + 2 * usize::from(style.italic) + 4 * usize::from(style.typed);
        self.missing.1 += 1;
        let plain = |c, byte| (face, c, FACES[face].width(byte) / 1000.0);
        if let Some(byte) = win_ansi_byte(c) {
            return plain(c, byte);
        }
        if let Some(wide) = self.rare(c) {
            return (OTHER, c, wide);
        }
        self.missing.0 += 1;
        plain('?', b'?')
    }

    fn rare(&mut self, c: char) -> Option<f64> {
        let wide = || latin_has(c).then(|| inter_width(c.encode_utf8(&mut [0; 4]), 1.0));
        *self.rare.entry(c).or_insert_with(wide)
    }

    /// One word is in one typeface: where a letter asks for the other, all of them go there.
    // shortcut: that one has no bold and no italic here, which would be a megabyte more in the program.
    fn even(&mut self, word: &mut Word) {
        if !word.runs.iter().any(|run| run.face == OTHER) {
            return;
        }
        for run in &mut word.runs {
            let wide: Option<f64> = run.words.chars().map(|c| self.rare(c)).sum();
            if let Some(wide) = wide {
                (run.face, run.wide) = (OTHER, wide * run.size);
            }
        }
        word.wide = word.runs.iter().map(|run| run.wide).sum();
    }
}

/// What is taken from the style sheets.
const TAKEN: &[&str] = &[
    "break-before",
    "display",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "margin",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "page-break-before",
    "text-align",
    "text-indent",
    "vertical-align",
    "visibility",
    "white-space",
    "width",
];

/// An element as the style sheets look for it.
struct Held<'a, 'i>(Node<'a, 'i>);

impl simplecss::Element for Held<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Held)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Held)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name().eq_ignore_ascii_case(name)
    }

    fn attribute_matches(&self, name: &str, operator: AttributeOperator<'_>) -> bool {
        self.0.attribute(name).is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        matches!(class, PseudoClass::FirstChild) && self.0.prev_sibling_element().is_none()
    }
}

/// A length in points: `em` is the size of the text, `whole` what a hundredth is taken of.
fn length(said: &str, em: f64, whole: f64) -> Option<f64> {
    let said = said.trim();
    let end = said
        .find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+'))
        .unwrap_or(said.len());
    let many: f64 = said[..end].parse().ok()?;
    let one = match said[end..].trim() {
        "em" => em,
        "ex" | "ch" => em * 0.5,
        "rem" => BODY,
        "%" => whole / 100.0,
        "pt" => 1.0,
        "px" => 0.75,
        "pc" => 12.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "" if many == 0.0 => 0.0,
        _ => return None,
    };
    Some(many * one)
}

fn size(said: &str, around: f64) -> Option<f64> {
    let size = match said.trim() {
        "xx-small" => BODY * 0.6,
        "x-small" => BODY * 0.75,
        "small" => BODY * 0.88,
        "medium" => BODY,
        "large" => BODY * 1.2,
        "x-large" => BODY * 1.5,
        "xx-large" => BODY * 2.0,
        "smaller" => around * 0.85,
        "larger" => around * 1.2,
        other => length(other, around, around)?,
    };
    // Whatever is written there, it has to be read.
    Some(size.clamp(6.0, 48.0))
}

struct Flow<'a> {
    press: &'a mut Press,
    zip: &'a mut Zip,
    name: &'a str,
    rules: &'a StyleSheet<'a>,
    rows: Vec<Row>,
    /// The paragraph being gathered.
    pieces: Vec<Piece>,
    /// The names of places met, for the next row.
    names: Vec<String>,
    /// What stands before the first line of an entry of a list.
    marker: Option<String>,
    x: f64,
    wide: f64,
    deep: usize,
}

impl Flow<'_> {
    fn done(mut self) -> Vec<Row> {
        // A name after the last line stays with it.
        let names = std::mem::take(&mut self.names);
        if let Some(row) = self.rows.iter_mut().rev().find(|row| !row.white) {
            row.names.extend(names);
        }
        self.rows
    }

    /// How an element is written, from how it is around it: first as the browsers do, then as the book says.
    fn style(&self, node: Node, around: &Style) -> (Style, Asks) {
        let (mut style, mut asks) = (around.clone(), Asks::default());
        let tag = node.tag_name().name();
        let title = |style: &mut Style, asks: &mut Asks, by: f64, room: f64| {
            (style.size, style.bold, style.title) = (around.size * by, true, true);
            (style.indent, style.way) = (0.0, Way::Left);
            (asks.above, asks.below) = (style.size * room, style.size * room);
        };
        match tag {
            "h1" => title(&mut style, &mut asks, 1.8, 0.8),
            "h2" => title(&mut style, &mut asks, 1.45, 0.9),
            "h3" => title(&mut style, &mut asks, 1.2, 1.0),
            "h4" | "h5" | "h6" => title(&mut style, &mut asks, 1.0, 1.0),
            "p" | "ul" | "ol" | "dl" | "figure" | "table" => (asks.above, asks.below) = (style.size, style.size),
            "pre" => {
                (asks.above, asks.below) = (style.size, style.size);
                (style.typed, style.kept, style.way) = (true, true, Way::Left);
                style.size *= 0.85;
            }
            "blockquote" => {
                (asks.above, asks.below) = (style.size, style.size);
                (asks.left, asks.right) = (2.0 * style.size, 2.0 * style.size);
            }
            "dd" => asks.left = 2.0 * style.size,
            "b" | "strong" | "th" | "dt" => style.bold = true,
            "i" | "em" | "cite" | "dfn" | "var" | "address" => style.italic = true,
            "code" | "kbd" | "samp" | "tt" => (style.typed, style.size) = (true, style.size * 0.9),
            "small" => style.size *= 0.85,
            "sup" => (style.rise, style.size) = (style.rise + style.size * 0.35, style.size * 0.7),
            "sub" => (style.rise, style.size) = (style.rise - style.size * 0.15, style.size * 0.7),
            "center" => style.way = Way::Middle,
            "head" | "script" | "style" | "title" | "audio" | "video" => asks.gone = true,
            _ => {}
        }
        match tag {
            "ul" | "ol" => asks.left = 2.0 * around.size,
            "a" => {
                let to = node.attribute("href").map(str::trim).filter(|to| !to.is_empty());
                let whole = |to: &str| match to.split_once(':') {
                    Some((how, _)) if how.chars().all(|c| c.is_ascii_alphabetic()) => to.to_owned(),
                    _ => place(self.name, to),
                };
                style.link = to.map(|to| whole(to).into()).or(style.link);
            }
            _ => {}
        }
        let held = Held(node);
        let rules = self.rules.rules.iter().filter(|rule| rule.selector.matches(&held));
        let own = DeclarationTokenizer::from(node.attribute("style").unwrap_or_default());
        let said: Vec<Declaration> = rules
            .flat_map(|rule| rule.declarations.iter().copied())
            .chain(own)
            .collect();
        // The size first: the others may be counted in it.
        for one in said.iter().filter(|one| one.name == "font-size") {
            style.size = size(one.value, around.size).unwrap_or(style.size);
        }
        // The room around the whole text is the one of the page.
        let inner = !matches!(tag, "body" | "html");
        let (em, wide) = (style.size, self.wide);
        for Declaration { name, value, .. } in said {
            let value = value.trim();
            if value == "inherit" {
                continue;
            }
            let long = || length(value, em, wide);
            match name {
                "display" => match value {
                    "none" => asks.gone = true,
                    "inline" => asks.block = Some(false),
                    "block" => asks.block = Some(true),
                    _ => {}
                },
                "visibility" => asks.gone |= value == "hidden",
                "font-style" => style.italic = matches!(value, "italic" | "oblique"),
                "font-weight" => {
                    let heavy = value.parse::<u32>().is_ok_and(|weight| weight >= 600);
                    style.bold = heavy || matches!(value, "bold" | "bolder");
                }
                "font-family" => style.typed = value.to_ascii_lowercase().contains("mono"),
                "text-align" => match value {
                    "center" => style.way = Way::Middle,
                    "right" | "end" => style.way = Way::Right,
                    "justify" => style.way = Way::Both,
                    "left" | "start" => style.way = Way::Left,
                    _ => {}
                },
                "text-indent" => style.indent = long().unwrap_or(style.indent),
                "white-space" => style.kept = value.starts_with("pre"),
                "vertical-align" if !matches!(tag, "sup" | "sub") => match value {
                    "super" => style.rise = around.rise + em * 0.35,
                    "sub" => style.rise = around.rise - em * 0.15,
                    _ => {}
                },
                "page-break-before" | "break-before" => {
                    asks.fresh = matches!(value, "always" | "page" | "left" | "right")
                }
                "width" => asks.wide = long(),
                "margin" if inner => {
                    let all: Vec<f64> = value
                        .split_whitespace()
                        .map(|v| length(v, em, wide).unwrap_or(0.0))
                        .collect();
                    let at = |ix: usize, or: usize| all.get(ix).or_else(|| all.get(or)).or(all.first()).copied();
                    asks.above = at(0, 0).unwrap_or(asks.above);
                    asks.right = at(1, 0).unwrap_or(asks.right);
                    asks.below = at(2, 0).unwrap_or(asks.below);
                    asks.left = at(3, 1).unwrap_or(asks.left);
                }
                "margin-top" => asks.above = long().unwrap_or(0.0),
                "margin-bottom" => asks.below = long().unwrap_or(0.0),
                "margin-left" if inner => asks.left = long().unwrap_or(0.0),
                "margin-right" if inner => asks.right = long().unwrap_or(0.0),
                _ => {}
            }
        }
        (style, asks)
    }

    fn element(&mut self, node: Node, around: &Style) {
        let tag = node.tag_name().name();
        let (style, asks) = self.style(node, around);
        if asks.gone {
            return;
        }
        let block = asks.block.unwrap_or(BLOCKS.contains(&tag));
        if block {
            self.flush(around);
            self.white(asks.above);
            if asks.fresh {
                self.rows.push(Row {
                    fresh: true,
                    ..Default::default()
                });
            }
        }
        for name in [node.attribute("id"), node.attribute("name")].into_iter().flatten() {
            self.names.push(format!("{}#{name}", self.name));
        }
        match tag {
            "br" => self.pieces.push(Piece::Break),
            "img" | "image" => {
                self.picture(node, &asks, &style);
                return;
            }
            "hr" => {
                self.rows.push(Row {
                    high: BODY,
                    ink: vec![Ink {
                        x: self.x + self.wide * 0.3,
                        foot: BODY * 0.5,
                        what: What::Rule(self.wide * 0.4),
                    }],
                    ..Default::default()
                });
                return;
            }
            _ => {}
        }
        if self.deep > DEEPEST {
            return;
        }
        self.deep += 1;
        if block {
            let was = (self.x, self.wide);
            // Whatever is asked, there is room left for some words.
            let left = asks.left.clamp(0.0, (self.wide - 120.0).max(0.0));
            let right = asks.right.clamp(0.0, (self.wide - left - 120.0).max(0.0));
            (self.x, self.wide) = (self.x + left, self.wide - left - right);
            match tag {
                "table" => self.table(node, &style),
                "li" => {
                    self.marker = Some(marker(node));
                    self.children(node, &style);
                }
                _ => self.children(node, &style),
            }
            self.flush(&style);
            (self.x, self.wide) = was;
            self.white(asks.below);
        } else {
            self.children(node, &style);
        }
        self.deep -= 1;
    }

    fn children(&mut self, node: Node, style: &Style) {
        for child in node.children() {
            if child.is_element() {
                self.element(child, style);
            } else if let Some(words) = child.text().filter(|_| child.is_text()) {
                self.pieces.push(Piece::Words(words.to_owned(), style.clone()));
            }
        }
    }

    /// Of two whites one after the other, the taller is enough.
    fn white(&mut self, high: f64) {
        if high <= 0.0 {
            return;
        }
        match self.rows.last_mut() {
            Some(row) if row.white => row.high = row.high.max(high),
            _ => self.rows.push(Row {
                high,
                white: true,
                ..Default::default()
            }),
        }
    }

    fn picture(&mut self, node: Node, asks: &Asks, style: &Style) {
        let address = node.attributes().find(|a| matches!(a.name(), "src" | "href"));
        let Some(name) = address.map(|a| place(self.name, a.value())) else {
            return;
        };
        let Some((ix, (w, h))) = self.press.picture(self.zip, &name) else {
            // At least what it was of.
            let words = node.attribute("alt").unwrap_or_default();
            self.pieces.push(Piece::Words(words.to_owned(), style.clone()));
            return;
        };
        let asked = asks
            .wide
            .or_else(|| Some(f64::from(node.attribute("width")?.parse::<u16>().ok()?) * 0.75));
        let wide = asked.filter(|wide| *wide > 0.0).unwrap_or(w).min(self.wide);
        let scale = (wide / w).min((ROOM.1 - BODY) / h);
        self.pieces.push(Piece::Picture(ix, (w * scale, h * scale)));
    }

    /// The columns are as wide as what is in them asks for, and a row stays whole unless it is taller than a page.
    fn table(&mut self, node: Node, style: &Style) {
        let rows: Vec<Vec<Node>> = node
            .descendants()
            .filter(|row| is(row, "tr") && row.ancestors().skip(1).find(|up| is(up, "table")) == Some(node))
            .map(|row| row.children().filter(|cell| is(cell, "td") || is(cell, "th")).collect())
            .collect();
        let many = rows.iter().map(Vec::len).max().unwrap_or(0);
        if let Some(title) = node.children().find(|node| is(node, "caption")) {
            self.element(title, style);
            self.flush(style);
        }
        if many == 0 {
            return;
        }
        let gap = 8.0_f64.min(self.wide / many as f64 * 0.2);
        // For each column how many letters it has at most, and how wide its longest word is, more or less.
        let asks: Vec<(f64, f64)> = (0..many)
            .map(|ix| {
                let (mut most, mut long) = (6, 1);
                for cell in rows.iter().filter_map(|row| row.get(ix)) {
                    let words: String = cell
                        .descendants()
                        .filter_map(|n| n.text().filter(|_| n.is_text()))
                        .collect();
                    most = words.len().clamp(most, 50);
                    long = words.split_whitespace().map(str::len).fold(long, usize::max);
                }
                (most as f64, long as f64 * style.size * 0.58 + gap)
            })
            .collect();
        let (whole, least) = asks.iter().fold((0.0, 0.0), |sum, ask| (sum.0 + ask.0, sum.1 + ask.1));
        let spare = (self.wide - least).max(0.0);
        for row in rows {
            let (mut out, mut x, mut tall) = (Row::default(), self.x, Vec::new());
            for (cell, (most, long)) in row.into_iter().zip(&asks) {
                let wide = long * (self.wide / least).min(1.0) + spare * most / whole;
                let mut flow = Flow {
                    press: &mut *self.press,
                    zip: &mut *self.zip,
                    name: self.name,
                    rules: self.rules,
                    rows: Vec::new(),
                    pieces: Vec::new(),
                    names: std::mem::take(&mut self.names),
                    marker: None,
                    x,
                    wide: (wide - gap).max(12.0),
                    deep: self.deep,
                };
                flow.element(cell, style);
                flow.flush(style);
                tall.push(flow.done());
                x += wide;
            }
            let high = |rows: &Vec<Row>| rows.iter().map(|row| row.high).sum::<f64>();
            let most = tall.iter().map(high).fold(0.0, f64::max);
            if most + 4.0 > ROOM.1 {
                // One cell under the other, or it would not be seen whole.
                self.rows.extend(tall.into_iter().flatten());
                continue;
            }
            out.high = most + 4.0;
            for cell in tall {
                let mut down = 2.0;
                for row in cell {
                    out.names.extend(row.names);
                    out.ink.extend(row.ink.into_iter().map(|ink| Ink {
                        foot: ink.foot + down,
                        ..ink
                    }));
                    down += row.high;
                }
            }
            self.rows.push(out);
        }
    }

    /// Sets the paragraph gathered so far.
    fn flush(&mut self, style: &Style) {
        let pieces = std::mem::take(&mut self.pieces);
        let words = self.words(pieces);
        if words.is_empty() {
            return;
        }
        let mut line: Vec<Word> = Vec::new();
        let (mut full, mut begun) = (style.indent, false);
        for word in words {
            if !line.is_empty() && (word.down || full + word.space + word.wide > self.wide + 0.01) {
                let last = word.down;
                self.line(
                    std::mem::take(&mut line),
                    style,
                    if begun { 0.0 } else { style.indent },
                    last,
                );
                (full, begun) = (0.0, true);
            }
            full += word.wide + if line.is_empty() { 0.0 } else { word.space };
            line.push(word);
        }
        self.line(line, style, if begun { 0.0 } else { style.indent }, true);
    }

    fn words(&mut self, pieces: Vec<Piece>) -> Vec<Word> {
        let mut out: Vec<Word> = Vec::new();
        let (mut word, mut space, mut down) = (Word::default(), 0.0, false);
        for piece in pieces {
            let (words, style) = match piece {
                Piece::Break => {
                    self.end(&mut word, &mut out);
                    if down {
                        // An empty line.
                        out.push(Word {
                            down: true,
                            runs: vec![self.blank()],
                            ..Default::default()
                        });
                    }
                    (space, down) = (0.0, true);
                    continue;
                }
                Piece::Picture(ix, size) => {
                    self.end(&mut word, &mut out);
                    out.push(Word {
                        picture: Some((ix, size)),
                        space: std::mem::take(&mut space),
                        wide: size.0,
                        down: std::mem::take(&mut down),
                        ..Default::default()
                    });
                    continue;
                }
                Piece::Words(words, style) => (words, style),
            };
            for c in words.chars() {
                // What tells where a word may be cut is not seen, and no word is cut here.
                if matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\r') {
                    continue;
                }
                if c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}') && !(style.kept && c != '\n') {
                    self.end(&mut word, &mut out);
                    if style.kept {
                        if down {
                            out.push(Word {
                                down: true,
                                runs: vec![self.blank()],
                                ..Default::default()
                            });
                        }
                        down = true;
                    } else if !down && !out.is_empty() {
                        space = self.press.letter(' ', &style).2 * style.size;
                    }
                    continue;
                }
                let c = match c {
                    '\u{202f}' | ' ' | '\t' => '\u{a0}',
                    '\u{2010}' | '\u{2011}' => '-',
                    c => c,
                };
                let (face, c, wide) = self.press.letter(c, &style);
                let wide = wide * style.size;
                // One longer than the line is cut where the line ends.
                if word.wide + wide > self.wide {
                    self.end(&mut word, &mut out);
                }
                if word.runs.is_empty() {
                    (word.space, word.down) = (std::mem::take(&mut space), std::mem::take(&mut down));
                }
                let run = Run {
                    face,
                    size: style.size,
                    rise: style.rise,
                    link: style.link.clone(),
                    words: c.to_string(),
                    wide,
                };
                word.wide += wide;
                match word.runs.last_mut() {
                    Some(last) if last.goes_with(&run) => {
                        last.words.push(c);
                        last.wide += wide;
                    }
                    _ => word.runs.push(run),
                }
                // After these a line may end, unless nothing was before them.
                if matches!(c, '-' | '–' | '—' | '/') && !style.kept && word.runs[0].words.chars().count() > 1 {
                    self.end(&mut word, &mut out);
                }
            }
        }
        self.end(&mut word, &mut out);
        out
    }

    fn end(&mut self, word: &mut Word, out: &mut Vec<Word>) {
        if !word.runs.is_empty() {
            self.press.even(word);
            out.push(std::mem::take(word));
        }
    }

    /// Nothing, as tall as a line.
    fn blank(&self) -> Run {
        Run {
            face: 0,
            size: BODY,
            rise: 0.0,
            link: None,
            words: String::new(),
            wide: 0.0,
        }
    }

    fn line(&mut self, words: Vec<Word>, style: &Style, indent: f64, last: bool) {
        let over = |run: &Run| run.size * OVER + run.rise.max(0.0);
        let runs = || words.iter().flat_map(|word| &word.runs);
        let under = runs()
            .map(|run| run.size * (LINE - OVER) - run.rise.min(0.0))
            .fold(0.0, f64::max);
        let tall = words.iter().filter_map(|word| Some(word.picture?.1.1));
        let foot = runs().map(over).chain(tall).fold(0.0, f64::max);
        let spaces = words.iter().skip(1).filter(|word| word.space > 0.0).count();
        let wide = indent
            + words
                .iter()
                .enumerate()
                .map(|(ix, w)| w.wide + if ix == 0 { 0.0 } else { w.space })
                .sum::<f64>();
        let spare = (self.wide - wide).max(0.0);
        let mut x = self.x + indent;
        let mut more = 0.0;
        match style.way {
            Way::Left => {}
            Way::Middle => x += spare * 0.5,
            Way::Right => x += spare,
            // With few words in it the line would fall apart.
            Way::Both if !last && spaces > 0 && spare / (spaces as f64) < style.size * 0.7 => {
                more = spare / spaces as f64
            }
            Way::Both => {}
        }
        let mut ink: Vec<Ink> = Vec::new();
        if let Some(marker) = self.marker.take() {
            let wide: f64 = marker.chars().map(|c| self.press.letter(c, style).2 * style.size).sum();
            ink.push(Ink {
                x: (self.x - wide - 5.0).max(0.0),
                foot,
                what: What::Words(
                    Run {
                        words: marker,
                        wide,
                        size: style.size,
                        ..self.blank()
                    },
                    0.0,
                ),
            });
        }
        // Only what touches the last words can be written with them.
        let mut joined = false;
        for (ix, word) in words.into_iter().enumerate() {
            let mut space = if ix == 0 { 0.0 } else { word.space };
            if let Some((ix, size)) = word.picture {
                x += space + if space > 0.0 { more } else { 0.0 };
                let what = What::Picture(ix, size);
                ink.push(Ink { x, foot, what });
                x += size.0;
                joined = false;
                continue;
            }
            for mut run in word.runs {
                if space > 0.0 {
                    // The space is written too, if it is of a face that widens it: the text is copied better.
                    match ink.last_mut().map(|ink| &mut ink.what) {
                        Some(What::Words(last, _)) if joined && last.face != OTHER => {
                            last.words.push(' ');
                            last.wide += space;
                        }
                        _ => joined = false,
                    }
                    x += space + more;
                    space = 0.0;
                }
                let wide = run.wide;
                match ink.last_mut().map(|ink| &mut ink.what) {
                    Some(What::Words(last, _)) if joined && last.goes_with(&run) => {
                        last.words.push_str(&run.words);
                        last.wide += wide;
                    }
                    _ => {
                        run.words.shrink_to_fit();
                        let what = What::Words(run, more);
                        ink.push(Ink { x, foot, what });
                    }
                }
                joined = true;
                x += wide;
            }
        }
        self.rows.push(Row {
            high: foot + under.max(2.0),
            ink,
            names: std::mem::take(&mut self.names),
            title: style.title,
            ..Default::default()
        });
    }
}

const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "th",
    "ul",
];

fn marker(node: Node) -> String {
    let Some(list) = node.parent_element().filter(|list| is(list, "ol")) else {
        return "•".into();
    };
    let start: i64 = list.attribute("start").and_then(|n| n.parse().ok()).unwrap_or(1);
    let before = node.prev_siblings().skip(1).filter(|node| is(node, "li")).count();
    format!("{}.", start + before as i64)
}
