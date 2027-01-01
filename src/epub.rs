//! Books in EPUB: set on pages here, as a PDF that lives only in the memory. From there on they are read, searched and
//! printed as any other PDF, with no second way of showing text in the program.

mod drawing;
mod faces;
mod set;

use crate::comic;
use crate::links::{self, Goal, Link};
use crate::outline::Entry;
use faces::{ADOBE, Faces, IDPF};
use roxmltree::{Document as Xml, Node, ParsingOptions};
use set::Press;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// Said of a book that only the program of who sold it can read.
pub const LOCKED: &str = "the book is protected";
/// Said of a book in letters there is no typeface for.
pub const LETTERS: &str = "no letters for this book";

/// What is unpacked of one file of the book at most: an archive can be made to unpack for ever.
const MOST: u64 = 64 << 20;

type Zip = zip::ZipArchive<File>;

pub struct Book {
    pub pdf: Vec<u8>,
    pub outline: Vec<Entry>,
    pub links: Vec<Link>,
}

/// What the book says of itself.
struct About {
    /// The chapters in the order they are read, by their place in the archive.
    chapters: Vec<String>,
    contents: Option<String>,
    cover: Option<String>,
    /// The name it has in the world.
    id: String,
}

/// None if the file is not a book, and may be something else.
pub fn open(path: &Path) -> Result<Option<Book>, String> {
    let Some(mut zip) = archive(path) else {
        return Ok(None);
    };
    catch_unwind(AssertUnwindSafe(|| make(&mut zip)))
        .unwrap_or_else(|_| Err("the book cannot be read".into()))
        .map(Some)
}

/// The cover, without reading the rest. None as well if the file is not a book.
pub fn cover(path: &Path, width: u32) -> Option<Option<image::RgbaImage>> {
    let mut zip = archive(path)?;
    let draw = AssertUnwindSafe(|| {
        let name = about(&mut zip).ok()?.cover?;
        let bytes = bytes(&mut zip, &name)?;
        comic::draw(&bytes, width).map(|(picture, _)| picture)
    });
    Some(catch_unwind(draw).unwrap_or(None))
}

fn archive(path: &Path) -> Option<Zip> {
    let mut file = File::open(path).ok()?;
    let mut start = [0; 4];
    file.read_exact(&mut start).ok()?;
    if start != *b"PK\x03\x04" {
        return None;
    }
    let zip = Zip::new(file).ok()?;
    zip.index_for_name("META-INF/container.xml").is_some().then_some(zip)
}

fn bytes(zip: &mut Zip, name: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    zip.by_name(name).ok()?.take(MOST).read_to_end(&mut out).ok()?;
    Some(out)
}

fn text(zip: &mut Zip, name: &str) -> Option<String> {
    let bytes = bytes(zip, name)?;
    let wide = |from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|two| from(*two)).collect();
        String::from_utf16_lossy(&units)
    };
    Some(match bytes.as_slice() {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    })
}

fn parse(text: &str) -> Result<Xml<'_>, String> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    Xml::parse_with_options(text, options).map_err(|e| e.to_string())
}

fn is(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

/// The first element of that name under this one.
fn first<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.descendants().find(|node| is(node, name))
}

/// What "%20" and the like stand for.
pub fn decoded(address: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let [first, others @ ..] = rest {
        rest = others;
        let coded = (*first == b'%').then(|| std::str::from_utf8(others.get(..2)?).ok());
        match coded.flatten().and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                rest = &others[2..];
            }
            None => out.push(*first),
        }
    }
    out
}

/// The place in the archive of an address written in the file `from`, with the "#…" it may end with.
fn place(from: &str, address: &str) -> String {
    let (file, part) = address.split_once('#').map_or((address, None), |(f, p)| (f, Some(p)));
    let mut whole: Vec<String> = Vec::new();
    if file.is_empty() {
        whole.push(from.to_owned());
    } else {
        whole.extend(from.rsplit_once('/').map(|(folder, _)| folder.to_owned()));
        let file = String::from_utf8_lossy(&decoded(file)).into_owned();
        whole = whole
            .iter()
            .flat_map(|folder| folder.split('/'))
            .chain(file.split('/'))
            .fold(Vec::new(), |mut out, step| {
                match step {
                    "" | "." => {}
                    ".." => _ = out.pop(),
                    _ => out.push(step.to_owned()),
                }
                out
            });
    }
    let mut out = whole.join("/");
    if let Some(part) = part {
        out.push('#');
        out += &String::from_utf8_lossy(&decoded(part));
    }
    out
}

