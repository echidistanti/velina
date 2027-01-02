//! Printing: the printers there are, how a sheet will look, and the way to the printer.

use crate::comic::{Comic, Shelf};
use crate::document::{PAUSE, Size, Source, draw, points};
use crate::draft::turn_pages;
use crate::sheets::{Arrange, Order, Placed, Sheet, impose};
use crate::turn::Turn;
use gpui_kit::RenderImage;
use image::Frame;
use pdfcraft_cos::{CosError, Dict, Document as Cos, Object, Stream};
use pdfcraft_render::{PageRenderer, RenderConfig};
use std::collections::HashMap;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, mpsc};

#[cfg(not(windows))]
mod cups;
#[cfg(windows)]
mod spool;

#[cfg(not(windows))]
pub use cups::{printers, skills};
#[cfg(windows)]
pub use spool::{printers, skills};

/// The papers to choose among, by the names CUPS has for them, and their measures in points.
const PAPERS: [(&str, (f64, f64)); 7] = [
    ("A4", (595.28, 841.89)),
    ("A3", (841.89, 1190.55)),
    ("A5", (419.53, 595.28)),
    ("A6", (297.64, 419.53)),
    ("Letter", (612.0, 792.0)),
    ("Legal", (612.0, 1008.0)),
    ("Tabloid", (792.0, 1224.0)),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    /// What the system knows it by.
    pub id: String,
    /// What people call it.
    pub name: String,
}

/// What a printer can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Skills {
    pub papers: Vec<Paper>,
    /// The paper it is loaded with, among those.
    pub usual: usize,
    pub two_sided: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    pub name: String,
    pub size: (f64, f64),
}

impl Skills {
    /// Of a printer nothing is known of.
    pub fn any() -> Self {
        Self {
            papers: papers(|_, _| true),
            usual: 0,
            two_sided: true,
        }
    }

    /// Where the paper of this name is, or the one in use.
    pub fn paper(&self, name: Option<&str>) -> usize {
        let named = name.and_then(|name| self.papers.iter().position(|paper| paper.name == name));
        named.unwrap_or(self.usual)
    }
}

/// Those that are wanted, of the papers there are.
fn papers(wanted: impl Fn(&str, (f64, f64)) -> bool) -> Vec<Paper> {
    let all = PAPERS.iter().filter(|(name, size)| wanted(name, *size));
    all.map(|&(name, size)| Paper {
        name: name.to_owned(),
        size,
    })
    .collect()
}

/// All a printer has to be told.
pub struct Errand {
    pub printer: String,
    pub paper: String,
    pub copies: u32,
    pub two_sided: bool,
    pub grey: bool,
    pub title: String,
    pub order: Order,
}

/// How the two sides of a sheet go together.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sides {
    One,
    LongEdge,
    ShortEdge,
}

/// So that both sides of a sheet are upright when it is turned as the page of a book: one that lies on its side is turned
/// over its short edge.
fn sides(arrange: Arrange, two_sided: bool, sheets: &[Sheet]) -> Sides {
    let lying = sheets.first().is_some_and(Sheet::lying);
    match (arrange, two_sided) {
        (Arrange::Booklet, _) => Sides::ShortEdge,
        (_, false) => Sides::One,
        _ if lying => Sides::ShortEdge,
        _ => Sides::LongEdge,
    }
}

/// A side of a sheet to be shown before it is printed.
pub struct Preview {
    pub sheet: Sheet,
    pub notes: bool,
    pub grey: bool,
    /// In pixels.
    pub width: u32,
    pub number: u64,
}

pub type Previews = async_channel::Receiver<(u64, Arc<RenderImage>)>;

/// The document as it was when one asked to print it.
#[derive(Clone)]
pub struct Press {
    pub(crate) source: Source,
    pub(crate) turn: Turn,
}

/// The same, read.
enum Plates {
    Pdf(Box<Cos>),
    Comic(Arc<Comic>, Turn),
}

impl Press {
    fn read(&self) -> Result<Plates, String> {
        match &self.source {
            Source::Comic(comic) => Ok(Plates::Comic(comic.clone(), self.turn)),
            // With what was written on it, and turned.
            Source::Pdf { paper, config, .. } => {
                let mut cos =
                    Cos::open_with_password(paper.latest().1, config.password.as_deref()).map_err(|e| e.to_string())?;
                turn_pages(&mut cos, self.turn).map_err(|e| e.to_string())?;
                Ok(Plates::Pdf(Box::new(cos)))
            }
        }
    }

