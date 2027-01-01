//! An open file, a PDF or a comic: the sizes of its pages, and a thread of its own that draws them.

use crate::comic::{Comic, Shelf, TALLEST};
use crate::draft::{Barred, Copy, Draft, Paper, Refusal, Stamp, stamp};
use crate::epub;
use crate::links::{self, Link};
use crate::notes::Note;
use crate::outline::{self, Entry};
use crate::press::Press;
use crate::tone::Tone;
use crate::turn::Turn;
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use pdfcraft_cos::{CosError, Document as Cos};
use pdfcraft_forms::FieldValue;
use pdfcraft_render::{OpenError, PageRenderer, PageText, RenderConfig, RenderRequest, RequestKind, inspect};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Width and height, in points.
pub type Size = (f32, f32);

/// A picture is never asked wider than this: beyond, it is stretched.
pub const WIDEST: u32 = 4000;

/// Pages farther than this from the one on screen are not drawn, and their pictures are let go. Fewer when the
/// pictures are big, not to fill the memory.
pub fn near(width: u32) -> usize {
    if width > 2500 { 2 } else { 6 }
}

/// How a page is drawn: how many pixels wide, in what light, after how many changes to what is written in it, and how
/// turned.
pub type Look = (u32, Tone, u32, Turn);

struct Ask {
    page: usize,
    look: Look,
}

/// Whose text to read: one page at once, or all of them when there is time.
pub enum Want {
    Page(usize),
    All,
}

pub type Texts = async_channel::Receiver<(usize, Arc<PageText>)>;

/// A page in small, or why there is none.
pub enum Thumb {
    Drawn(Arc<RenderImage>),
    Failed,
    /// So many others were asked for after it that it is surely out of view.
    Skipped,
}

pub type Thumbs = async_channel::Receiver<(usize, Tone, Thumb)>;

/// A page wanted in small.
pub type Small = (usize, Look);

/// More small pages than this are never in view at once.
const WAITING: usize = 24;

/// Sizes of pages found out after the file was opened, before turning them.
pub type Sizes = async_channel::Receiver<Vec<(usize, Size)>>;

/// With nothing to do for so long, a thread lets go of the file as it had read it, and of what it had unpacked of it: to
/// begin again takes a few thousandths of a second.
const REST: Duration = Duration::from_secs(5);
/// The one that draws the pages in view waits longer: one may just be reading.
const LONG_REST: Duration = Duration::from_secs(30);

/// How often to look whether a page has been unpacked.
pub const PAUSE: Duration = Duration::from_millis(30);

/// What comes back: no picture if the page was scrolled away, or could not be drawn.
pub struct Drawn {
    pub page: usize,
    pub look: Look,
    pub picture: Option<Arc<RenderImage>>,
    pub failed: bool,
    /// The size of the page before turning it, where only drawing it tells.
    pub size: Option<Size>,
}

/// The first page of a file, for the window with nothing in it.
pub enum Cover {
    Drawn(Arc<RenderImage>),
    /// It wants its password.
    Locked,
    None,
}

/// So big a file is not read only to show its first page.
const HEAVIEST: u64 = 300_000_000;

/// Draws the first page so many pixels wide. Nothing of it is kept on the disk. Slow: not for the thread of the window.
pub fn cover(path: &Path, width: u32) -> Cover {
    let picture = match Comic::open(path) {
        _ if let Some(picture) = epub::cover(path, width) => picture,
        Ok(Some(comic)) => {
            let comic = Arc::new(comic);
            let mut shelf = Shelf::new(comic.clone());
            let start = Instant::now();
            while !shelf.ready(0) && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(PAUSE);
            }
            let first = if shelf.ready(0) { shelf.draw(0, width) } else { None };
            comic.close();
            first.map(|(picture, _)| picture)
        }
        Ok(None) => {
            if std::fs::metadata(path).is_ok_and(|about| about.len() > HEAVIEST) {
                return Cover::None;
            }
            let Ok(bytes) = std::fs::read(path).map(Arc::new) else {
                return Cover::None;
            };
            let cos = match Cos::open_with_password(bytes.clone(), None) {
                Ok(cos) => cos,
                Err(CosError::NeedsPassword | CosError::WrongPassword) => return Cover::Locked,
                Err(_) => return Cover::None,
            };
            let mut renderer = PageRenderer::new(bytes, RenderConfig::default().on_screen());
            pdfcraft_model::page_at(&cos, 0).and_then(|page| {
                let (wide, _) = page.display_size(&cos);
                draw(&mut renderer, 0, width as f32 / (wide as f32).max(1.0), true)
            })
        }
        Err(_) => None,
    };
    match picture {
        Some(picture) => Cover::Drawn(Arc::new(RenderImage::new(vec![Frame::new(picture)]))),
        None => Cover::None,
    }
}