fn about(zip: &mut Zip) -> Result<About, String> {
    let container = text(zip, "META-INF/container.xml").ok_or("no container")?;
    let container = parse(&container)?;
    let root = first(container.root(), "rootfile").and_then(|node| node.attribute("full-path"));
    let root = root.ok_or("no root file")?;
    let package = text(zip, root).ok_or("no package")?;
    let package = parse(&package)?;
    let items: HashMap<&str, Node> = package
        .descendants()
        .filter(|node| is(node, "item"))
        .filter_map(|node| Some((node.attribute("id")?, node)))
        .collect();
    let file = |node: &Node| Some(place(root, node.attribute("href")?));
    let with = |property: &str| {
        let has =
            |node: &&Node| (node.attribute("properties")).is_some_and(|all| all.split(' ').any(|p| p == property));
        items.values().find(has).and_then(file)
    };
    let spine = first(package.root(), "spine").ok_or("no spine")?;
    let chapters = spine.children().filter(|node| is(node, "itemref"));
    let chapters = chapters.filter_map(|node| items.get(node.attribute("idref")?).and_then(file));
    // Up to the second version it was said in a note to the whole.
    let old = package
        .descendants()
        .find(|node| is(node, "meta") && node.attribute("name") == Some("cover"))
        .and_then(|node| items.get(node.attribute("content")?));
    let id = package.root_element().attribute("unique-identifier");
    let id = package
        .descendants()
        .find(|node| is(node, "identifier") && id.is_some() && node.attribute("id") == id);
    Ok(About {
        id: id.and_then(|node| node.text()).unwrap_or_default().to_owned(),
        chapters: chapters.collect(),
        contents: with("nav").or_else(|| items.get(spine.attribute("toc")?).and_then(file)),
        cover: with("cover-image").or_else(|| old.and_then(file)),
    })
}

/// Whether the text itself is locked: many books only have their typefaces disguised, and how is no secret.
fn locked(zip: &mut Zip) -> bool {
    let Some(said) = text(zip, "META-INF/encryption.xml") else {
        return false;
    };
    parse(&said).is_ok_and(|xml| {
        xml.descendants()
            .filter(|node| is(node, "EncryptedData"))
            .filter_map(|node| first(node, "EncryptionMethod")?.attribute("Algorithm"))
            .any(|way| ![IDPF, ADOBE].contains(&way))
    })
}

fn make(zip: &mut Zip) -> Result<Book, String> {
    if locked(zip) {
        return Err(LOCKED.into());
    }
    let about = about(zip)?;
    let mut press = Press::new(Faces::new(zip, &about.id))?;
    let mut sheets: HashMap<String, String> = HashMap::new();
    for chapter in &about.chapters {
        // One that is missing takes only itself.
        let Some(text) = text(zip, chapter) else {
            continue;
        };
        let text = named(&text);
        let plain;
        let xml = match parse(&text) {
            Ok(xml) => xml,
            Err(_) => {
                plain = words_of(&text);
                parse(&plain)?
            }
        };
        press.chapter(zip, chapter, &xml, &mut sheets);
    }
    let places = press.places();
    let to = |address: &str| {
        let whole = places.get(address);
        whole.or_else(|| places.get(address.split('#').next()?)).copied()
    };
    let outline = about.contents.and_then(|name| Some((text(zip, &name)?, name)));
    let outline = outline.map_or_else(Vec::new, |(text, name)| contents(&named(&text), &name, &to));
    let links = press.links().into_iter().filter_map(|(page, parts, address)| {
        let goal = match links::web(&address) {
            Some(web) => Goal::Web(web),
            None => to(&address).map(|(page, down)| Goal::Page(page, down))?,
        };
        Some(Link { page, parts, goal })
    });
    let links = links.collect();
    Ok(Book {
        outline,
        links,
        pdf: press.finish()?,
    })
}

