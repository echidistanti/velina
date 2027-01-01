//! Comics: archives of pictures, ZIP (CBZ) or RAR (CBR). Only the list of what is inside is read when one opens; a
//! page is unpacked when it is wanted.

use fast_image_resize::images::Image;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder as _, ImageReader, RgbaImage};
use rar_rs::{ArchiveReader, CancelToken, ExtractErrorPolicy, ExtractOptions};
use std::cmp::Ordering;
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as Order};
use std::time::Duration;
use zip::ZipArchive;

/// Taller than this no picture is made: some graphics cards take no bigger one. Strips for the phone get there.
pub const TALLEST: f32 = 8000.0;
/// Enough of a file to find the size of the picture in it, nearly always.
const START: u64 = 64 * 1024;
/// A picture bigger than this, unpacked, is not one.
const BIGGEST: u64 = 512 * 1024 * 1024;
/// Nor is it a comic if there is more than this to unpack: it goes where temporary files are, often in memory.
const HEAVIEST: u64 = 4 * 1024 * 1024 * 1024;

/// The kinds of picture that count as pages. One that cannot be drawn is still shown, as a page with a warning, not
/// to have pages missing in silence.
const PICTURES: [&str; 12] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "webp", "gif", "bmp", "tif", "tiff", "avif", "jxl",
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Zip,
    Rar,
}

pub struct Comic {
    path: PathBuf,
    kind: Kind,
    /// Where each page is in the archive.
    pages: Vec<usize>,
    unpacked: Option<Unpacked>,
}

/// In a solid RAR every page needs the ones before it, so it is unpacked once, all of it, while one reads.
struct Unpacked {
    folder: PathBuf,
    /// The name of each page under the folder.
    names: Vec<String>,
    stop: CancelToken,
    done: Arc<AtomicBool>,
}

/// None if the file is not an archive at all. The names tell nothing: many a .cbr is a ZIP.
fn kind(path: &Path) -> io::Result<Option<Kind>> {
    let mut start = Vec::new();
    File::open(path)?.take(8).read_to_end(&mut start)?;
    Ok(if start.starts_with(b"PK\x03\x04") {
        Some(Kind::Zip)
    } else if start.starts_with(b"Rar!\x1a\x07") {
        Some(Kind::Rar)
    } else {
        None
    })
}

fn is_page(name: &str) -> bool {
    let name = name.replace('\\', "/");
    let file = name.rsplit('/').next().unwrap_or_default();
    let Some((_, extension)) = file.rsplit_once('.') else {
        return false;
    };
    // What macOS leaves in the archives it makes.
    !file.starts_with('.')
        && !name.split('/').any(|part| part == "__MACOSX")
        && PICTURES.contains(&extension.to_ascii_lowercase().as_str())
}

/// Page 2 before page 10, whatever the case of the letters.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let digits = |from: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut out = String::new();
                    while let Some(d) = from.next_if(char::is_ascii_digit) {
                        out.push(d);
                    }
                    out.trim_start_matches('0').to_owned()
                };
                let (x, y) = (digits(&mut a), digits(&mut b));
                let order = x.len().cmp(&y.len()).then(x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

impl Comic {
    /// None if the file is not an archive, and so may be a PDF.
    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        catch_unwind(|| Self::list(path)).unwrap_or_else(|_| Err("the archive cannot be read".into()))
    }

    fn list(path: &Path) -> Result<Option<Self>, String> {
        let words = |e: &dyn std::fmt::Display| e.to_string();
        let Some(kind) = kind(path).map_err(|e| words(&e))? else {
            return Ok(None);
        };
        let mut solid = false;
        let all: Vec<String> = match kind {
            Kind::Zip => {
                let zip = zip(path).map_err(|e| words(&e))?;
                zip.file_names_raw()
                    .map(|name| String::from_utf8_lossy(name).into_owned())
                    .collect()
            }
            Kind::Rar => {
                let reader = ArchiveReader::open(path).map_err(|e| words(&e))?;
                solid = reader.is_solid();
                reader.entries().map(|e| e.metadata().name().to_owned()).collect()
            }
        };
        // Books and office documents are ZIP archives with pictures too, but not comics.
        if all
            .iter()
            .any(|n| n == "META-INF/container.xml" || n == "[Content_Types].xml")
        {
            return Err("not a comic".into());
        }
        let mut pages: Vec<usize> = (0..all.len()).filter(|&ix| is_page(&all[ix])).collect();
        pages.sort_by(|&a, &b| natural(&all[a], &all[b]));
        if pages.is_empty() {
            return Err("no pictures inside".into());
        }
        let unpacked = if solid {
            let names = pages.iter().map(|&ix| all[ix].replace('\\', "/")).collect();
            Some(Unpacked::start(path.to_owned(), &pages, names).map_err(|e| words(&e))?)
        } else {
            None
        };
        Ok(Some(Self {
            path: path.to_owned(),
            kind,
            pages,
            unpacked,
        }))
    }

    pub fn count(&self) -> usize {
        self.pages.len()
    }

    /// Deletes what was unpacked.
    pub fn close(&self) {
        if let Some(unpacked) = &self.unpacked {
            unpacked.clear();
        }
    }
}