/// Where the pages come from.
#[derive(Clone)]
pub(crate) enum Source {
    Pdf {
        paper: Arc<Paper>,
        config: RenderConfig,
        sizes: Arc<Vec<Size>>,
    },
    Comic(Arc<Comic>),
}

/// Draws the pages for one thread.
enum Painter {
    Pdf {
        renderer: Box<PageRenderer>,
        /// How many times the PDF had changed when the renderer read it.
        read: u32,
        paper: Arc<Paper>,
        config: RenderConfig,
        sizes: Arc<Vec<Size>>,
    },
    Comic(Box<Shelf>),
}

impl Painter {
    fn new(source: Source) -> Self {
        match source {
            Source::Pdf { paper, config, sizes } => {
                let (read, bytes) = paper.latest();
                let config = config.on_screen();
                Self::Pdf {
                    renderer: Box::new(PageRenderer::new(bytes, config.clone())),
                    read,
                    paper,
                    config,
                    sizes,
                }
            }
            Source::Comic(comic) => Self::Comic(Box::new(Shelf::new(comic))),
        }
    }

    fn ready(&self, page: usize) -> bool {
        match self {
            Self::Pdf { .. } => true,
            Self::Comic(shelf) => shelf.ready(page),
        }
    }

    /// The page so many pixels wide, or less, and its size if this is how it is found out.
    fn draw(
        &mut self,
        page: usize,
        (width, tone, _, turn): Look,
        preview: bool,
    ) -> Option<(Arc<RenderImage>, Option<Size>)> {
        let comic = matches!(self, Self::Comic(_));
        let (mut picture, size) = match self {
            Self::Pdf {
                renderer,
                read,
                paper,
                config,
                sizes,
            } => {
                let (now, bytes) = paper.latest();
                if now != *read {
                    (**renderer, *read) = (PageRenderer::new(bytes, config.clone()), now);
                }
                let (w, h) = turn.size(*sizes.get(page)?);
                let scale = (width as f32 / w).min(TALLEST / h);
                (draw(renderer, page, scale, preview)?, None)
            }
            Self::Comic(shelf) => {
                // As wide as it will be high, if it is to lie on its side.
                let width = match shelf.size(page).filter(|_| turn.quarters() % 2 == 1) {
                    Some((w, h)) => (width as f32 * w as f32 / h.max(1) as f32).ceil() as u32,
                    None => width,
                };
                let (picture, size) = shelf.draw(page, width)?;
                (picture, Some(points(size)))
            }
        };
        tone.light(&mut picture, comic);
        let picture = turn.picture(picture);
        Some((Arc::new(RenderImage::new(vec![Frame::new(picture)])), size))
    }
}

/// At the true size, a pixel of a scan is one of the screen.
pub fn points((w, h): (u32, u32)) -> Size {
    (w as f32 * 0.75, h as f32 * 0.75)
}

pub struct Document {
    /// Width and height of each page as it is turned, in points. In a comic, a guess until `sizes` says.
    pub pages: Vec<Size>,
    pub outline: Vec<Entry>,
    /// In the order of the pages.
    pub links: Vec<Link>,
    /// What is written on it here. None for a comic.
    pub draft: Option<Draft>,
    /// Why the form cannot be filled, if so.
    pub barred: Option<Barred>,
    /// A book, set on pages that are not in its file.
    pub book: bool,
    /// How the file was when it was read.
    pub stamp: Stamp,
    turn: Turn,
    path: PathBuf,
    asks: mpsc::Sender<Ask>,
    /// The page the reader is on.
    focus: Arc<AtomicUsize>,
    pub sizes: Option<Sizes>,
    source: Source,
}

