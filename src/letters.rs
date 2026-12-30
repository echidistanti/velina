//! The text of a page kept small. As it comes, each letter has its shape and a string of its own, some hundred bytes:
//! too many for all the pages of a big book. Here it takes a quarter, and still can be searched and copied.

use pdfcraft_render::{PageText, TextGlyph};

#[derive(Default)]
pub struct Letters {
    text: String,
    each: Vec<Letter>,
    truncated: bool,
}

struct Letter {
    rect: [f32; 4],
    line: u32,
    /// How many bytes of the text are its own: a ligature has more.
    bytes: u16,
    /// Whether a new word begins here.
    space: bool,
    /// Which way the line runs, to the nearest quarter of a turn.
    way: u8,
}

const WAYS: [[f32; 2]; 4] = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];

impl Letters {
    pub fn new(page: &PageText) -> Self {
        let mut text = String::new();
        let each = page
            .glyphs
            .iter()
            .enumerate()
            .map(|(i, g)| {
                // No letter is that long; one that is counts as without text.
                let bytes = u16::try_from(g.text.len()).unwrap_or(0);
                if bytes > 0 {
                    text.push_str(&g.text);
                }
                let [x, y] = g.direction;
                let way = match (x.abs() >= y.abs(), x >= 0.0, y >= 0.0) {
                    (true, true, _) => 0,
                    (true, false, _) => 2,
                    (false, _, true) => 1,
                    (false, _, false) => 3,
                };
                Letter {
                    rect: g.rect,
                    line: page.line_of.get(i).copied().unwrap_or(0),
                    bytes,
                    space: page.space_before.get(i).copied().unwrap_or(false),
                    way,
                }
            })
            .collect();
        text.shrink_to_fit();
        Self {
            text,
            each,
            truncated: page.truncated,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.each.is_empty()
    }

    /// The page as it came, but for the letters that lean: they are upright in their boxes.
    pub fn page(&self) -> PageText {
        let mut from = 0;
        let glyphs = self
            .each
            .iter()
            .map(|l| {
                let to = from + usize::from(l.bytes);
                let text = self.text.get(from..to).unwrap_or_default().to_owned();
                from = to;
                let [x0, y0, x1, y1] = l.rect;
                // From the start of the edge towards the next line, on round the box.
                let quad = match l.way {
                    1 => [[x0, y0], [x0, y1], [x1, y1], [x1, y0]],
                    2 => [[x1, y0], [x0, y0], [x0, y1], [x1, y1]],
                    3 => [[x1, y1], [x1, y0], [x0, y0], [x0, y1]],
                    _ => [[x0, y1], [x1, y1], [x1, y0], [x0, y0]],
                };
                TextGlyph {
                    text,
                    rect: l.rect,
                    quad,
                    direction: WAYS[usize::from(l.way) % 4],
                }
            })
            .collect();
        PageText {
            glyphs,
            line_of: self.each.iter().map(|l| l.line).collect(),
            space_before: self.each.iter().map(|l| l.space).collect(),
            truncated: self.truncated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters ten points wide on lines twenty apart, in the way given.
    fn page(lines: &[&str]) -> PageText {
        let mut out = PageText::default();
        for (line, words) in lines.iter().enumerate() {
            let mut space = false;
            for (at, c) in words.chars().enumerate() {
                if c == ' ' {
                    space = true;
                    continue;
                }
                let (x, y) = (at as f32 * 10.0, line as f32 * 20.0);
                let rect = [x, y, x + 10.0, y + 12.0];
                out.glyphs.push(TextGlyph {
                    text: if c == 'ﬁ' { "fi".into() } else { c.into() },
                    rect,
                    quad: [[x, y + 12.0], [x + 10.0, y + 12.0], [x + 10.0, y], [x, y]],
                    direction: [1.0, 0.0],
                });
                out.line_of.push(line as u32);
                out.space_before.push(std::mem::take(&mut space));
            }
        }
        out
    }

    #[test]
    fn nothing_is_lost_on_an_upright_page() {
        let whole = page(&["Un esem-", "pio di ﬁne perché", "検知", "機構"]);
        let back = Letters::new(&whole).page();
        assert_eq!(back, whole);
        for query in ["esempio", "fine", "PERCHÉ", "検知機構", "niente"] {
            assert_eq!(
                back.find_opts_limited(query, false, false, 9),
                whole.find_opts_limited(query, false, false, 9)
            );
        }
        assert_eq!(back.text_of(0..back.glyphs.len()), whole.text_of(0..whole.glyphs.len()));
    }

    #[test]
    fn a_letter_takes_little_room() {
        assert!(size_of::<Letter>() <= 24);
        assert!(size_of::<TextGlyph>() >= 80);
    }
}