impl Unpacked {
    fn start(path: PathBuf, pages: &[usize], names: Vec<String>) -> io::Result<Self> {
        // Not deleted by itself: `clear` does it, once the thread is still.
        let folder = tempfile::Builder::new().prefix("velina-").tempdir()?.keep();
        let mut wanted = pages.to_vec();
        // In the order they are packed, so that one pass is enough.
        wanted.sort_unstable();
        let (stop, done) = (CancelToken::new(), Arc::new(AtomicBool::new(false)));
        let options = ExtractOptions::new()
            .max_unpacked_bytes(Some(BIGGEST))
            .max_total_unpacked_bytes(Some(HEAVIEST))
            .error_policy(ExtractErrorPolicy::Collect)
            .with_cancel(stop.clone());
        let (into, over) = (folder.clone(), done.clone());
        std::thread::spawn(move || {
            let unpack = || {
                let mut reader = ArchiveReader::open(&path)?;
                let all: Vec<_> = reader.entries().map(|e| e.id()).collect();
                let ids: Vec<_> = wanted.iter().filter_map(|&ix| all.get(ix).copied()).collect();
                reader.extract_ids_with(&ids, &into, options)
            };
            // The pages left out are looked for in the archive itself, and there they fail one by one.
            match catch_unwind(AssertUnwindSafe(unpack)) {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => eprintln!("Velina: unpacking stopped: {e}"),
                Err(_) => eprintln!("Velina: unpacking broke"),
            }
            over.store(true, Order::Release);
        });
        Ok(Self {
            folder,
            names,
            stop,
            done,
        })
    }

    fn file(&self, page: usize) -> Option<PathBuf> {
        let file = self.folder.join(self.names.get(page)?);
        file.is_file().then_some(file)
    }

