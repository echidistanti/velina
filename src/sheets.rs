//! Pages on sheets of paper: where each one goes, and the PDF that is given to the printer.

use crate::document::Size;
use pdfcraft_cos::{CosError, DecodeBudget, Dict, Document as Cos, ObjRef, Object, SaveOptions, Stream, write_full};
use pdfcraft_model::Page;
use std::collections::HashMap;

/// Printers leave a border white: what has to be seen whole stays out of it. In points, as all the rest here.
const MARGIN: f64 = 18.0;
/// Between two pages on one side.
const GAP: f64 = 6.0;

/// How many pages go on one side of a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrange {
    #[default]
    One,
    Two,
    Four,
    /// To be folded in the middle, one sheet inside the other.
    Booklet,
}

impl Arrange {
    pub const ALL: [Self; 4] = [Self::One, Self::Two, Self::Four, Self::Booklet];
}

/// What is to be printed, and how it lies on the paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// From 0, in the order they are printed.
    pub pages: Vec<usize>,
    /// Width and height of the paper held upright.
    pub paper: (f64, f64),
    pub arrange: Arrange,
    /// As big as they are, and not as the paper allows. Only with one page to a side.
    pub actual: bool,
    pub notes: bool,
    /// For a file, and not for paper: with one page to a side, the sheet is the page.
    pub whole: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub page: usize,
    pub scale: f64,
    /// Where its lower left corner comes, from the one of the sheet.
    pub at: (f64, f64),
}

/// A side of a sheet, the way it is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub size: (f64, f64),
    pub placed: Vec<Placed>,
}

impl Sheet {
    pub fn lying(&self) -> bool {
        self.size.0 > self.size.1
    }
}

impl Order {
    /// The sides that come out, with pages this big.
    pub fn sheets(&self, sizes: &[Size]) -> Vec<Sheet> {
        let (short, long) = (self.paper.0.min(self.paper.1), self.paper.0.max(self.paper.1));
        let sheet = |lying| if lying { (long, short) } else { (short, long) };
        // A page is never turned on the sheet: the sheet is, after the first page on it.
        let wide = |page: Option<&usize>| page.and_then(|&page| sizes.get(page)).is_some_and(|(w, h)| w > h);
        let side = |size: (f64, f64), columns: usize, rows: usize, gap: f64, pages: &[Option<usize>]| {
            let cell = |room: f64, many: usize| (room - 2.0 * MARGIN - gap * (many - 1) as f64) / many as f64;
            let (w, h) = (cell(size.0, columns), cell(size.1, rows));
            let placed = pages.iter().enumerate().filter_map(|(ix, page)| {
                let page = (*page)?;
                let (pw, ph) = sizes.get(page).map(|&(w, h)| (f64::from(w), f64::from(h)))?;
                let scale = if self.actual && self.arrange == Arrange::One {
                    1.0
                } else {
                    (w / pw).min(h / ph)
                };
                let left = MARGIN + (ix % columns) as f64 * (w + gap);
                let top = size.1 - MARGIN - (ix / columns) as f64 * (h + gap);
                let at = (left + (w - pw * scale) * 0.5, top - (h + ph * scale) * 0.5);
                Some(Placed { page, scale, at })
            });
            Sheet {
                size,
                placed: placed.collect(),
            }
        };
        let some = |pages: &[usize]| -> Vec<Option<usize>> { pages.iter().copied().map(Some).collect() };
        match self.arrange {
            Arrange::One if self.whole => (self.pages.iter())
                .filter_map(|&page| {
                    let &(w, h) = sizes.get(page)?;
                    let placed = Placed {
                        page,
                        scale: 1.0,
                        at: (0.0, 0.0),
                    };
                    Some(Sheet {
                        size: (f64::from(w), f64::from(h)),
                        placed: vec![placed],
                    })
                })
                .collect(),
            Arrange::One => (self.pages.chunks(1))
                .map(|on| side(sheet(wide(on.first())), 1, 1, 0.0, &some(on)))
                .collect(),
            // Two tall pages side by side, or two wide ones one over the other.
            Arrange::Two => {
                let stacked = wide(self.pages.first());
                let (columns, rows) = if stacked { (1, 2) } else { (2, 1) };
                (self.pages.chunks(2))
                    .map(|on| side(sheet(!stacked), columns, rows, GAP, &some(on)))
                    .collect()
            }
            Arrange::Four => {
                let size = sheet(wide(self.pages.first()));
                (self.pages.chunks(4))
                    .map(|on| side(size, 2, 2, GAP, &some(on)))
                    .collect()
            }
            Arrange::Booklet => {
                // Four pages to a sheet; at the end some are white.
                let all = self.pages.len().next_multiple_of(4);
                let at = |ix: usize| self.pages.get(ix).copied();
                (0..all / 2)
                    .map(|ix| {
                        let (first, last) = (at(ix), at(all - 1 - ix));
                        // On the front the first pages are on the right, on the back on the left.
                        let on = if ix % 2 == 0 { [last, first] } else { [first, last] };
                        side(sheet(true), 2, 1, 0.0, &on)
                    })
                    .collect()
            }
        }
    }
}