/// The list of the chapters, from the file of the third version or from that of the second.
fn contents(text: &str, name: &str, to: &impl Fn(&str) -> Option<(usize, f32)>) -> Vec<Entry> {
    fn add(node: Node, depth: usize, find: &impl Fn(&str) -> Option<(usize, f32)>, item: &str, out: &mut Vec<Entry>) {
        // Nobody has so many levels, and each takes room on the stack.
        if depth > 30 {
            return;
        }
        for node in node.children().filter(|node| node.is_element()) {
            if !is(&node, item) {
                // A list in a list, or what stands around them.
                if is(&node, "ol") {
                    add(node, depth, find, item, out);
                }
                continue;
            }
            let own = |name: &str| node.children().find(|node| is(node, name));
            let label = own("a").or_else(|| own("span")).or_else(|| own("navLabel"));
            let words: String = label.map_or_else(String::new, |label| {
                label
                    .descendants()
                    .filter_map(|node| node.text().filter(|_| node.is_text()))
                    .collect()
            });
            let address = own("a").and_then(|a| a.attribute("href"));
            let address = address.or_else(|| own("content")?.attribute("src"));
            let at = out.len();
            out.push(Entry {
                title: words.split_whitespace().collect::<Vec<_>>().join(" "),
                depth,
                to: address.and_then(find),
                parent: false,
                open: depth == 0,
            });
            add(node, depth + 1, find, item, out);
            out[at].parent = out.len() > at + 1;
        }
    }
    let Ok(xml) = parse(text) else {
        return Vec::new();
    };
    let find = |address: &str| to(&place(name, address));
    let mut out = Vec::new();
    if let Some(map) = first(xml.root(), "navMap") {
        add(map, 0, &find, "navPoint", &mut out);
    } else {
        let lists = || xml.descendants().filter(|node| is(node, "nav"));
        let main = lists().find(|node| node.attributes().any(|a| a.name() == "type" && a.value() == "toc"));
        if let Some(list) = main.or_else(|| lists().next()) {
            add(list, 0, &find, "li", &mut out);
        }
    }
    out
}

/// The letters HTML has a name for, and XML does not know: from 160 on, one after the other.
const NAMES: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 \
    sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml \
    Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml \
    times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave \
    eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute \
    ucirc uuml yacute thorn yuml";