    /// Prepares the sheets and hands them to the printer. Slow: not for the thread of the window.
    pub fn send(&self, errand: &Errand) -> Result<(), String> {
        let order = &errand.order;
        let (pdf, sheets) = self.made(order, true)?;
        let sides = sides(order.arrange, errand.two_sided, &sheets);
        #[cfg(not(windows))]
        let given = cups::hand_over(&pdf, errand, sides);
        #[cfg(windows)]
        let given = spool::hand_over(&pdf, errand, sides);
        given
    }

    /// The same sheets in a file, as they are seen: what was written is part of the page, and the words stay words.
    /// Slow: not for the thread of the window.
    pub fn save(&self, order: &Order, to: &Path) -> Result<(), String> {
        let (pdf, _) = self.made(order, false)?;
        let folder = to.parent().filter(|f| !f.as_os_str().is_empty());
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        // Whole or not at all.
        let write = || -> std::io::Result<()> {
            let mut file = builder.tempfile_in(folder.unwrap_or(Path::new(".")))?;
            file.write_all(&pdf)?;
            file.as_file().sync_all()?;
            file.persist(to)?;
            Ok(())
        };
        write().map_err(|e| e.to_string())
    }

    fn made(&self, order: &Order, upright: bool) -> Result<(Vec<u8>, Vec<Sheet>), String> {
        let make = || {
            let plates = self.read()?;
            let sheets = order.sheets(&plates.sizes());
            let pdf = plates
                .sheets(&sheets, order.notes, upright)
                .map_err(|e| e.to_string())?;
            Ok::<_, String>((pdf, sheets))
        };
        catch_unwind(AssertUnwindSafe(make)).map_err(|_| "the file is damaged")?
    }

    /// Starts a thread that draws the sides of the sheets as they are asked for. Of more asked for at once, only the last.
    pub fn previews(&self) -> (mpsc::Sender<Preview>, Previews) {
        let (wants, inbox) = mpsc::channel::<Preview>();
        let (out, drawn) = async_channel::unbounded();
        let press = self.clone();
        std::thread::spawn(move || {
            let mut plates = None;
            while let Ok(mut want) = inbox.recv() {
                while let Ok(later) = inbox.try_recv() {
                    want = later;
                }
                // One can print all the same, without seeing it first.
                let mut show = || {
                    if plates.is_none() {
                        plates = press.read().ok();
                    }
                    plates.as_ref()?.show(&want)
                };
                let Ok(Some(picture)) = catch_unwind(AssertUnwindSafe(&mut show)) else {
                    continue;
                };
                if out.send_blocking((want.number, picture)).is_err() {
                    return;
                }
            }
        });
        (wants, drawn)
    }
}

impl Plates {
    /// How big each page is, as it is seen.
    fn sizes(&self) -> Vec<Size> {
        match self {
            Self::Pdf(cos) => (pdfcraft_model::pages(cos).iter())
                .map(|page| page.display_size(cos))
                .map(|(w, h)| (w as f32, h as f32))
                .collect(),
            Self::Comic(comic, turn) => {
                let mut shelf = Shelf::new(comic.clone());
                (0..comic.count())
                    .map(|page| turn.size(size_of(&mut shelf, page)))
                    .collect()
            }
        }
    }

    fn sheets(&self, sheets: &[Sheet], notes: bool, upright: bool) -> Result<Vec<u8>, CosError> {
        match self {
            Self::Pdf(cos) => impose(cos, sheets, notes, upright),
            Self::Comic(comic, turn) => {
                let (mut cos, sheets) = bind(comic, sheets)?;
                turn_pages(&mut cos, *turn)?;
                impose(&cos, &sheets, notes, upright)
            }
        }
    }