/// Why what was written is not a range of pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// There is no such page.
    Beyond,
    Unclear,
}

/// The pages written as "1-5, 8", from 0. One end of a range may be left out; "5-1" goes backwards.
pub fn range(typed: &str, count: usize) -> Result<Vec<usize>, Wrong> {
    let number = |s: &str, missing: usize| match s.trim() {
        "" => Ok(missing),
        s if !s.bytes().all(|c| c.is_ascii_digit()) => Err(Wrong::Unclear),
        s => match s.parse::<usize>() {
            Ok(n) if (1..=count).contains(&n) => Ok(n),
            _ => Err(Wrong::Beyond),
        },
    };
    let mut pages = Vec::new();
    for part in typed.split([',', ';']).map(str::trim).filter(|part| !part.is_empty()) {
        match part.split_once(['-', '–']) {
            Some((from, to)) if from.trim().is_empty() && to.trim().is_empty() => return Err(Wrong::Unclear),
            Some((from, to)) => {
                let (from, to) = (number(from, 1)?, number(to, count)?);
                if from <= to {
                    pages.extend(from - 1..to);
                } else {
                    pages.extend((to - 1..from).rev());
                }
            }
            None => pages.push(number(part, 1)? - 1),
        }
    }
    Ok(pages)
}

pub fn dict<const N: usize>(entries: [(&str, Object); N]) -> Dict {
    let mut out = Dict::new();
    for (key, value) in entries {
        out.set(key.as_bytes().to_vec(), value);
    }
    out
}

fn numbers<const N: usize>(all: [f64; N]) -> Object {
    Object::Array(all.map(Object::Real).to_vec())
}

