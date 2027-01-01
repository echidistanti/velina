//! The drawings of a book, in SVG: made into a picture with what draws the icons of the window.

use super::{Zip, bytes, is, parse, place};
use crate::notes::Picture;
use pdfcraft_fonts::INTER_REGULAR;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::fontdb::{Database, Family, Query};
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree};
use roxmltree::Node;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// As many points to a side at most, and as many to each of its own.
// shortcut: it is no longer a drawing, and much enlarged its points are seen; to avoid it, write its lines in the PDF.
const SHARP: (f32, f32) = (1600.0, 4.0);
const SVG: &str = "http://www.w3.org/2000/svg";

/// The typefaces of the system, looked for only if there are words in a drawing.
#[derive(Default)]
pub struct Drawings {
    faces: Option<Arc<Database>>,
}

impl Drawings {
    /// A drawing written in the file `from`, and its size in points.
    pub fn draw(&mut self, zip: &mut Zip, from: &str, words: &str) -> Option<(Picture, (f64, f64))> {
        let faces = if words.contains("text") {
            self.faces.get_or_insert_with(|| Arc::new(faces())).clone()
        } else {
            Arc::default()
        };
        // Only what is in the book: left to itself it would open the files of the computer.
        let pictures = pictures(zip, from, words);
        let options = Options {
            fontdb: faces,
            image_href_resolver: ImageHrefResolver {
                resolve_data: ImageHrefResolver::default_data_resolver(),
                resolve_string: Box::new(move |address, _| pictures.get(address).cloned()),
            },
            ..Default::default()
        };
        let drawn = || {
            let tree = Tree::from_str(words, &options).ok()?;
            let size = tree.size();
            let scale = SHARP.1.min(SHARP.0 / size.width().max(size.height()));
            let side = |side: f32| (side * scale).ceil().max(1.0) as u32;
            let mut map = Pixmap::new(side(size.width()), side(size.height()))?;
            resvg::render(&tree, Transform::from_scale(scale, scale), &mut map.as_mut());
            let dots = map.pixels().iter().map(|dot| dot.demultiply());
            let dots = dots.flat_map(|dot| [dot.red(), dot.green(), dot.blue(), dot.alpha()]);
            let all = image::RgbaImage::from_raw(map.width(), map.height(), dots.collect())?;
            let points = (f64::from(size.width()) * 0.75, f64::from(size.height()) * 0.75);
            Some((Picture::drawn(&all), points))
        };
        // One that breaks what draws it takes only itself.
        catch_unwind(AssertUnwindSafe(drawn)).ok()?
    }
}

fn faces() -> Database {
    const ALL: [Family; 5] = [
        Family::Serif,
        Family::SansSerif,
        Family::Monospace,
        Family::Cursive,
        Family::Fantasy,
    ];
    let mut out = Database::new();
    out.load_system_fonts();
    out.load_font_data(INTER_REGULAR.to_vec());
    let missing = ALL.map(|family| {
        let families = &[family];
        let asked = Query {
            families,
            ..Default::default()
        };
        out.query(&asked).is_none()
    });
    // Where the system has none of that kind, better another than no words at all.
    let inter = out
        .faces()
        .last()
        .map(|face| face.families[0].0.clone())
        .unwrap_or_default();
    let set = [
        Database::set_serif_family::<String>,
        Database::set_sans_serif_family,
        Database::set_monospace_family,
        Database::set_cursive_family,
        Database::set_fantasy_family,
    ];
    for (set, _) in set.into_iter().zip(missing).filter(|(_, missing)| *missing) {
        set(&mut out, inter.clone());
    }
    out
}

/// The pictures in a drawing, by the address it gives them.
fn pictures(zip: &mut Zip, from: &str, words: &str) -> HashMap<String, ImageKind> {
    let Ok(xml) = parse(words) else {
        return HashMap::new();
    };
    let all = xml.descendants().filter(|node| is(node, "image"));
    let all = all.filter_map(|node| node.attributes().find(|a| a.name() == "href"));
    all.filter_map(|a| {
        let bytes = Arc::new(bytes(zip, &place(from, a.value()))?);
        let kind = match bytes.get(..4)? {
            [0xff, 0xd8, ..] => ImageKind::JPEG(bytes),
            b"\x89PNG" => ImageKind::PNG(bytes),
            b"GIF8" => ImageKind::GIF(bytes),
            b"RIFF" => ImageKind::WEBP(bytes),
            _ => return None,
        };
        Some((a.value().to_owned(), kind))
    })
    .collect()
}

/// A drawing written among the words of a chapter, as a file of its own. None if all it does is to hold a picture, as
/// many covers do: that is better left as it is.
pub fn alone(node: Node) -> Option<String> {
    const LINES: [&str; 9] = [
        "circle", "ellipse", "line", "path", "polygon", "polyline", "rect", "text", "use",
    ];
    node.descendants()
        .find(|part| LINES.contains(&part.tag_name().name()))?;
    let whole = &node.document().input_text()[node.range()];
    let head = &whole[..whole.find('>')?];
    let name = whole.find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))?;
    let mut out = whole[..name].to_owned();
    // What these stand for may be said further up, where it is lost.
    let around = node.namespaces().filter_map(|space| Some((space.name()?, space.uri())));
    let around = around.filter(|(name, _)| *name != "xml");
    let around = around.map(|(name, uri)| (format!("xmlns:{name}="), uri));
    for (said, uri) in around.chain([("xmlns=".to_owned(), SVG)]) {
        if !head.contains(&said) {
            out += &format!(" {said}\"{uri}\"");
        }
    }
    Some(out + &whole[name..])
}