    /// What is given to the printer for that side, drawn: white paper, whatever the light one reads in.
    fn show(&self, want: &Preview) -> Option<Arc<RenderImage>> {
        let pdf = self.sheets(std::slice::from_ref(&want.sheet), want.notes, false).ok()?;
        let mut renderer = PageRenderer::new(Arc::new(pdf), RenderConfig::default().on_screen());
        let scale = want.width as f32 / want.sheet.size.0 as f32;
        let mut picture = draw(&mut renderer, 0, scale, false)?;
        if want.grey {
            for pixel in picture.as_chunks_mut::<4>().0 {
                let [b, g, r, _] = pixel.map(u32::from);
                pixel[..3].fill(((r * 77 + g * 150 + b * 29) / 256) as u8);
            }
        }
        Some(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
    }
}

fn wait(shelf: &Shelf, page: usize) {
    while !shelf.ready(page) {
        std::thread::sleep(PAUSE);
    }
}

fn size_of(shelf: &mut Shelf, page: usize) -> Size {
    wait(shelf, page);
    points(shelf.size(page).unwrap_or((800, 1200)))
}

/// A PDF of the pages of a comic that are on these sheets, and the sheets with the numbers they have in it. A page that
/// cannot be read is white.
fn bind(comic: &Arc<Comic>, sheets: &[Sheet]) -> Result<(Cos, Vec<Sheet>), CosError> {
    let mut shelf = Shelf::new(comic.clone());
    let mut cos = Cos::new_empty();
    let root = cos.root().map(|root| cos.get(root));
    let Some(tree) = root.and_then(|root| root.as_dict()?.reference(b"Pages")) else {
        return Ok((cos, Vec::new()));
    };
    let mut done: HashMap<usize, usize> = HashMap::new();
    let mut kids: Vec<Object> = Vec::new();
    let mut bound = Vec::with_capacity(sheets.len());
    for sheet in sheets {
        let mut placed = Vec::with_capacity(sheet.placed.len());
        for one in &sheet.placed {
            let page = match done.get(&one.page) {
                Some(&page) => page,
                None => {
                    let mut page = page_of(&mut cos, &mut shelf, one.page);
                    page.set(b"Parent".to_vec(), Object::Ref(tree));
                    kids.push(Object::Ref(cos.add(Object::Dict(page))));
                    done.insert(one.page, kids.len() - 1);
                    kids.len() - 1
                }
            };
            placed.push(Placed { page, ..one.clone() });
        }
        bound.push(Sheet {
            size: sheet.size,
            placed,
        });
    }
    cos.update_dict(tree, |tree| {
        tree.set(b"Count".to_vec(), Object::Int(kids.len() as i64));
        tree.set(b"Kids".to_vec(), Object::Array(kids));
    })?;
    Ok((cos, bound))
}

fn page_of(cos: &mut Cos, shelf: &mut Shelf, page: usize) -> Dict {
    let (w, h) = size_of(shelf, page);
    let mut sheet = Dict::new();
    sheet.set(b"Type".to_vec(), Object::name("Page"));
    let corners = [0.0, 0.0, w, h].map(|v: f32| Object::Real(v.into()));
    sheet.set(b"MediaBox".to_vec(), Object::Array(corners.to_vec()));
    let Some(plate) = shelf.plate(page) else {
        return sheet;
    };
    let mut about = Dict::new();
    about.set(b"Type".to_vec(), Object::name("XObject"));
    about.set(b"Subtype".to_vec(), Object::name("Image"));
    about.set(b"Width".to_vec(), Object::Int(plate.size.0.into()));
    about.set(b"Height".to_vec(), Object::Int(plate.size.1.into()));
    let colours = if plate.grey { "DeviceGray" } else { "DeviceRGB" };
    about.set(b"ColorSpace".to_vec(), Object::name(colours));
    about.set(b"BitsPerComponent".to_vec(), Object::Int(8));
    about.set(b"Filter".to_vec(), Object::name("DCTDecode"));
    let picture = cos.add(Object::Stream(Stream::from_raw(about, plate.jpeg)));
    let mut named = Dict::new();
    named.set(b"Picture".to_vec(), Object::Ref(picture));
    let mut resources = Dict::new();
    resources.set(b"XObject".to_vec(), Object::Dict(named));
    sheet.set(b"Resources".to_vec(), Object::Dict(resources));
    let ink = format!("{w} 0 0 {h} 0 0 cm /Picture Do");
    let ink = cos.add(Object::Stream(Stream::flate(Dict::new(), ink.as_bytes())));
    sheet.set(b"Contents".to_vec(), Object::Ref(ink));
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    fn order(pages: Vec<usize>, arrange: Arrange) -> Order {
        Order {
            pages,
            paper: PAPERS[0].1,
            arrange,
            actual: false,
            notes: true,
            whole: false,
        }
    }

    fn open(path: &Path) -> Document {
        Document::open(path, None, async_channel::unbounded().0).expect("it opens")
    }

    fn sample(name: &str) -> Press {
        open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).press()
    }

    /// The PDF for the printer, and how big its pages are.
    fn printed(press: &Press, order: &Order) -> (Vec<u8>, Vec<(i64, i64)>) {
        let plates = press.read().expect("it is read");
        let sheets = order.sheets(&plates.sizes());
        let pdf = plates.sheets(&sheets, order.notes, true).expect("made");
        let sizes = Plates::Pdf(Box::new(Cos::open(Arc::new(pdf.clone())).expect("a PDF"))).sizes();
        let round = |(w, h): (f32, f32)| (w.round() as i64, h.round() as i64);
        (pdf, sizes.into_iter().map(round).collect())
    }

