//! The typefaces a book brings with it: found in its style sheets, and put in the PDF only once they are used. One that
//! cannot be used, or that its maker does not let embed, leaves its place to the Times.

use super::{Zip, bytes, first, is, parse, place, text};
use pdfcraft_cos::{Dict, Document as Cos};
use pdfcraft_fonts::embedding;
use pdfcraft_fonts::pdf::Metrics;
use sha1::{Digest as _, Sha1};
use std::collections::HashMap;
use std::rc::Rc;

/// They are held whole in the memory, and go whole in a copy saved as PDF: past so many bytes no more are taken.
const MOST: usize = 24 << 20;

pub const IDPF: &str = "http://www.idpf.org/2008/embedding";
pub const ADOBE: &str = "http://ns.adobe.com/pdf/enc#RC";

/// What a style sheet says of a typeface.
struct Told {
    family: String,
    weight: u32,
    italic: bool,
    /// The same in more formats, by their place in the archive.
    files: Vec<String>,
}

struct Font {
    /// What the pages call it.
    name: String,
    letters: Metrics,
    /// How wide each letter met so far is, or None if it has not got it.
    wide: HashMap<char, Option<f64>>,
}

/// A font as it is used: made bold or leaning here, if the book has none that is so.
struct Hand {
    font: usize,
    fat: bool,
    leans: bool,
}

pub struct Faces {
    told: Vec<Told>,
    /// Files disguised by the publisher: how many bytes of them, and with what.
    masks: HashMap<String, (usize, Vec<u8>)>,
    files: HashMap<String, Option<usize>>,
    fonts: Vec<Font>,
    hands: Vec<Hand>,
    known: HashMap<(Rc<str>, bool, bool), Option<usize>>,
    left: usize,
}

impl Faces {
    /// `id` is the name the book has in the world, which is also the key of the disguise.
    pub fn new(zip: &mut Zip, id: &str) -> Self {
        Self {
            told: Vec::new(),
            masks: masks(&text(zip, "META-INF/encryption.xml").unwrap_or_default(), id),
            files: HashMap::new(),
            fonts: Vec::new(),
            hands: Vec::new(),
            known: HashMap::new(),
            left: MOST,
        }
    }

    /// Takes note of the typefaces of a style sheet, written in the file `from`.
    pub fn read(&mut self, sheet: &str, from: &str) {
        self.told.extend(told(sheet, from));
    }

    pub fn knows(&self, family: &str) -> bool {
        self.told.iter().any(|told| told.family == family)
    }

    /// The hand to write in, the nearest to what is asked that the family has.
    pub fn hand(
        &mut self,
        zip: &mut Zip,
        cos: &mut Cos,
        fonts: &mut Dict,
        family: &Rc<str>,
        (bold, italic): (bool, bool),
    ) -> Option<usize> {
        let key = (family.clone(), bold, italic);
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let asked = if bold { 700 } else { 400 };
        let mut near: Vec<(u32, u32, bool, Vec<String>)> = self
            .told
            .iter()
            .filter(|told| *told.family == **family)
            .map(|told| {
                let far = told.weight.abs_diff(asked) + 1000 * u32::from(told.italic != italic);
                (far, told.weight, told.italic, told.files.clone())
            })
            .collect();
        near.sort_by_key(|one| one.0);
        let found = near.into_iter().find_map(|(_, weight, leaning, files)| {
            let font = files.iter().find_map(|file| self.font(zip, cos, fonts, file))?;
            self.hands.push(Hand {
                font,
                fat: bold && weight < 600,
                leans: italic && !leaning,
            });
            Some(self.hands.len() - 1)
        });
        self.known.insert(key, found);
        found
    }

    fn font(&mut self, zip: &mut Zip, cos: &mut Cos, fonts: &mut Dict, file: &str) -> Option<usize> {
        if let Some(known) = self.files.get(file) {
            return *known;
        }
        let font = bytes(zip, file)
            .filter(|bytes| bytes.len() <= self.left)
            .and_then(|mut bytes| {
                if let Some((many, key)) = self.masks.get(file) {
                    let masked = bytes.iter_mut().take(*many).zip(key.iter().cycle());
                    masked.for_each(|(byte, key)| *byte ^= key);
                }
                // What the engine does not read as a typeface, such as those made for the web, it refuses.
                let name = embedding::embed(cos, fonts, &bytes, &format!("Book{}", self.fonts.len())).ok()?;
                let about = cos.resolve(fonts.get(name.as_bytes())?).as_dict()?.clone();
                self.left -= bytes.len();
                Some(Font {
                    name,
                    letters: Metrics::from_dict(cos, &about),
                    wide: HashMap::new(),
                })
            });
        let found = font.map(|font| {
            self.fonts.push(font);
            self.fonts.len() - 1
        });
        self.files.insert(file.to_owned(), found);
        found
    }