/// A PDF of the sheets, with their pages taken from this one. `upright` is for the printer: every sheet is given as the
/// paper goes in, and what lies on its side is turned.
pub fn impose(from: &Cos, sheets: &[Sheet], notes: bool, upright: bool) -> Result<Vec<u8>, CosError> {
    let pages = pdfcraft_model::pages(from);
    let mut cos = from.clone();
    let mut drawn: HashMap<usize, [ObjRef; 2]> = HashMap::new();
    let tree = cos.add(Object::Null);
    let mut kids = Vec::new();
    for sheet in sheets {
        let (w, h) = sheet.size;
        let turned = upright && sheet.lying();
        let mut ink = String::new();
        if turned {
            ink += &format!("0 1 -1 0 {h} 0 cm\n");
        }
        let mut named = Dict::new();
        for (ix, placed) in sheet.placed.iter().enumerate() {
            let Some(page) = pages.get(placed.page) else {
                continue;
            };
            let layers = match drawn.get(&placed.page) {
                Some(layers) => *layers,
                None => {
                    let layers = [paper(&mut cos, page), over(&mut cos, page, notes)];
                    drawn.insert(placed.page, layers);
                    layers
                }
            };
            let (scale, (x, y)) = (placed.scale, placed.at);
            ink += &format!("q {scale:.6} 0 0 {scale:.6} {x:.4} {y:.4} cm /A{ix} Do /B{ix} Do Q\n");
            named.set(format!("A{ix}").into_bytes(), Object::Ref(layers[0]));
            named.set(format!("B{ix}").into_bytes(), Object::Ref(layers[1]));
        }
        let ink = cos.add(Object::Stream(Stream::flate(Dict::new(), ink.as_bytes())));
        let (w, h) = if turned { (h, w) } else { (w, h) };
        let sheet = dict([
            ("Type", Object::name("Page")),
            ("Parent", Object::Ref(tree)),
            ("MediaBox", numbers([0.0, 0.0, w, h])),
            ("Resources", Object::Dict(dict([("XObject", Object::Dict(named))]))),
            ("Contents", Object::Ref(ink)),
        ]);
        kids.push(Object::Ref(cos.add(Object::Dict(sheet))));
    }
    let count = Object::Int(kids.len() as i64);
    let all = dict([
        ("Type", Object::name("Pages")),
        ("Count", count),
        ("Kids", Object::Array(kids)),
    ]);
    cos.set(tree, Object::Dict(all));
    let mut root = dict([("Type", Object::name("Catalog")), ("Pages", Object::Ref(tree))]);
    // Which layers are off, or they would be printed too.
    let old = from.root().map(|root| from.get(root));
    if let Some(layers) = old.as_ref().and_then(|old| old.as_dict()?.get(b"OCProperties")) {
        root.set(b"OCProperties".to_vec(), layers.clone());
    }
    let root = cos.add(Object::Dict(root));
    cos.trailer_mut().set(b"Root".to_vec(), Object::Ref(root));
    cos.trailer_mut().remove(b"Info");
    if cos.trailer().contains(b"Encrypt") {
        cos.remove_encryption();
    }
    write_full(&cos, &SaveOptions::default())
}

/// Something to be drawn in the measures of a page, and seen as the page is.
fn form(cos: &mut Cos, page: &Page, resources: Object, ink: &[u8]) -> ObjRef {
    // From the page as it is seen to the page as it was written, and here the way back.
    let [a, b, c, d, e, f] = page.view_matrix(cos);
    let by = a * d - b * c;
    let back = if by == 0.0 {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    } else {
        let (e, f) = ((c * f - d * e) / by, (b * e - a * f) / by);
        [d / by, -b / by, -c / by, a / by, e, f]
    };
    let mut about = dict([
        ("Type", Object::name("XObject")),
        ("Subtype", Object::name("Form")),
        ("BBox", numbers(page.crop(cos))),
        ("Matrix", numbers(back)),
        ("Resources", resources),
    ]);
    if let Some(group) = page.dict.get(b"Group") {
        about.set(b"Group".to_vec(), group.clone());
    }
    cos.add(Object::Stream(Stream::flate(about, ink)))
}

/// What is on the page itself.
fn paper(cos: &mut Cos, page: &Page) -> ObjRef {
    let mut ink = Vec::new();
    if let Some(contents) = page.dict.get(b"Contents") {
        // A part that cannot be read is left out, as on the screen.
        for part in DecodeBudget::page()
            .decode_contents(cos, contents)
            .into_iter()
            .flatten()
        {
            ink.extend(part);
            ink.push(b'\n');
        }
    }
    let resources = page.dict.get(b"Resources").cloned();
    form(cos, page, resources.unwrap_or(Object::Dict(Dict::new())), &ink)
}

/// What is laid over it: the fields of a form, and the notes if they are wanted.
fn over(cos: &mut Cos, page: &Page, notes: bool) -> ObjRef {
    let all = page.dict.get(b"Annots").map(|all| cos.resolve(all));
    let all = all.and_then(|all| all.as_array().cloned()).unwrap_or_default();
    let (mut ink, mut named) = (String::new(), Dict::new());
    for (ix, one) in all.iter().enumerate() {
        let one = cos.resolve(one);
        let Some((shape, [a, b, c, d, e, f])) = one.as_dict().and_then(|one| shape(cos, page, one, notes)) else {
            continue;
        };
        ink += &format!("q {a:.6} {b:.6} {c:.6} {d:.6} {e:.4} {f:.4} cm /N{ix} Do Q\n");
        named.set(
            format!("N{ix}").into_bytes(),
            Object::Ref(cos.add(Object::Stream(shape))),
        );
    }
    let resources = Object::Dict(dict([("XObject", Object::Dict(named))]));
    form(cos, page, resources, ink.as_bytes())
}