const OTHERS: [(&str, char); 30] = [
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("sbquo", '‚'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("bdquo", '„'),
    ("lsaquo", '‹'),
    ("rsaquo", '›'),
    ("hellip", '…'),
    ("bull", '•'),
    ("dagger", '†'),
    ("Dagger", '‡'),
    ("permil", '‰'),
    ("euro", '€'),
    ("trade", '™'),
    ("OElig", 'Œ'),
    ("oelig", 'œ'),
    ("Scaron", 'Š'),
    ("scaron", 'š'),
    ("minus", '−'),
    ("prime", '′'),
    ("rarr", '→'),
    ("larr", '←'),
    ("ensp", ' '),
    ("emsp", ' '),
    ("thinsp", ' '),
    ("zwnj", '\u{200c}'),
    ("zwj", '\u{200d}'),
];

/// The same text with those names replaced by what they stand for.
fn named(text: &str) -> String {
    let letter = |name: &str| {
        let plain = NAMES.split_whitespace().position(|known| known == name);
        let plain = plain.and_then(|at| char::from_u32(160 + at as u32));
        plain.or_else(|| OTHERS.iter().find(|(known, _)| *known == name).map(|(_, c)| *c))
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name = rest.find(';').filter(|&end| end < 10).map(|end| &rest[1..end]);
        match name.and_then(|name| Some((name, letter(name)?))) {
            Some((name, letter)) => {
                out.push(letter);
                rest = &rest[name.len() + 2..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Of a chapter that is not written as it should be, at least the words, one paragraph after the other.
fn words_of(text: &str) -> String {
    let body = text.find("<body").map_or(text, |at| &text[at..]);
    let mut out = String::from("<body><p>");
    for piece in body.split('<').skip(1) {
        let (tag, words) = piece.split_once('>').unwrap_or((piece, ""));
        if ["/p", "/h", "/li", "/div", "br"].iter().any(|end| tag.starts_with(end)) {
            out += "</p><p>";
        }
        // What is left of a name or of a sign would be wrong again.
        out.extend(
            words
                .chars()
                .filter(|c| !matches!(c, '&' | '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f')),
        );
    }
    out + "</p></body>"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    /// A book with these chapters, and what else is given.
    pub(super) fn book(chapters: &[&str], others: &[(&str, &[u8])]) -> (tempfile::TempDir, std::path::PathBuf) {
        let home = tempfile::tempdir().expect("a folder");
        let path = home.path().join("a book.epub");
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("a file"));
        let mut put = |name: &str, bytes: &[u8]| {
            zip.start_file(name, SimpleFileOptions::default()).expect("an entry");
            zip.write_all(bytes).expect("written");
        };
        put(
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="OEBPS/a.opf"/></rootfiles></container>"#,
        );
        let (mut items, mut spine) = (String::new(), String::new());
        for (ix, chapter) in chapters.iter().enumerate() {
            put(&format!("OEBPS/text/c {ix}.xhtml"), chapter.as_bytes());
            items += &format!(r#"<item id="c{ix}" href="text/c%20{ix}.xhtml"/>"#);
            spine += &format!(r#"<itemref idref="c{ix}"/>"#);
        }
        let package = format!(
            r#"<package><manifest>{items}<item id="nav" properties="nav" href="nav.xhtml"/></manifest><spine>{spine}</spine></package>"#
        );
        put("OEBPS/a.opf", package.as_bytes());
        for (name, bytes) in others {
            put(name, bytes);
        }
        zip.finish().expect("closed");
        (home, path)
    }

    fn page_text(pdf: &[u8], page: usize) -> String {
        let mut renderer = pdfcraft_render::PageRenderer::new(std::sync::Arc::new(pdf.to_vec()), Default::default());
        let text = crate::document::text(&mut renderer, page);
        text.text_of(0..text.glyphs.len())
    }

    #[test]
    fn a_book_has_its_text_its_contents_and_its_links() {
        let (_home, path) = book(
            &[
                r#"<html><head><style>p { text-align: justify }</style></head><body><h1>Uno</h1>
                   <p>Perch&eacute; no,   <i>davvero</i>? Vedi <a href="c%201.xhtml#qui">oltre</a>.</p></body></html>"#,
                r#"<html><body><h1>Due</h1><p id="qui">Łódź, Москва.</p></body></html>"#,
            ],
            &[(
                "OEBPS/nav.xhtml",
                br#"<html xmlns:epub="e"><body><nav epub:type="toc"><ol><li><a href="text/c%200.xhtml">Uno</a>
                    <ol><li><a href="text/c%201.xhtml#qui">Qui</a></li></ol></li></ol></nav></body></html>"#,
            )],
        );
        let book = open(&path).expect("read").expect("a book");
        assert!(page_text(&book.pdf, 0).contains("Perché no, davvero? Vedi oltre."));
        assert!(page_text(&book.pdf, 1).contains("Łódź, Москва."));
        let titles: Vec<_> = book
            .outline
            .iter()
            .map(|e| (e.title.as_str(), e.depth, e.to.map(|to| to.0)))
            .collect();
        assert_eq!(titles, [("Uno", 0, Some(0)), ("Qui", 1, Some(1))]);
        assert!(book.outline[0].parent && !book.outline[1].parent);
        assert!(matches!(book.links[0].goal, Goal::Page(1, down) if down > 0.0));
        assert_eq!((book.links.len(), book.links[0].page), (1, 0));
    }

    #[test]
    fn a_long_chapter_goes_over_more_pages_and_loses_nothing() {
        let words: String = (0..3000).map(|n| format!("parola{n} ")).collect();
        let (_home, path) = book(&[&format!("<html><body><p>{words}</p></body></html>")], &[]);
        let book = open(&path).expect("read").expect("a book");
        let pages = pdfcraft_render::inspect(std::sync::Arc::new(book.pdf.clone()), None)
            .expect("a PDF")
            .pages
            .len();
        assert!((5..20).contains(&pages), "{pages}");
        let all: String = (0..pages).map(|page| page_text(&book.pdf, page) + " ").collect();
        let found: Vec<&str> = all.split_whitespace().collect();
        assert_eq!((found.len(), found[0], found[2999]), (3000, "parola0", "parola2999"));
    }

    #[test]
    fn what_is_wrong_in_a_book_does_not_take_the_rest() {
        let (_home, path) = book(&["<html><body><p>Uno & <b>due</p><p>tre</body>"], &[]);
        let pdf = open(&path).expect("read").expect("a book").pdf;
        let text = page_text(&pdf, 0);
        assert!(text.contains("due") && text.contains("tre"), "{text}");
    }

    #[test]
    fn a_style_sheet_says_how_it_is_read_and_a_broken_one_stops_nobody() {
        let chapter = |style: &str| {
            let words = "<h1>Uno</h1><p class='no'>nascosto</p><p class='new'>nuova</p>";
            format!("<html><head><style>{style}</style></head><body>{words}</body></html>")
        };
        let good = chapter(".no { display: none } p.new { page-break-before: always }");
        let (_home, path) = book(&[&good], &[]);
        let pdf = open(&path).expect("read").expect("a book").pdf;
        assert!(!page_text(&pdf, 0).contains("nascosto"));
        assert!(page_text(&pdf, 1).contains("nuova"));
        for bad in [
            "}}} p",
            "@",
            "@media {",
            "{",
            "p { a",
            "p { : } ,, {}",
            "/*",
            "a:b(c { d }",
            "p{font-size:",
        ] {
            let (_home, path) = book(&[&chapter(bad)], &[]);
            let pdf = open(&path).expect("read").expect("a book").pdf;
            assert!(page_text(&pdf, 0).contains("nascosto"), "{bad}");
        }
    }

    #[test]
    fn a_book_keeps_its_typefaces_and_its_colours() {
        let sheet = "@font-face { font-family: Own; src: url(../f/own.ttf) } p { font-family: Own, serif }
            @font-face { font-family: Lost; src: url(../f/lost.ttf) } h1 { font-family: Lost; color: #ff0000 }
            .box { background: navy; color: white } .pale { color: #fefefe }";
        let chapter = "<html><head><link rel='stylesheet' href='../css/a.css'/></head><body><h1>Uno</h1>
            <p>Due <b>tre</b></p><div class='box'>quattro</div><p class='pale'>cinque</p></body></html>";
        let lock = format!(
            "<encryption><EncryptedData><EncryptionMethod Algorithm='{IDPF}'/><CipherData><CipherReference \
             URI='OEBPS/f/own.ttf'/></CipherData></EncryptedData></encryption>"
        );
        // Disguised with the digest of nothing, as this book has no name.
        let mut font = pdfcraft_fonts::INTER_REGULAR.to_vec();
        let key = <sha1::Sha1 as sha1::Digest>::digest(b"");
        font.iter_mut()
            .take(1040)
            .zip(key.iter().cycle())
            .for_each(|(byte, key)| *byte ^= key);
        let others: &[(&str, &[u8])] = &[
            ("OEBPS/css/a.css", sheet.as_bytes()),
            ("OEBPS/f/own.ttf", &font),
            ("OEBPS/f/lost.ttf", b"not a typeface"),
            ("META-INF/encryption.xml", lock.as_bytes()),
        ];
        let (_home, path) = book(&[chapter], others);
        let pdf = open(&path).expect("read").expect("a book").pdf;
        let text = page_text(&pdf, 0);
        assert!(
            ["Uno", "Due tre", "quattro", "cinque"].iter().all(|w| text.contains(w)),
            "{text}"
        );
        let cos = pdfcraft_cos::Document::open(std::sync::Arc::new(pdf)).expect("a PDF");
        let page = pdfcraft_model::pages(&cos).swap_remove(0);
        let on_it = cos.resolve(page.dict.get(b"Contents").expect("it has some"));
        let pdfcraft_cos::Object::Stream(on_it) = on_it.as_ref() else {
            panic!("no stream");
        };
        let ink = String::from_utf8_lossy(&on_it.decoded().expect("whole")).into_owned();
        // The own face, also made bold; the red title in the Times; white on blue; black for what would not be seen.
        for said in [
            "/PCFull0 11.50 Tf",
            "2 Tr",
            "1.000 0.000 0.000 rg /F1",
            "0.000 0.000 0.502 rg",
            "re f",
            "1.000 1.000 1.000 rg /F0",
        ] {
            assert!(ink.contains(said), "{said}: {ink}");
        }
        assert!(!ink.contains("0.996"), "{ink}");
    }

    #[test]
    fn a_drawing_is_seen_in_its_file_and_among_the_words_but_opens_no_file_of_the_computer() {
        let pixel = || {
            let mut out = std::io::Cursor::new(Vec::new());
            let blue = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255]));
            blue.write_to(&mut out, image::ImageFormat::Png).expect("written");
            out.into_inner()
        };
        let (home, _) = book(&["x"], &[]);
        let outside = home.path().join("outside.png");
        std::fs::write(&outside, pixel()).expect("written");
        let file = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#;
        // The short name for the links is said on the page, and not on the drawing.
        let among = |address: &str| {
            format!(
                r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><body>
                <p>Uno <img src="../a.svg"/></p><svg viewBox="0 0 40 40"><circle r="1"/><text>t</text>
                <image xlink:href="{address}" width="40" height="40"/></svg></body></html>"#
            )
        };
        let blue = |address: &str| {
            let others: &[(&str, &[u8])] = &[("OEBPS/a.svg", file.as_bytes()), ("OEBPS/in.png", &pixel())];
            let (_home, path) = book(&[&among(address)], others);
            let pdf = open(&path).expect("read").expect("a book").pdf;
            let cos = pdfcraft_cos::Document::open(std::sync::Arc::new(pdf)).expect("a PDF");
            let page = pdfcraft_model::pages(&cos).swap_remove(0);
            let with = cos.resolve(page.dict.get(b"Resources").expect("some"));
            let pictures = with.as_dict().and_then(|with| with.get(b"XObject")).expect("some");
            let pictures = cos.resolve(pictures);
            let dots = |name: &[u8]| {
                let picture = cos.resolve(pictures.as_dict().expect("a list").get(name).expect("a picture"));
                let pdfcraft_cos::Object::Stream(picture) = picture.as_ref() else {
                    panic!("no picture");
                };
                picture.decoded().expect("whole")
            };
            assert_eq!(dots(b"I0")[..3], [255, 0, 0]);
            let second = dots(b"I1");
            second[second.len() / 2..].starts_with(&[0, 0, 255])
        };
        assert!(blue("../in.png"));
        assert!(!blue(&outside.to_string_lossy()));
    }

    #[test]
    fn a_protected_book_says_so_and_one_in_other_letters_too() {
        let lock = br#"<encryption><EncryptedData><EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/></EncryptedData></encryption>"#;
        let (_home, path) = book(&["x"], &[("META-INF/encryption.xml", lock)]);
        assert_eq!(open(&path).err().as_deref(), Some(LOCKED));
        let (_home, path) = book(
            &["<html><body><p>吾輩は猫である。名前はまだ無い。</p></body></html>"],
            &[],
        );
        assert_eq!(open(&path).err().as_deref(), Some(LETTERS));
    }

    #[test]
    fn addresses_are_found_from_where_they_are_written() {
        assert_eq!(place("OEBPS/text/a.xhtml", "../img/a%20b.png"), "OEBPS/img/a b.png");
        assert_eq!(place("a.xhtml", "#n1"), "a.xhtml#n1");
        assert_eq!(place("a.xhtml", "../../b.xhtml#n1"), "b.xhtml#n1");
        assert_eq!(named("a&nbsp;&egrave;&mdash;&amp;&x"), "a\u{a0}è—&amp;&x");
    }

    #[test]
    fn a_comic_and_a_pdf_are_not_books() {
        let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sample.pdf");
        assert!(matches!(open(&pdf), Ok(None)));
    }
}
