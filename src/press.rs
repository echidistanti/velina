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
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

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

/// CUPS also looks for printers around the network: past this, one goes on with those it has found.
const PATIENCE: Duration = Duration::from_secs(12);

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
        able("")
    }

    /// Where the paper of this name is, or the one in use.
    pub fn paper(&self, name: Option<&str>) -> usize {
        let named = name.and_then(|name| self.papers.iter().position(|paper| paper.name == name));
        named.unwrap_or(self.usual)
    }
}

/// What a command of CUPS says, in English. Nothing if it is not there, or does not answer in time.
fn ask(program: &str, args: &[&str]) -> String {
    let mut command = Command::new(program);
    command.args(args).env("LC_ALL", "C").stdin(Stdio::null());
    let (out, answer) = mpsc::channel();
    // One that never answers is left to its thread.
    std::thread::spawn(move || out.send(command.output()));
    match answer.recv_timeout(PATIENCE) {
        Ok(Ok(said)) => String::from_utf8_lossy(&said.stdout).into_owned(),
        _ => String::new(),
    }
}

/// The printers there are, and which one the system would use. Slow: not for the thread of the window.
pub fn printers() -> (Vec<Printer>, usize) {
    listed(&ask("lpstat", &["-l", "-p", "-d"]), &ask("lpstat", &["-e"]))
}

/// `known` has the names people gave them; `around` also those that are found when they are needed.
fn listed(known: &str, around: &str) -> (Vec<Printer>, usize) {
    let mut all: Vec<Printer> = Vec::new();
    let mut usual = None;
    for line in known.lines() {
        if let Some(id) = line.strip_prefix("printer ").and_then(|l| l.split_whitespace().next()) {
            all.push(Printer {
                id: id.to_owned(),
                name: id.to_owned(),
            });
        } else if let (Some(name), Some(last)) = (line.trim_start().strip_prefix("Description:"), all.last_mut()) {
            if !name.trim().is_empty() {
                last.name = name.trim().to_owned();
            }
        } else if let Some(id) = line.strip_prefix("system default destination:") {
            usual = Some(id.trim().to_owned());
        }
    }
    for id in around.lines().map(str::trim).filter(|id| !id.is_empty()) {
        if all.iter().all(|printer| printer.id != id) {
            all.push(Printer {
                id: id.to_owned(),
                name: id.replace('_', " "),
            });
        }
    }
    let at = usual.and_then(|usual| all.iter().position(|printer| printer.id == usual));
    (all, at.unwrap_or(0))
}

/// Slow as well.
pub fn skills(printer: &str) -> Skills {
    able(&ask("lpoptions", &["-p", printer, "-l"]))
}

/// From lines such as "PageSize/Media Size: Letter *A4 A5", where the star is on what is in use.
fn able(options: &str) -> Skills {
    let find = |wanted: &str| {
        let line = options
            .lines()
            .find(|line| line.split(['/', ':']).next() == Some(wanted))?;
        Some(line.rsplit_once(':')?.1.split_whitespace().collect::<Vec<_>>())
    };
    let sizes = find("PageSize").unwrap_or_default();
    let has = |name: &str| sizes.iter().any(|size| size.trim_start_matches('*') == name);
    let told = PAPERS.iter().any(|(name, _)| has(name));
    // One that says nothing of what it can do is taken to do everything.
    let papers = PAPERS.iter().filter(|(name, _)| !told || has(name));
    let papers: Vec<Paper> = papers
        .map(|&(name, size)| Paper {
            name: name.to_owned(),
            size,
        })
        .collect();
    let in_use = |paper: &Paper| sizes.iter().any(|size| size.strip_prefix('*') == Some(&paper.name));
    Skills {
        usual: papers.iter().position(in_use).unwrap_or(0),
        papers,
        two_sided: options.trim().is_empty() || find("Duplex").is_some_and(|ways| ways.len() > 1),
    }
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

/// So that both sides of a sheet are upright when it is turned as the page of a book: one that lies on its side is turned
/// over its short edge.
fn sides(arrange: Arrange, two_sided: bool, sheets: &[Sheet]) -> &'static str {
    let lying = sheets.first().is_some_and(Sheet::lying);
    match (arrange, two_sided) {
        (Arrange::Booklet, _) => "two-sided-short-edge",
        (_, false) => "one-sided",
        _ if lying => "two-sided-short-edge",
        _ => "two-sided-long-edge",
    }
}