    fn seen(press: &Press, order: &Order, side: usize, grey: bool) -> Vec<u8> {
        let plates = press.read().expect("it is read");
        let want = Preview {
            sheet: order.sheets(&plates.sizes())[side].clone(),
            notes: order.notes,
            grey,
            width: 400,
            number: 0,
        };
        let picture = plates.show(&want).expect("a picture");
        picture.as_bytes(0).expect("one frame").to_vec()
    }

    #[test]
    fn every_sheet_goes_in_upright() {
        let press = sample("sample.pdf");
        for (arrange, sides) in [
            (Arrange::One, 3),
            (Arrange::Two, 2),
            (Arrange::Four, 1),
            (Arrange::Booklet, 2),
        ] {
            let (pdf, sizes) = printed(&press, &order(vec![0, 1, 2], arrange));
            assert_eq!(sizes, vec![(595, 842); sides]);
            // All the words are still words.
            let text: usize = (0..sides)
                .map(|side| {
                    let mut renderer = PageRenderer::new(Arc::new(pdf.clone()), RenderConfig::default());
                    crate::document::text(&mut renderer, side).find("velina - page").len()
                })
                .sum();
            assert_eq!(text, 3, "{arrange:?}");
        }
    }

    #[test]
    fn a_protected_file_is_printed_without_its_password() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/locked.pdf");
        let doc = Document::open(&path, Some("velina prova"), async_channel::unbounded().0).expect("it opens");
        let (_, sizes) = printed(&doc.press(), &order(vec![0], Arrange::One));
        assert_eq!(sizes.len(), 1);
    }

    #[test]
    fn a_comic_is_printed_with_the_pages_asked_for() {
        let home = tempfile::tempdir().expect("a folder");
        let press = open(&crate::comic::tests::cbz(home.path())).press();
        let order = order(vec![1, 2, 1], Arrange::One);
        assert_eq!(printed(&press, &order).1, [(595, 842); 3]);
        // Page 2 is dark red, and wider than high: in the middle of the sheet there it is.
        let middle = |bytes: Vec<u8>| bytes[bytes.len() / 2..][..4].to_vec();
        let [b, g, r, _] = middle(seen(&press, &order, 0, false))[..] else {
            panic!("a pixel");
        };
        assert!(b < 20 && g < 20 && r < 30);
    }

    #[test]
    fn notes_are_printed_or_left_out() {
        let press = sample("noted.pdf");
        let mut order = order(vec![0], Arrange::One);
        let with = seen(&press, &order, 0, false);
        order.notes = false;
        assert!(seen(&press, &order, 0, false) != with);
    }

    #[test]
    fn in_grey_nothing_has_a_colour() {
        let press = sample("noted.pdf");
        let bytes = seen(&press, &order(vec![0], Arrange::One), 0, true);
        assert!(bytes.as_chunks::<4>().0.iter().all(|c| c[0] == c[1] && c[1] == c[2]));
    }

    #[test]
    fn what_is_written_in_a_form_is_printed() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/form.pdf");
        let mut doc = open(&path);
        let mut order = order(vec![0], Arrange::One);
        // Fields are not notes.
        order.notes = false;
        let empty = seen(&doc.press(), &order, 0, false);
        let name = pdfcraft_forms::FieldValue::Text("Mario Rossi".into());
        doc.fill(0, &name).expect("it is written");
        assert!(seen(&doc.press(), &order, 0, false) != empty);
    }

    #[test]
    fn a_saved_copy_is_flat_and_keeps_the_size_of_its_pages() {
        let home = tempfile::tempdir().expect("a folder");
        for name in ["noted.pdf", "form.pdf"] {
            let press = sample(name);
            let sizes = press.read().expect("it is read").sizes();
            let mut order = order((0..sizes.len()).collect(), Arrange::One);
            order.whole = true;
            let to = home.path().join(name);
            press.save(&order, &to).expect("saved");
            let cos = Cos::open(Arc::new(std::fs::read(&to).expect("there"))).expect("a PDF");
            assert_eq!(Plates::Pdf(Box::new(cos.clone())).sizes(), sizes);
            let root = cos.get(cos.root().expect("a root"));
            assert!(root.as_dict().expect("a dictionary").get(b"AcroForm").is_none());
            for page in pdfcraft_model::pages(&cos) {
                let page = cos.get(page.obj);
                assert!(page.as_dict().expect("a dictionary").get(b"Annots").is_none());
            }
        }
    }
}
