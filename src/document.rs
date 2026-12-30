//! An open PDF: the sizes of its pages, and a thread of its own that draws them.

use crate::outline::{self, Entry};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use pdfcraft_render::{OpenError, PageRenderer, PageText, RenderConfig, RenderRequest, RequestKind, inspect};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// A picture is never asked wider than this: beyond, it is stretched.
pub const WIDEST: u32 = 4000;

/// Pages farther than this from the one on screen are not drawn, and their pictures are let go. Fewer when the
/// pictures are big, not to fill the memory.
pub fn near(width: u32) -> usize {
    if width > 2500 { 2 } else { 6 }
}

/// A page asked for, so many pixels wide.
struct Ask {
    page: usize,
    width: u32,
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

pub type Thumbs = async_channel::Receiver<(usize, Thumb)>;

/// More small pages than this are never in view at once.
const WAITING: usize = 24;

/// What comes back: no picture if the page was scrolled away, or could not be drawn.
pub struct Drawn {
    pub page: usize,
    pub width: u32,
    pub picture: Option<Arc<RenderImage>>,
    pub failed: bool,
}

pub struct Document {
    /// Width and height of each page, in points.
    pub pages: Vec<(f32, f32)>,
    pub outline: Vec<Entry>,
    asks: mpsc::Sender<Ask>,
    /// The page the reader is on.
    focus: Arc<AtomicUsize>,
    bytes: Arc<Vec<u8>>,
    config: RenderConfig,
}

impl Document {
    /// Reads the file and starts its thread. Slow on big files: not for the thread of the window.
    pub fn open(path: &Path, password: Option<&str>, drawn: async_channel::Sender<Drawn>) -> Result<Self, OpenError> {
        let bytes = Arc::new(std::fs::read(path).map_err(|e| OpenError::Invalid(e.to_string()))?);
        let info = inspect(bytes.clone(), password)?;
        let pages: Vec<(f32, f32)> = info
            .pages
            .iter()
            .map(|p| (p.width.max(1.0), p.height.max(1.0)))
            .collect();
        let outline = outline::flat(&info.outline, &info.pages);
        if pages.is_empty() {
            return Err(OpenError::Invalid("no pages".into()));
        }
        let (asks, inbox) = mpsc::channel::<Ask>();
        let focus = Arc::new(AtomicUsize::new(0));
        let (sizes, reader) = (pages.clone(), focus.clone());
        let config = RenderConfig {
            password: password.map(Arc::from),
            ..Default::default()
        };
        let (drawing, settings) = (bytes.clone(), config.clone());
        std::thread::spawn(move || {
            let mut renderer = PageRenderer::new(drawing, settings.on_screen());
            let mut queue: Vec<Ask> = Vec::new();
            loop {
                if queue.is_empty() {
                    match inbox.recv() {
                        Ok(ask) => queue.push(ask),
                        Err(_) => return,
                    }
                }
                queue.extend(inbox.try_iter());
                // The nearest to the reader first.
                let here = reader.load(Ordering::Relaxed);
                queue.sort_by_key(|a| std::cmp::Reverse(a.page.abs_diff(here)));
                let Some(Ask { page, width }) = queue.pop() else {
                    continue;
                };
                let mut answer = Drawn {
                    page,
                    width,
                    picture: None,
                    failed: false,
                };
                if page.abs_diff(here) <= near(width) {
                    let scale = width as f32 / sizes.get(page).map_or(1.0, |s| s.0);
                    answer.picture = draw(&mut renderer, page, scale, false);
                    answer.failed = answer.picture.is_none();
                }
                if drawn.send_blocking(answer).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            pages,
            outline,
            asks,
            focus,
            bytes,
            config,
        })
    }

    /// Starts a second thread that reads the text of the pages, not to hold up the drawing.
    pub fn read_text(&self) -> (mpsc::Sender<Want>, Texts) {
        let (wants, inbox) = mpsc::channel::<Want>();
        let (out, texts) = async_channel::unbounded();
        let (bytes, config, count) = (self.bytes.clone(), self.config.clone(), self.pages.len());
        std::thread::spawn(move || read(bytes, config, count, &inbox, &out));
        (wants, texts)
    }

    /// Starts a thread for the pages in small, asked for with their scale. It reads the file only when the first is.
    pub fn draw_thumbs(&self) -> (mpsc::Sender<(usize, f32)>, Thumbs) {
        let (wants, inbox) = mpsc::channel::<(usize, f32)>();
        let (out, thumbs) = async_channel::unbounded();
        let (bytes, config) = (self.bytes.clone(), self.config.clone());
        std::thread::spawn(move || {
            let mut renderer = None;
            let mut waiting: VecDeque<(usize, f32)> = VecDeque::new();
            loop {
                if waiting.is_empty() {
                    match inbox.recv() {
                        Ok(want) => waiting.push_back(want),
                        Err(_) => return,
                    }
                }
                waiting.extend(inbox.try_iter());
                while waiting.len() > WAITING {
                    if let Some((page, _)) = waiting.pop_front()
                        && out.send_blocking((page, Thumb::Skipped)).is_err()
                    {
                        return;
                    }
                }
                let Some((page, scale)) = waiting.pop_front() else {
                    continue;
                };
                let renderer =
                    renderer.get_or_insert_with(|| PageRenderer::new(bytes.clone(), config.clone().on_screen()));
                let thumb = draw(renderer, page, scale, true).map_or(Thumb::Failed, Thumb::Drawn);
                if out.send_blocking((page, thumb)).is_err() {
                    return;
                }
            }
        });
        (wants, thumbs)
    }

    pub fn ask(&self, page: usize, width: u32) {
        // With the thread gone there is nobody to tell, and nothing to do.
        let _ = self.asks.send(Ask { page, width });
    }

    pub fn look_at(&self, page: usize) {
        self.focus.store(page, Ordering::Relaxed);
    }
}

/// Pages wanted now come first; then, if all were wanted, the others in order.
fn read(
    bytes: Arc<Vec<u8>>,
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
            match inbox.recv() {
                Ok(want) => take(want, &mut now, &mut sweep),
                Err(_) => return,
            }
        }
        loop {
            match inbox.try_recv() {
                Ok(want) => take(want, &mut now, &mut sweep),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        let page = match now.pop() {
            Some(page) => page,
            None => match sweep {
                Some(next) if next < count => {
                    sweep = Some(next + 1);
                    next
                }
                _ => {
                    sweep = None;
                    continue;
                }
            },
        };
        if sent.get(page) != Some(&false) {
            continue;
        }
        sent[page] = true;
        let renderer = renderer.get_or_insert_with(|| PageRenderer::new(bytes.clone(), config.clone()));
        let answer = renderer.render(RenderRequest {
            page,
            kind: RequestKind::Text,
            scale: 1.0,
            ..Default::default()
        });
        // A page that cannot be read counts as one without text.
        if out.send_blocking((page, answer.text.unwrap_or_default())).is_err() {
            return;
        }
    }
}

fn take(want: Want, now: &mut Vec<usize>, sweep: &mut Option<usize>) {
    match want {
        Want::Page(page) => now.push(page),
        Want::All => *sweep = Some(0),
    }
}

fn draw(renderer: &mut PageRenderer, page: usize, scale: f32, preview: bool) -> Option<Arc<RenderImage>> {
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
    let picture = RgbaImage::from_raw(out.width, out.height, bytes)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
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
        doc.ask(0, 400);
        let drawn = rx.recv_blocking().expect("an answer");
        assert!(drawn.picture.is_some() && !drawn.failed);
    }

    #[test]
    fn the_text_of_every_page_is_read() {
        let doc = Document::open(&file("sample.pdf"), None, async_channel::unbounded().0).expect("the sample opens");
        let (wants, texts) = doc.read_text();
        wants.send(Want::All).expect("the thread is there");
        for expected in 0..3 {
            let (page, text) = texts.recv_blocking().expect("a text");
            assert_eq!(page, expected);
            assert_eq!(text.find("velina - page").len(), 1);
        }
    }

    #[test]
    fn a_page_is_drawn_in_small() {
        let doc = Document::open(&file("sample.pdf"), None, async_channel::unbounded().0).expect("the sample opens");
        let (wants, thumbs) = doc.draw_thumbs();
        wants.send((2, 0.2)).expect("the thread is there");
        assert!(matches!(thumbs.recv_blocking(), Ok((2, Thumb::Drawn(_)))));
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
    fn a_locked_file_wants_its_password() {
        let open = |password| Document::open(&file("locked.pdf"), password, async_channel::unbounded().0).err();
        assert!(matches!(open(None), Some(OpenError::NeedsPassword)));
        assert!(matches!(open(Some("wrong")), Some(OpenError::WrongPassword)));
        assert!(open(Some("velina prova")).is_none());
    }
}