impl Drop for Document {
    fn drop(&mut self) {
        // The threads let go of the comic a little later, and at the end of the program perhaps never.
        if let Source::Comic(comic) = &self.source {
            comic.close();
        }
    }
}

impl Document {
    /// Reads the file and starts its thread. Slow on big files: not for the thread of the window.
    pub fn open(path: &Path, password: Option<&str>, drawn: async_channel::Sender<Drawn>) -> Result<Self, OpenError> {
        let stamp = stamp(path);
        let book = epub::open(path).map_err(OpenError::Invalid)?;
        let a_book = book.is_some();
        let comic = match book {
            Some(_) => None,
            None => Comic::open(path).map_err(OpenError::Invalid)?,
        };
        let (source, pages, outline, links, (draft, barred)) = match comic {
            Some(comic) => {
                let comic = Arc::new(comic);
                // The other pages are taken to be as big as the first, until they are measured.
                let first = first_size(&comic).map_or((600.0, 900.0), points);
                let pages = vec![first; comic.count()];
                (Source::Comic(comic), pages, Vec::new(), Vec::new(), (None, None))
            }
            None => {
                let (bytes, parts) = match book {
                    Some(book) => (book.pdf, Some((book.outline, book.links))),
                    None => (
                        std::fs::read(path).map_err(|e| OpenError::Invalid(e.to_string()))?,
                        None,
                    ),
                };
                let bytes = Arc::new(bytes);
                let info = inspect(bytes.clone(), password)?;
                let pages: Vec<Size> = info
                    .pages
                    .iter()
                    .map(|p| (p.width.max(1.0), p.height.max(1.0)))
                    .collect();
                let config = RenderConfig {
                    password: password.map(Arc::from),
                    ..Default::default()
                };
                let sizes = Arc::new(pages.clone());
                let (outline, links, draft) = match parts {
                    // Notes would have to be written in the file, and the pages are not there.
                    Some((outline, links)) => (outline, links, (None, None)),
                    None => (
                        outline::flat(&info.outline, &info.pages),
                        links::read(&info),
                        Draft::open(&bytes, password, &info),
                    ),
                };
                let paper = Arc::new(Paper::new(bytes, draft.0.as_ref()));
                (Source::Pdf { paper, config, sizes }, pages, outline, links, draft)
            }
        };
        if pages.is_empty() {
            return Err(OpenError::Invalid("no pages".into()));
        }
        let (asks, inbox) = mpsc::channel::<Ask>();
        let focus = Arc::new(AtomicUsize::new(0));
        let (reader, from) = (focus.clone(), source.clone());
        std::thread::spawn(move || {
            let mut painter = None;
            let mut queue: Vec<Ask> = Vec::new();
            loop {
                if queue.is_empty() {
                    match inbox.recv_timeout(LONG_REST) {
                        Ok(ask) => queue.push(ask),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            painter = None;
                            match inbox.recv() {
                                Ok(ask) => queue.push(ask),
                                Err(_) => return,
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                let painter = painter.get_or_insert_with(|| Painter::new(from.clone()));
                queue.extend(inbox.try_iter());
                // Of a page asked for in many sizes, as while an edge is being dragged, only the last is wanted.
                let mut seen = HashSet::new();
                queue.reverse();
                queue.retain(|ask| seen.insert(ask.page));
                queue.reverse();
                // The nearest to the reader first.
                let here = reader.load(Ordering::Relaxed);
                queue.sort_by_key(|a| std::cmp::Reverse(a.page.abs_diff(here)));
                // The last one that need not be waited for.
                let Some(at) = queue.iter().rposition(|a| painter.ready(a.page)) else {
                    match inbox.recv_timeout(PAUSE) {
                        Ok(ask) => queue.push(ask),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                    continue;
                };
                let Ask { page, look } = queue.remove(at);
                let mut answer = Drawn {
                    page,
                    look,
                    picture: None,
                    failed: false,
                    size: None,
                };
                if page.abs_diff(here) <= near(look.0) {
                    match painter.draw(page, look, false) {
                        Some((picture, size)) => (answer.picture, answer.size) = (Some(picture), size),
                        None => answer.failed = true,
                    }
                }
                if drawn.send_blocking(answer).is_err() {
                    return;
                }
            }
        });
        let sizes = match &source {
            Source::Comic(comic) => {
                let (out, sizes) = async_channel::unbounded();
                let comic = comic.clone();
                std::thread::spawn(move || {
                    let count = comic.count();
                    measure(Shelf::new(comic), count, &out);
                });
                Some(sizes)
            }
            Source::Pdf { .. } => None,
        };
        Ok(Self {
            pages,
            outline,
            links,
            draft,
            barred,
            book: a_book,
            stamp,
            turn: Turn::default(),
            path: path.to_owned(),
            asks,
            focus,
            sizes,
            source,
        })
    }

    /// The form, if there is one to fill.
    pub fn form(&self) -> Option<&Draft> {
        self.draft.as_ref().filter(|draft| !draft.spots.is_empty())
    }

    pub fn notes(&self) -> &[Note] {
        self.draft.as_ref().map_or(&[], |draft| &draft.notes)
    }

    /// Writes in a field, and says which pages are to be drawn again.
    pub fn fill(&mut self, spot: usize, value: &FieldValue) -> Result<Vec<usize>, Refusal> {
        let (Some(draft), Source::Pdf { paper, .. }) = (&mut self.draft, &self.source) else {
            return Err(Refusal::Other);
        };
        let pages = draft.set(spot, value)?;
        paper.change(draft);
        Ok(pages)
    }

    /// Puts another draft in the place of the one there is, and gives that back.
    pub fn redraft(&mut self, other: Draft) -> Option<Draft> {
        let (Some(draft), Source::Pdf { paper, .. }) = (&mut self.draft, &self.source) else {
            return None;
        };
        paper.change(&other);
        Some(std::mem::replace(draft, other))
    }

    /// The text of some pages, for who can wait: not for the thread of the window.
    pub fn texts(&self, pages: Vec<usize>) -> impl FnOnce() -> HashMap<usize, Arc<PageText>> + Send + use<> {
        let source = self.source.clone();
        move || {
            let Source::Pdf { paper, config, .. } = source else {
                return HashMap::new();
            };
            let mut renderer = PageRenderer::new(paper.latest().1, config);
            pages
                .into_iter()
                .map(|page| (page, text(&mut renderer, page)))
                .collect()
        }
    }

    /// The document as it is now, to be written elsewhere. A comic is not.
    pub fn copy(&self) -> Option<Copy> {
        let Source::Pdf { paper, config, .. } = &self.source else {
            return None;
        };
        Some(Copy {
            draft: self.draft.clone(),
            paper: paper.clone(),
            password: config.password.clone(),
            pages: self.pages.len(),
            original: self.path.clone(),
            turn: self.turn,
        })
    }

    /// Whether who made the file allows it to be printed.
    pub fn printable(&self) -> bool {
        let rights = self.draft.as_ref().and_then(|draft| draft.cos.permissions());
        rights.is_none_or(|rights| rights.print())
    }

    /// The document as it is now, to be printed.
    pub fn press(&self) -> Press {
        Press {
            source: self.source.clone(),
            turn: self.turn,
        }
    }

    pub fn turn(&self) -> Turn {
        self.turn
    }

    pub fn set_turn(&mut self, turn: Turn) {
        let more = turn.without(self.turn);
        for size in &mut self.pages {
            *size = more.size(*size);
        }
        self.turn = turn;
    }

    /// Where a part of a page is seen, now that it is turned.
    pub fn seen(&self, page: usize, rect: [f32; 4]) -> [f32; 4] {
        let size = self.pages.get(page).copied().unwrap_or_default();
        self.turn.rect(rect, self.turn.size(size))
    }

    /// Where a point of a page is seen, now that it is turned.
    pub fn seen_point(&self, page: usize, [x, y]: [f32; 2]) -> [f32; 2] {
        let size = self.pages.get(page).copied().unwrap_or_default();
        self.turn.point((x, y), self.turn.size(size)).into()
    }

    /// The point of the page itself, as its text knows it, that is seen here.
    pub fn unseen(&self, page: usize, at: (f32, f32)) -> (f32, f32) {
        self.turn.back(at, self.pages.get(page).copied().unwrap_or_default())
    }

    /// Whether there may be text to find and select: never in a comic.
    pub fn has_text(&self) -> bool {
        matches!(self.source, Source::Pdf { .. })
    }

    /// Starts a second thread that reads the text of the pages, not to hold up the drawing.
    pub fn read_text(&self) -> Option<(mpsc::Sender<Want>, Texts)> {
        let Source::Pdf { paper, config, .. } = self.source.clone() else {
            return None;
        };
        let (wants, inbox) = mpsc::channel::<Want>();
        let (out, texts) = async_channel::unbounded();
        let count = self.pages.len();
        std::thread::spawn(move || read(&paper, config, count, &inbox, &out));
        Some((wants, texts))
    }

    /// Starts a thread for the pages in small, asked for with their look. It reads the file only when the first is.
    pub fn draw_thumbs(&self) -> (mpsc::Sender<Small>, Thumbs) {
        let (wants, inbox) = mpsc::channel::<Small>();
        let (out, thumbs) = async_channel::unbounded();
        let source = self.source.clone();
        std::thread::spawn(move || {
            let mut painter = None;
            let mut waiting: VecDeque<Small> = VecDeque::new();
            loop {
                if waiting.is_empty() {
                    match inbox.recv_timeout(REST) {
                        Ok(want) => waiting.push_back(want),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            painter = None;
                            match inbox.recv() {
                                Ok(want) => waiting.push_back(want),
                                Err(_) => return,
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                waiting.extend(inbox.try_iter());
                while waiting.len() > WAITING {
                    if let Some((page, (_, tone, ..))) = waiting.pop_front()
                        && out.send_blocking((page, tone, Thumb::Skipped)).is_err()
                    {
                        return;
                    }
                }
                let painter = painter.get_or_insert_with(|| Painter::new(source.clone()));
                let Some(at) = waiting.iter().position(|&(page, _)| painter.ready(page)) else {
                    match inbox.recv_timeout(PAUSE) {
                        Ok(want) => waiting.push_back(want),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                    continue;
                };
                let Some((page, look)) = waiting.remove(at) else {
                    continue;
                };
                let thumb = painter
                    .draw(page, look, true)
                    .map_or(Thumb::Failed, |(picture, _)| Thumb::Drawn(picture));
                if out.send_blocking((page, look.1, thumb)).is_err() {
                    return;
                }
            }
        });
        (wants, thumbs)
    }

    pub fn ask(&self, page: usize, look: Look) {
        // With the thread gone there is nobody to tell, and nothing to do.
        let _ = self.asks.send(Ask { page, look });
    }

    pub fn look_at(&self, page: usize) {
        self.focus.store(page, Ordering::Relaxed);
    }
}

/// The size of the first page, unless it takes long: then the reader should not wait for it.
fn first_size(comic: &Arc<Comic>) -> Option<(u32, u32)> {
    let mut shelf = Shelf::new(comic.clone());
    let start = Instant::now();
    while !shelf.ready(0) {
        if start.elapsed() > Duration::from_secs(1) {
            return None;
        }
        std::thread::sleep(PAUSE);
    }
    shelf.size(0)
}

/// Measures every page, telling the sizes in handfuls not to lay the pages out again for each.
fn measure(mut shelf: Shelf, count: usize, out: &async_channel::Sender<Vec<(usize, Size)>>) {
    let mut found = Vec::new();
    let mut told = Instant::now();
    let tell = |found: &mut Vec<_>| found.is_empty() || out.send_blocking(std::mem::take(found)).is_ok();
    for page in 0..count {
        if out.is_closed() {
            return;
        }
        while !shelf.ready(page) {
            if out.is_closed() || !tell(&mut found) {
                return;
            }
            std::thread::sleep(PAUSE);
        }
        if let Some(size) = shelf.size(page) {
            found.push((page, points(size)));
        }
        if told.elapsed() > Duration::from_millis(150) {
            if !tell(&mut found) {
                return;
            }
            told = Instant::now();
        }
    }
    tell(&mut found);
}

/// Pages wanted now come first; then, if all were wanted, the others in order.
fn read(
    paper: &Paper,
    config: RenderConfig,
    count: usize,
    inbox: &mpsc::Receiver<Want>,
    out: &async_channel::Sender<(usize, Arc<PageText>)>,
) {
    // Parsed only when the first page is wanted.
    let mut renderer = None;
    let mut sent = vec![false; count];
    let mut now: Vec<usize> = Vec::new();
    let mut sweep: Option<usize> = None;
    loop {
        if now.is_empty() && sweep.is_none() {
            match inbox.recv_timeout(REST) {
                Ok(want) => take(want, &mut now, &mut sweep),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    renderer = None;
                    match inbox.recv() {
                        Ok(want) => take(want, &mut now, &mut sweep),
                        Err(_) => return,
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        loop {
            match inbox.try_recv() {
                Ok(want) => take(want, &mut now, &mut sweep),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        // One wanted by name is read again even if it was before: whoever asks no longer has it whole.
        let (page, again) = match now.pop() {
            Some(page) => (page, true),
            None => match sweep {
                Some(next) if next < count => {
                    sweep = Some(next + 1);
                    (next, false)
                }
                _ => {
                    sweep = None;
                    continue;
                }
            },
        };
        match sent.get_mut(page) {
            Some(sent) if again || !*sent => *sent = true,
            _ => continue,
        }
        let renderer = renderer.get_or_insert_with(|| PageRenderer::new(paper.latest().1, config.clone()));
        if out.send_blocking((page, text(renderer, page))).is_err() {
            return;
        }
    }
}

pub fn text(renderer: &mut PageRenderer, page: usize) -> Arc<PageText> {
    let answer = renderer.render(RenderRequest {
        page,
        kind: RequestKind::Text,
        scale: 1.0,
        ..Default::default()
    });
    // A page that cannot be read counts as one without text.
    answer.text.unwrap_or_default()
}

fn take(want: Want, now: &mut Vec<usize>, sweep: &mut Option<usize>) {
    match want {
        Want::Page(page) => now.push(page),
        Want::All => *sweep = Some(0),
    }
}

pub fn draw(renderer: &mut PageRenderer, page: usize, scale: f32, preview: bool) -> Option<RgbaImage> {
    let out = renderer.render(RenderRequest {
        page,
        scale,
        preview,
        ..Default::default()
    });
    if out.error.is_some() {
        return None;
    }
    let mut bytes = out.rgba.to_vec();
    // GPUI wants blue before red.
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RgbaImage::from_raw(out.width, out.height, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
    }

    #[test]
    fn the_sample_opens_and_its_first_page_is_drawn() {
        let (tx, rx) = async_channel::unbounded();
        let doc = Document::open(&file("sample.pdf"), None, tx).expect("the sample opens");
        assert_eq!(doc.pages.len(), 3);
        doc.ask(0, (400, Tone::Paper, 0, Turn::default()));
        let drawn = rx.recv_blocking().expect("an answer");
        assert!(drawn.picture.is_some() && !drawn.failed);
    }

    #[test]
    fn the_text_of_every_page_is_read() {
        let doc = Document::open(&file("sample.pdf"), None, async_channel::unbounded().0).expect("the sample opens");
        let (wants, texts) = doc.read_text().expect("a PDF has text");
        wants.send(Want::All).expect("the thread is there");
        for expected in 0..3 {
            let (page, text) = texts.recv_blocking().expect("a text");
            assert_eq!(page, expected);
            assert_eq!(text.find("velina - page").len(), 1);
        }
        // Not again with all the others, but yes by its name.
        wants.send(Want::All).expect("the thread is there");
        wants.send(Want::Page(1)).expect("the thread is there");
        assert_eq!(texts.recv_blocking().expect("a text").0, 1);
    }

    #[test]
    fn a_comic_opens_and_its_pages_are_measured() {
        let home = tempfile::tempdir().expect("a folder");
        let (tx, rx) = async_channel::unbounded();
        let mut doc = Document::open(&crate::comic::tests::cbz(home.path()), None, tx).expect("it opens");
        assert!(!doc.has_text());
        assert_eq!(doc.pages, [(15.0, 22.5); 3]);
        let sizes = doc.sizes.take().expect("a comic is measured later");
        let mut all = Vec::new();
        while let Ok(some) = sizes.recv_blocking() {
            all.extend(some);
        }
        assert_eq!(all, [(0, (15.0, 22.5)), (1, (30.0, 22.5)), (2, (15.0, 22.5))]);
        doc.ask(1, (400, Tone::Night, 0, Turn::default()));
        let drawn = rx.recv_blocking().expect("an answer");
        assert!(drawn.picture.is_some() && drawn.size == Some((30.0, 22.5)));
    }

    #[test]
    fn what_is_written_in_a_form_is_drawn() {
        let (tx, rx) = async_channel::unbounded();
        let mut doc = Document::open(&file("form.pdf"), None, tx).expect("the form opens");
        let draw = |doc: &Document, edition| {
            doc.ask(0, (600, Tone::Paper, edition, Turn::default()));
            let drawn = rx.recv_blocking().expect("an answer");
            drawn
                .picture
                .expect("a picture")
                .as_bytes(0)
                .expect("one frame")
                .to_vec()
        };
        let empty = draw(&doc, 0);
        assert_eq!(doc.fill(0, &FieldValue::Text("Mario Rossi".into())), Ok(vec![0]));
        assert!(draw(&doc, 1) != empty);
    }

    #[test]
    fn a_turned_page_is_as_wide_as_asked() {
        let home = tempfile::tempdir().expect("a folder");
        for path in [file("sample.pdf"), crate::comic::tests::cbz(home.path())] {
            let (tx, rx) = async_channel::unbounded();
            let mut doc = Document::open(&path, None, tx).expect("it opens");
            let (w, h) = doc.pages[0];
            doc.set_turn(Turn::default().right());
            assert_eq!(doc.pages[0], (h, w));
            // Smaller than the pages of the comic, which are never made bigger than they are.
            doc.ask(0, (18, Tone::Paper, 0, doc.turn()));
            let picture = rx.recv_blocking().expect("an answer").picture.expect("a picture");
            let size = picture.size(0);
            assert!((size.width.0 - 18).abs() <= 1, "{size:?}");
            assert!(size.width.0 > size.height.0, "{size:?}");
        }
    }

    #[test]
    fn a_page_is_drawn_in_small() {
        let doc = Document::open(&file("sample.pdf"), None, async_channel::unbounded().0).expect("the sample opens");
        let (wants, thumbs) = doc.draw_thumbs();
        wants
            .send((2, (120, Tone::Sepia, 0, Turn::default())))
            .expect("the thread is there");
        assert!(matches!(thumbs.recv_blocking(), Ok((2, Tone::Sepia, Thumb::Drawn(_)))));
    }

    #[test]
    fn the_bookmarks_are_read() {
        let doc = Document::open(&file("sample.pdf"), None, async_channel::unbounded().0).expect("the sample opens");
        let found: Vec<_> = doc
            .outline
            .iter()
            .map(|e| (e.title.as_str(), e.depth, e.to.map(|t| t.0)))
            .collect();
        assert_eq!(
            found,
            [
                ("First chapter", 0, Some(0)),
                ("A section", 1, Some(1)),
                ("Second chapter", 0, Some(2))
            ]
        );
        assert!(doc.outline[0].parent);
        // Half way down the page.
        assert!(doc.outline[1].to.is_some_and(|(_, down)| (0.4..0.6).contains(&down)));
    }

    #[test]
    fn the_first_page_is_shown_of_what_can_be_opened() {
        let home = tempfile::tempdir().expect("a folder");
        let wide = |path: &Path| match cover(path, 200) {
            Cover::Drawn(picture) => Some(picture.size(0).width.0),
            _ => None,
        };
        assert!(wide(&file("sample.pdf")).is_some_and(|w| (w - 200).abs() <= 1));
        assert!(wide(&crate::comic::tests::cbz(home.path())).is_some());
        assert!(matches!(cover(&file("locked.pdf"), 200), Cover::Locked));
        assert!(matches!(cover(Path::new("/nowhere.pdf"), 200), Cover::None));
    }

    #[test]
    fn a_locked_file_wants_its_password() {
        let open = |password| Document::open(&file("locked.pdf"), password, async_channel::unbounded().0).err();
        assert!(matches!(open(None), Some(OpenError::NeedsPassword)));
        assert!(matches!(open(Some("wrong")), Some(OpenError::WrongPassword)));
        assert!(open(Some("velina prova")).is_none());
    }
}