    /// How wide a letter is in that hand, at the size of one point; None if it has not got it.
    pub fn wide(&mut self, hand: usize, c: char) -> Option<f64> {
        // The others are not only a matter of typeface: some go from right to left, or change with what is beside them.
        if !matches!(c as u32, 0x20..0x590 | 0x1e00..0x2e80 | 0xa640..0xa800 | 0xab30..0xab70 | 0xe000..0xf900 | 0xfb00..0xfb07)
        {
            return None;
        }
        let font = &mut self.fonts[self.hands[hand].font];
        *font.wide.entry(c).or_insert_with(|| {
            let code = font.letters.encode(c.encode_utf8(&mut [0; 4]))?;
            let code = code.iter().fold(0, |code, byte| code << 8 | u32::from(*byte));
            Some(font.letters.width(code))
        })
    }

    /// The name of the font, the words as it has them, and whether they are to be made bold or leaning.
    pub fn write(&self, hand: usize, words: &str) -> (&str, Vec<u8>, bool, bool) {
        let Hand { font, fat, leans } = self.hands[hand];
        let font = &self.fonts[font];
        (&font.name, font.letters.encode(words).unwrap_or_default(), fat, leans)
    }
}

fn told(sheet: &str, from: &str) -> Vec<Told> {
    let mut plain = String::new();
    let mut rest = sheet;
    while let Some((before, after)) = rest.split_once("/*") {
        plain += before;
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    plain += rest;
    let bodies = plain.split("@font-face").skip(1);
    let bodies = bodies.filter_map(|one| one.split_once('{')?.1.split_once('}').map(|(body, _)| body));
    bodies
        .filter_map(|body| {
            let mut out = Told {
                family: String::new(),
                weight: 400,
                italic: false,
                files: Vec::new(),
            };
            for (name, value) in body.split(';').filter_map(|said| said.split_once(':')) {
                let value = value.trim();
                match name.trim().to_ascii_lowercase().as_str() {
                    "font-family" => out.family = family(value),
                    "font-weight" => {
                        out.weight = if value == "bold" {
                            700
                        } else {
                            value.parse().unwrap_or(400)
                        }
                    }
                    "font-style" => out.italic = value != "normal",
                    "src" => {
                        let all = value.split("url(").skip(1).filter_map(|one| one.split_once(')'));
                        let all = all.map(|(address, _)| address.trim().trim_matches(['"', '\'']));
                        // What comes after these is for the browsers.
                        let all = all.filter_map(|address| address.split(['#', '?']).next());
                        out.files.extend(all.map(|address| place(from, address)));
                    }
                    _ => {}
                }
            }
            (!out.family.is_empty() && !out.files.is_empty()).then_some(out)
        })
        .collect()
}

/// The name of a family, to be compared with others.
pub fn family(said: &str) -> String {
    said.trim().trim_matches(['"', '\'']).trim().to_lowercase()
}

fn masks(said: &str, id: &str) -> HashMap<String, (usize, Vec<u8>)> {
    let Ok(xml) = parse(said) else {
        return HashMap::new();
    };
    let all = xml.descendants().filter(|node| is(node, "EncryptedData"));
    all.filter_map(|node| {
        let file = place("", first(node, "CipherReference")?.attribute("URI")?);
        let mask = match first(node, "EncryptionMethod")?.attribute("Algorithm")? {
            IDPF => {
                let id: String = id.chars().filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n')).collect();
                (1040, Sha1::digest(id.as_bytes()).to_vec())
            }
            ADOBE => {
                let id = id.rsplit(':').next()?.replace('-', "");
                let digits = id.get(..32)?.as_bytes().as_chunks::<2>().0;
                let byte = |two: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok();
                (1024, digits.iter().map(byte).collect::<Option<Vec<u8>>>()?)
            }
            _ => return None,
        };
        Some((file, mask))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_tells_its_typefaces() {
        let sheet = "p { color: red } /* @font-face { font-family: no; src: url(no) } */
            @font-face { font-family: \"My Face\"; font-weight: bold; /* it */ font-style: italic;
                src: local('x'), url('../fonts/a%20b.otf?x#y') format('opentype'), url(c.woff) }
            @font-face { font-family: lost }";
        let all = told(sheet, "OEBPS/css/a.css");
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].family.as_str(), all[0].weight, all[0].italic),
            ("my face", 700, true)
        );
        assert_eq!(all[0].files, ["OEBPS/fonts/a b.otf", "OEBPS/css/c.woff"]);
    }

    #[test]
    fn both_disguises_have_their_key() {
        let said = |way: &str| {
            format!(
                "<encryption><EncryptedData><EncryptionMethod Algorithm='{way}'/><CipherData><CipherReference \
                 URI='OEBPS/a.otf'/></CipherData></EncryptedData></encryption>"
            )
        };
        let id = "urn:uuid:00112233-4455-6677-8899-aabbccddeeff";
        let (many, key) = &masks(&said(ADOBE), id)["OEBPS/a.otf"];
        assert_eq!((*many, key.len(), key[1], key[15]), (1024, 16, 0x11, 0xff));
        // The well known digest of "abc".
        let (many, key) = &masks(&said(IDPF), " a\nbc ")["OEBPS/a.otf"];
        assert_eq!((*many, &key[..4]), (1040, &[0xa9, 0x99, 0x3e, 0x36][..]));
        assert!(masks(&said("else"), id).is_empty());
    }
}