    fn clear(&self) {
        self.stop.cancel();
        // It stops within the page it is on.
        for _ in 0..50 {
            if self.done.load(Order::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // What cannot be deleted, the system clears with its other temporary files.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        self.clear();
    }
}

fn zip(path: &Path) -> zip::result::ZipResult<ZipArchive<BufReader<File>>> {
    ZipArchive::new(BufReader::new(File::open(path)?))
}

/// Takes only the start of what is written to it, and then stops who writes.
struct Start(Vec<u8>, u64);

impl Write for Start {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() as u64 >= self.1 {
            return Err(io::Error::other("enough"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The archive as one thread reads it, opened when first needed.
pub struct Shelf {
    comic: Arc<Comic>,
    zip: Option<ZipArchive<BufReader<File>>>,
    rar: Option<ArchiveReader>,
}

impl Shelf {
    pub fn new(comic: Arc<Comic>) -> Self {
        Self {
            comic,
            zip: None,
            rar: None,
        }
    }

    /// Whether a page can be read without waiting for others to be unpacked.
    pub fn ready(&self, page: usize) -> bool {
        self.comic
            .unpacked
            .as_ref()
            .is_none_or(|u| u.file(page).is_some() || u.done.load(Order::Acquire))
    }

    /// What is in a comic comes from anywhere, and what unpacks and draws it may break on it. Then only that page is
    /// lost, and not the thread with all the others.
    fn guarded<T>(&mut self, work: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        catch_unwind(AssertUnwindSafe(|| work(self))).unwrap_or_else(|_| {
            // Whatever state they were left in.
            (self.zip, self.rar) = (None, None);
            None
        })
    }

    /// The bytes of a page, or only the first ones.
    fn read(&mut self, page: usize, most: Option<u64>) -> Option<Vec<u8>> {
        let most_or_all = most.unwrap_or(BIGGEST);
        let mut out = Vec::new();
        if let Some(file) = self.comic.unpacked.as_ref().and_then(|u| u.file(page)) {
            File::open(file).ok()?.take(most_or_all).read_to_end(&mut out).ok()?;
            return Some(out);
        }
        let ix = *self.comic.pages.get(page)?;
        match self.comic.kind {
            Kind::Zip => {
                if self.zip.is_none() {
                    self.zip = zip(&self.comic.path).ok();
                }
                let file = self.zip.as_mut()?.by_index(ix).ok()?;
                file.take(most_or_all).read_to_end(&mut out).ok()?;
                Some(out)
            }
            Kind::Rar => {
                if self.rar.is_none() {
                    self.rar = ArchiveReader::open(&self.comic.path).ok();
                }
                let rar = self.rar.as_mut()?;
                let id = rar.entries().nth(ix)?.id();
                let mut start = Start(out, most_or_all);
                match rar.copy_entry_to(id, &mut start) {
                    Ok(_) => Some(start.0),
                    // Stopped by us, with what was asked for.
                    Err(_) if most.is_some_and(|most| start.0.len() as u64 >= most) => Some(start.0),
                    Err(_) => None,
                }
            }
        }
    }

    /// The width and height of a page, in pixels.
    pub fn size(&mut self, page: usize) -> Option<(u32, u32)> {
        self.guarded(|shelf| size(&shelf.read(page, Some(START))?).or_else(|| size(&shelf.read(page, None)?)))
    }

    /// A page no wider than asked, in blue, green, red and alpha as GPUI wants, and its true size.
    pub fn draw(&mut self, page: usize, width: u32) -> Option<(RgbaImage, (u32, u32))> {
        self.guarded(|shelf| draw(&shelf.read(page, None)?, width))
    }

    pub fn plate(&mut self, page: usize) -> Option<Plate> {
        self.guarded(|shelf| plate(shelf.read(page, None)?))
    }
}

/// A page as a printer takes it.
pub struct Plate {
    pub jpeg: Vec<u8>,
    pub size: (u32, u32),
    pub grey: bool,
}

/// The picture as it is, if it is a JPEG any printer can take; or made into one.
fn plate(bytes: Vec<u8>) -> Option<Plate> {
    let upright = decoder(&bytes)?.1 == Orientation::NoTransforms;
    if let Some((size, parts @ (1 | 3))) = jpeg(&bytes).filter(|_| upright) {
        return Some(Plate {
            jpeg: bytes,
            size,
            grey: parts == 1,
        });
    }
    let (picture, _) = draw(&bytes, u32::MAX)?;
    let (w, h) = picture.dimensions();
    let pixels = picture.as_chunks::<4>().0;
    let colours: Vec<u8> = pixels.iter().flat_map(|&[b, g, r, _]| [r, g, b]).collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 95)
        .write_image(&colours, w, h, ExtendedColorType::Rgb8)
        .ok()?;
    Some(Plate {
        jpeg,
        size: (w, h),
        grey: false,
    })
}

/// The size of a JPEG and how many colours it is made of, if it is of the common kinds.
fn jpeg(bytes: &[u8]) -> Option<((u32, u32), u8)> {
    let two = |at: usize| Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
    if two(0)? != 0xffd8 {
        return None;
    }
    let mut at = 2;
    loop {
        match two(at)? {
            // Filling between one part and the next.
            0xffff => at += 1,
            0xffc0..=0xffc2 => {
                let (h, w) = (two(at + 5)?, two(at + 7)?);
                let usual = *bytes.get(at + 4)? == 8 && w > 0 && h > 0;
                return usual.then_some(((w.into(), h.into()), *bytes.get(at + 9)?));
            }
            // Of another kind, or with its size nowhere to be found.
            0xffc3 | 0xffc5..=0xffc7 | 0xffc9..=0xffcb | 0xffcd..=0xffcf | 0xffd9 | 0xffda => return None,
            0xff01 | 0xffd0..=0xffd7 => at += 2,
            0xff02.. => at += 2 + usize::from(two(at + 2)?),
            _ => return None,
        }
    }
}

/// Upright, whichever way the camera was held.
fn decoder(bytes: &[u8]) -> Option<(impl ImageDecoder + '_, Orientation)> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Some((decoder, turn))
}

fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (decoder, turn) = decoder(bytes)?;
    let (w, h) = decoder.dimensions();
    let lying = matches!(
        turn,
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    );
    let (w, h) = if lying { (h, w) } else { (w, h) };
    (w > 0 && h > 0).then_some((w, h))
}

pub fn draw(bytes: &[u8], width: u32) -> Option<(RgbaImage, (u32, u32))> {
    let (decoder, turn) = decoder(bytes)?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turn);
    let clear = picture.color().has_alpha();
    let picture = picture.into_rgba8();
    let (w, h) = picture.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // Never made bigger here: the graphics card does that as well.
    let scale = (width.max(1) as f32 / w as f32).min(TALLEST / h as f32).min(1.0);
    let mut out = if scale < 1.0 {
        let to = |side: u32| ((side as f32 * scale).round() as u32).max(1);
        let from = Image::from_vec_u8(w, h, picture.into_raw(), PixelType::U8x4).ok()?;
        let mut small = Image::new(to(w), to(h), PixelType::U8x4);
        let how = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom))
            .use_alpha(clear);
        Resizer::new().resize(&from, &mut small, &how).ok()?;
        RgbaImage::from_raw(small.width(), small.height(), small.into_vec())?
    } else {
        picture
    };
    for pixel in out.as_chunks_mut::<4>().0 {
        if clear {
            // On white paper.
            let alpha = u16::from(pixel[3]);
            for ink in &mut pixel[..3] {
                *ink = ((u16::from(*ink) * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
            pixel[3] = 255;
        }
        pixel.swap(0, 2);
    }
    Some((out, (w, h)))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rar_rs::{ArchiveWriter, SolidMode, WriterOptions};
    use zip::write::SimpleFileOptions;

    fn png(w: u32, h: u32, red: u8) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        RgbaImage::from_pixel(w, h, image::Rgba([red, 0, 0, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("a picture");
        out.into_inner()
    }

    #[test]
    fn a_jpeg_is_printed_as_it_is_and_the_rest_becomes_one() {
        let mut bytes = Vec::new();
        JpegEncoder::new(&mut bytes)
            .write_image(&[90; 12 * 7], 12, 7, ExtendedColorType::L8)
            .expect("a picture");
        let same = plate(bytes.clone()).expect("a page");
        assert_eq!((same.size, same.grey, same.jpeg == bytes), ((12, 7), true, true));
        let made = plate(png(20, 30, 200)).expect("a page");
        assert_eq!((made.size, made.grey), ((20, 30), false));
        assert_eq!(jpeg(&made.jpeg), Some(((20, 30), 3)));
        // Cut short, it is nothing.
        assert_eq!(jpeg(&bytes[..10]), None);
    }

    /// Page 2 is a double one. Packed out of order, with things that are not pages.
    fn files() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("Comic/page10.png", png(20, 30, 10)),
            ("Comic/page2.PNG", png(40, 30, 2)),
            ("Comic/page1.png", png(20, 30, 1)),
            ("Comic/info.txt", b"nothing to see".to_vec()),
            ("__MACOSX/Comic/._page1.png", b"no".to_vec()),
        ]
    }

    pub fn cbz(folder: &Path) -> PathBuf {
        // Named as the other kind, as it happens.
        let path = folder.join("comic.cbr");
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("a file"));
        for (name, bytes) in files() {
            zip.start_file(name, SimpleFileOptions::default()).expect("an entry");
            zip.write_all(&bytes).expect("written");
        }
        zip.finish().expect("closed");
        path
    }

    fn cbr(folder: &Path, solid: SolidMode) -> PathBuf {
        let path = folder.join("comic.rar");
        let mut rar = ArchiveWriter::create_with(&path, WriterOptions::new().solid_mode(solid)).expect("a file");
        for (name, bytes) in files() {
            rar.add_bytes(name, &bytes).expect("an entry");
        }
        rar.finish().expect("closed");
        path
    }

    fn check(path: &Path) {
        let comic = Arc::new(Comic::open(path).expect("read").expect("an archive"));
        assert_eq!(comic.count(), 3);
        let mut shelf = Shelf::new(comic);
        for (page, size, red) in [(0, (20, 30), 1), (1, (40, 30), 2), (2, (20, 30), 10)] {
            while !shelf.ready(page) {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(shelf.size(page), Some(size));
            let (picture, whole) = shelf.draw(page, 10).expect("drawn");
            assert_eq!((picture.width(), whole), (10, size));
            // Blue comes first.
            assert_eq!(picture.get_pixel(5, 5).0, [0, 0, red, 255]);
        }
    }

    #[test]
    fn a_zip_opens_whatever_its_name() {
        let home = tempfile::tempdir().expect("a folder");
        check(&cbz(home.path()));
    }

    #[test]
    fn a_rar_opens() {
        let home = tempfile::tempdir().expect("a folder");
        check(&cbr(home.path(), SolidMode::Disabled));
    }

    #[test]
    fn a_solid_rar_opens_and_leaves_nothing_behind() {
        let home = tempfile::tempdir().expect("a folder");
        let path = cbr(home.path(), SolidMode::Continuous);
        check(&path);
        let comic = Comic::open(&path).expect("read").expect("an archive");
        let folder = comic.unpacked.as_ref().expect("unpacked").folder.clone();
        assert!(folder.exists());
        drop(comic);
        assert!(!folder.exists());
    }

    #[test]
    fn one_broken_page_does_not_take_the_others() {
        let home = tempfile::tempdir().expect("a folder");
        let mut shelf = Shelf::new(Arc::new(
            Comic::open(&cbz(home.path())).expect("read").expect("an archive"),
        ));
        assert!(shelf.draw(0, 10).is_some());
        assert_eq!(shelf.guarded(|_| -> Option<()> { panic!("on purpose") }), None);
        assert!(shelf.draw(1, 10).is_some());
    }

    #[test]
    fn a_pdf_is_not_a_comic_and_an_archive_without_pictures_is_an_error() {
        let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sample.pdf");
        assert!(matches!(Comic::open(&pdf), Ok(None)));
        let home = tempfile::tempdir().expect("a folder");
        let path = home.path().join("empty.cbz");
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("a file"));
        zip.start_file("a.txt", SimpleFileOptions::default()).expect("an entry");
        zip.finish().expect("closed");
        assert!(Comic::open(&path).is_err());
    }

    #[test]
    fn pages_are_in_the_order_of_a_reader() {
        let mut names = ["p10.jpg", "P2.jpg", "p1.jpg", "p002b.jpg", "cover.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["cover.jpg", "p1.jpg", "P2.jpg", "p002b.jpg", "p10.jpg"]);
    }

    #[test]
    fn a_very_long_strip_is_made_shorter() {
        let (picture, whole) = draw(&png(100, 10000, 9), 100).expect("drawn");
        assert_eq!(whole, (100, 10000));
        assert_eq!((picture.width(), picture.height()), (80, 8000));
    }
}