/// How something laid over a page is drawn, and where. None if it is not to be printed.
fn shape(cos: &Cos, page: &Page, one: &Dict, notes: bool) -> Option<(Stream, [f64; 6])> {
    const HIDDEN: i64 = 2;
    const PRINT: i64 = 4;
    const NO_ROTATE: i64 = 16;
    const NO_VIEW: i64 = 32;
    let get = |key: &[u8]| one.get(key).map(|value| cos.resolve(value));
    let flags = get(b"F").and_then(|f| f.as_int()).unwrap_or(0);
    let kind = get(b"Subtype")?;
    let kind = kind.as_name()?;
    let wanted = match kind {
        b"Widget" | b"Link" => true,
        b"Popup" => false,
        // An answer to another note is not seen on the page.
        _ => notes && (!one.contains(b"IRT") || get(b"RT").is_some_and(|rt| rt.as_name() == Some(b"Group"))),
    };
    // A note seen on the screen is expected on the paper too, even where the program that made it did not say so.
    let note = !matches!(kind, b"Widget" | b"Link") && flags & NO_VIEW == 0;
    if !wanted || flags & HIDDEN != 0 || (flags & PRINT == 0 && !note) {
        return None;
    }
    let looks = get(b"AP")?;
    let look = cos.resolve(looks.as_dict()?.get(b"N")?);
    let look = match &*look {
        // One for each state, such as a box with its mark and without.
        Object::Dict(states) => cos.resolve(states.get(get(b"AS")?.as_name()?)?),
        _ => look.clone(),
    };
    let Object::Stream(look) = &*look else {
        return None;
    };
    let four = |from: &Dict, key: &[u8]| -> Option<Vec<f64>> {
        let all = cos.resolve(from.get(key)?);
        all.as_array()?.iter().map(|v| cos.resolve(v).as_f64()).collect()
    };
    let [x0, y0, x1, y1]: [f64; 4] = four(one, b"Rect")?.try_into().ok()?;
    let (x0, y0, x1, y1) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
    let [l, b, r, t]: [f64; 4] = four(&look.dict, b"BBox")?.try_into().ok()?;
    let own = four(&look.dict, b"Matrix").and_then(|m| <[f64; 6]>::try_from(m).ok());
    let own = own.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    // Its box, turned as it asks, is made to fill its place on the page.
    let corners = [(l, b), (r, b), (l, t), (r, t)].map(|(x, y)| {
        let [ma, mb, mc, md, me, mf] = own;
        (ma * x + mc * y + me, mb * x + md * y + mf)
    });
    let least = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::INFINITY, f64::min);
    let most = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
    let (left, right, low, high) = (least(|p| p.0), most(|p| p.0), least(|p| p.1), most(|p| p.1));
    let (across, up) = ((x1 - x0) / (right - left), (y1 - y0) / (high - low));
    let fit = [across, 0.0, 0.0, up, x0 - left * across, y0 - low * up];
    // The sign of a comment stays upright on a page that was turned, about its corner at the top left.
    let stays = flags & NO_ROTATE != 0 || kind == b"Text";
    let (sin, cos_) = match page.rotation(cos).rem_euclid(360) {
        90 if stays => (1.0, 0.0),
        180 if stays => (0.0, -1.0),
        270 if stays => (-1.0, 0.0),
        _ => (0.0, 1.0),
    };
    let turned = |x: f64, y: f64| (x * cos_ - y * sin, x * sin + y * cos_);
    let ((a, b), (c, d)) = (turned(fit[0], fit[1]), turned(fit[2], fit[3]));
    let (e, f) = turned(fit[4] - x0, fit[5] - y1);
    let place = [a, b, c, d, e + x0, f + y1];
    if place.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut look = look.clone();
    look.dict.set(b"Subtype".to_vec(), Object::name("Form"));
    // The layer it belongs to, which may be off.
    if let Some(layer) = one.get(b"OC").filter(|_| !look.dict.contains(b"OC")) {
        look.dict.set(b"OC".to_vec(), layer.clone());
    }
    Some((look, place))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f64, f64) = (595.28, 841.89);

    fn order(pages: Vec<usize>, arrange: Arrange) -> Order {
        Order {
            pages,
            paper: A4,
            arrange,
            actual: false,
            notes: true,
            whole: false,
        }
    }

    fn on(sheets: &[Sheet]) -> Vec<Vec<usize>> {
        (sheets.iter())
            .map(|sheet| sheet.placed.iter().map(|placed| placed.page).collect())
            .collect()
    }

    #[test]
    fn pages_are_chosen_as_they_are_written() {
        assert_eq!(range("1-3, 8", 10), Ok(vec![0, 1, 2, 7]));
        assert_eq!(range("9-; -2", 10), Ok(vec![8, 9, 0, 1]));
        assert_eq!(range("3–1", 10), Ok(vec![2, 1, 0]));
        assert_eq!(range(" ", 10), Ok(vec![]));
        assert_eq!(range("12", 10), Err(Wrong::Beyond));
        assert_eq!(range("0", 10), Err(Wrong::Beyond));
        for typed in ["one", "-", "1-2-3", "+1"] {
            assert_eq!(range(typed, 10), Err(Wrong::Unclear), "{typed}");
        }
    }

    #[test]
    fn a_page_fills_the_paper_or_keeps_its_size() {
        let mut order = order(vec![0, 1], Arrange::One);
        let sizes = [(300.0, 400.0), (400.0, 300.0)];
        let sheets = order.sheets(&sizes);
        assert!(!sheets[0].lying() && sheets[1].lying());
        let first = &sheets[0].placed[0];
        assert!((first.scale * 300.0 - (A4.0 - 2.0 * MARGIN)).abs() < 0.01);
        assert!((first.at.0 - MARGIN).abs() < 0.01);
        order.actual = true;
        let first = &order.sheets(&sizes)[0].placed[0];
        assert_eq!(first.scale, 1.0);
        assert!((first.at.0 * 2.0 + 300.0 - A4.0).abs() < 0.01 && (first.at.1 * 2.0 + 400.0 - A4.1).abs() < 0.01);
    }

    #[test]
    fn more_pages_share_a_side() {
        let tall = [(400.0, 600.0); 5];
        let two = order((0..5).collect(), Arrange::Two).sheets(&tall);
        assert_eq!(on(&two), [vec![0, 1], vec![2, 3], vec![4]]);
        assert!(two[0].lying() && two[0].placed[0].at.0 < two[0].placed[1].at.0);
        let wide = order((0..5).collect(), Arrange::Two).sheets(&[(600.0, 400.0); 5]);
        assert!(!wide[0].lying() && wide[0].placed[0].at.1 > wide[0].placed[1].at.1);
        let four = order((0..5).collect(), Arrange::Four).sheets(&tall);
        assert_eq!(on(&four), [vec![0, 1, 2, 3], vec![4]]);
        assert!(!four[0].lying() && four[0].placed[0].at.1 > four[0].placed[2].at.1);
    }

    #[test]
    fn a_booklet_is_folded_in_the_middle() {
        let tall = [(400.0, 600.0); 8];
        let whole = order((0..8).collect(), Arrange::Booklet).sheets(&tall);
        assert_eq!(on(&whole), [[7, 0], [1, 6], [5, 2], [3, 4]]);
        // With fewer pages some are white, and those there are stay on their half.
        let some = order((0..5).collect(), Arrange::Booklet).sheets(&tall);
        assert_eq!(on(&some), [vec![0], vec![1], vec![2], vec![3, 4]]);
        assert!(some[0].placed[0].at.0 > A4.1 / 2.0 && some[1].placed[0].at.0 < A4.1 / 2.0);
    }
}