impl Errand {
    fn words(&self, sheets: &[Sheet]) -> Vec<String> {
        let mut options = vec![
            format!("media={}", self.paper),
            format!("sides={}", sides(self.order.arrange, self.two_sided, sheets)),
            "collate=true".to_owned(),
            // The sheets are as big as the paper already.
            "print-scaling=none".to_owned(),
            "fit-to-page=false".to_owned(),
        ];
        if self.grey {
            options.push("print-color-mode=monochrome".to_owned());
        }
        let mut words = vec!["-d".to_owned(), self.printer.clone()];
        words.extend(["-n".to_owned(), self.copies.to_string()]);
        words.extend(["-t".to_owned(), self.title.clone()]);
        words.extend(options.into_iter().flat_map(|option| ["-o".to_owned(), option]));
        words
    }
}

/// Gives the PDF to CUPS, without leaving it in any file on the way.
fn hand_over(pdf: &[u8], words: Vec<String>) -> Result<(), String> {
    let mut lp = Command::new("lp")
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("lp: {e}"))?;
    // Closed at the end of the line: there CUPS knows that it has it all.
    let given = lp.stdin.take().map(|mut to| to.write_all(pdf));
    let said = lp.wait_with_output().map_err(|e| e.to_string())?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        return Err(why.trim().trim_start_matches("lp: ").to_owned());
    }
    match given {
        Some(Err(e)) => Err(e.to_string()),
        _ => Ok(()),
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
        let make = || {
            let plates = self.read()?;
            let sheets = order.sheets(&plates.sizes());
            let pdf = plates.sheets(&sheets, order.notes, true).map_err(|e| e.to_string())?;
            Ok::<_, String>((pdf, sheets))
        };
        let (pdf, sheets) = catch_unwind(AssertUnwindSafe(make)).map_err(|_| "the file is damaged")??;
        hand_over(&pdf, errand.words(&sheets))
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
    use std::path::Path;

    fn order(pages: Vec<usize>, arrange: Arrange) -> Order {
        Order {
            pages,
            paper: PAPERS[0].1,
            arrange,
            actual: false,
            notes: true,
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
    fn printers_are_read_from_what_cups_says() {
        let known = "printer Office is idle.  enabled since Thu\n\tForm mounted:\n\tDescription: Second floor\n\
                     printer Home now printing Home-3.\n\tDescription:\nsystem default destination: Home\n";
        let (all, usual) = listed(known, "Home\nOffice\nHP_Envy_6000\n");
        let names: Vec<_> = all.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        assert_eq!(
            names,
            [
                ("Office", "Second floor"),
                ("Home", "Home"),
                ("HP_Envy_6000", "HP Envy 6000")
            ]
        );
        assert_eq!(usual, 1);
        assert_eq!(listed("no system default destination\n", ""), (Vec::new(), 0));
    }

    #[test]
    fn a_printer_tells_what_it_can_do() {
        let told = able(
            "PageSize/Media Size: Letter Legal *A4 A5 A4.Borderless Custom.WIDTHxHEIGHT\n\
             Duplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble\n",
        );
        let names: Vec<_> = told.papers.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["A4", "A5", "Letter", "Legal"]);
        assert!(told.usual == 0 && told.two_sided);
        assert!(!able("PageSize/Media Size: *Letter A4\n").two_sided);
        // Not a word: everything is tried.
        let silent = able("");
        assert!(silent.papers.len() == PAPERS.len() && silent.two_sided);
    }

    #[test]
    fn the_printer_is_told_everything() {
        let errand = |arrange, two_sided| Errand {
            printer: "Home".into(),
            paper: "A4".into(),
            copies: 2,
            two_sided,
            grey: true,
            title: "a book.pdf".into(),
            order: order(vec![0, 1], arrange),
        };
        let words = |arrange, two_sided| {
            let errand = errand(arrange, two_sided);
            errand.words(&errand.order.sheets(&[(400.0, 600.0); 2])).join(" ")
        };
        let one = words(Arrange::One, true);
        assert!(one.starts_with("-d Home -n 2 -t a book.pdf -o media=A4 -o sides=two-sided-long-edge"));
        assert!(one.ends_with("-o print-color-mode=monochrome"));
        assert!(words(Arrange::One, false).contains("sides=one-sided"));
        assert!(words(Arrange::Two, true).contains("sides=two-sided-short-edge"));
        assert!(words(Arrange::Booklet, false).contains("sides=two-sided-short-edge"));
    }
}
