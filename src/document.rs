//! An open PDF: the sizes of its pages, and a thread of its own that draws them.

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use pdfcraft_render::{OpenError, PageRenderer, RenderConfig, RenderRequest, inspect};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// Pages farther than this from the one on screen are not drawn, and their pictures are let go.
pub const NEAR: usize = 6;

/// A page asked for, so many pixels wide.
struct Ask {
    page: usize,
    width: u32,
}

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
    asks: mpsc::Sender<Ask>,
    /// The page the reader is on.
    focus: Arc<AtomicUsize>,
}

impl Document {
    /// Reads the file and starts its thread. Slow on big files: not for the thread of the window.
    pub fn open(path: &Path, drawn: async_channel::Sender<Drawn>) -> Result<Self, OpenError> {
        let bytes = Arc::new(std::fs::read(path).map_err(|e| OpenError::Invalid(e.to_string()))?);
        let info = inspect(bytes.clone(), None)?;
        let pages: Vec<(f32, f32)> = info
            .pages
            .iter()
            .map(|p| (p.width.max(1.0), p.height.max(1.0)))
            .collect();
        if pages.is_empty() {
            return Err(OpenError::Invalid("no pages".into()));
        }
        let (asks, inbox) = mpsc::channel::<Ask>();
        let focus = Arc::new(AtomicUsize::new(0));
        let (sizes, near) = (pages.clone(), focus.clone());
        std::thread::spawn(move || {
            let mut renderer = PageRenderer::new(bytes, RenderConfig::default().on_screen());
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
                let here = near.load(Ordering::Relaxed);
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
                if page.abs_diff(here) <= NEAR {
                    let scale = width as f32 / sizes.get(page).map_or(1.0, |s| s.0);
                    answer.picture = draw(&mut renderer, page, scale);
                    answer.failed = answer.picture.is_none();
                }
                if drawn.send_blocking(answer).is_err() {
                    return;
                }
            }
        });
        Ok(Self { pages, asks, focus })
    }

    pub fn ask(&self, page: usize, width: u32) {
        // With the thread gone there is nobody to tell, and nothing to do.
        let _ = self.asks.send(Ask { page, width });
    }

    pub fn look_at(&self, page: usize) {
        self.focus.store(page, Ordering::Relaxed);
    }
}

fn draw(renderer: &mut PageRenderer, page: usize, scale: f32) -> Option<Arc<RenderImage>> {
    let out = renderer.render(RenderRequest {
        page,
        scale,
        ..Default::default()
    });
    if out.error.is_some() {
        return None;
    }
    let mut bytes = out.rgba.to_vec();
    // GPUI wants blue before red.
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let picture = RgbaImage::from_raw(out.width, out.height, bytes)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_opens_and_its_first_page_is_drawn() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sample.pdf");
        let (tx, rx) = async_channel::unbounded();
        let doc = Document::open(&path, tx).ok().expect("the sample opens");
        assert_eq!(doc.pages.len(), 3);
        doc.ask(0, 400);
        let drawn = rx.recv_blocking().expect("an answer");
        assert!(drawn.picture.is_some() && !drawn.failed);
    }
}
