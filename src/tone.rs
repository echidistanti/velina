//! The light of the paper: as it is, sepia, or for the night.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Tone {
    #[default]
    Paper,
    Sepia,
    Night,
}

/// What white becomes in sepia: red, green, blue.
const SEPIA: [u16; 3] = [0xf4, 0xe6, 0xcc];
/// At night, the darkest and the lightest there is: neither black nor white, which tire the eyes side by side.
const DARK: i32 = 0x1e;
const LIGHT: i32 = 0xd8;
/// At night a drawing keeps its colours, with less light.
const DIM: u16 = 0xb0;

impl Tone {
    pub const ALL: [Self; 3] = [Self::Paper, Self::Sepia, Self::Night];

    pub fn next(self) -> Self {
        match self {
            Self::Paper => Self::Sepia,
            Self::Sepia => Self::Night,
            Self::Night => Self::Paper,
        }
    }

    /// The colour of white paper, or of a comic, in this light.
    pub fn paper(self, comic: bool) -> u32 {
        let [r, g, b] = self.of([255; 3], comic);
        u32::from_be_bytes([0, r, g, b])
    }

    /// What a colour written on the paper becomes in this light.
    pub fn ink(self, colour: u32) -> u32 {
        let [_, r, g, b] = colour.to_be_bytes();
        let [r, g, b] = self.of([r, g, b], false);
        u32::from_be_bytes([0, r, g, b])
    }

    fn of(self, rgb: [u8; 3], comic: bool) -> [u8; 3] {
        let times = |by: [u16; 3]| std::array::from_fn(|i| (u16::from(rgb[i]) * by[i] / 255) as u8);
        match (self, comic) {
            (Self::Paper, _) => rgb,
            (Self::Sepia, _) => times(SEPIA),
            (Self::Night, true) => times([DIM; 3]),
            (Self::Night, false) => {
                // Dark for light and light for dark, but red stays red and blue blue.
                let turn = 255 - i32::from(rgb[0].max(rgb[1]).max(rgb[2])) - i32::from(rgb[0].min(rgb[1]).min(rgb[2]));
                // A bright yellow is light, whatever its colours say: left so, letters on a highlight would not be read.
                let [r, g, b] = rgb.map(i32::from);
                let bright = 255 - 2 * (r * 54 + g * 183 + b * 19) / 256;
                let turn = if bright < turn { (turn + 3 * bright) / 4 } else { turn };
                rgb.map(|c| (DARK + (i32::from(c) + turn).max(0) * (LIGHT - DARK) / 255) as u8)
            }
        }
    }

    /// Puts a picture in this light: blue, green, red and alpha.
    pub fn light(self, picture: &mut [u8], comic: bool) {
        if self == Self::Paper {
            return;
        }
        // A page is mostly the same few colours in a row.
        let mut last = ([0; 3], self.of([0; 3], comic));
        for pixel in picture.as_chunks_mut::<4>().0 {
            let rgb = [pixel[2], pixel[1], pixel[0]];
            if rgb != last.0 {
                last = (rgb, self.of(rgb, comic));
            }
            [pixel[2], pixel[1], pixel[0]] = last.1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_night_paper_is_dark_and_ink_light() {
        assert_eq!(Tone::Night.paper(false), 0x1e1e1e);
        assert_eq!(Tone::Night.of([0; 3], false), [0xd8; 3]);
        // Red ink is still red.
        let [r, g, b] = Tone::Night.of([200, 0, 0], false);
        assert!(r > g && g == b);
    }

    #[test]
    fn a_comic_is_never_turned_into_its_negative() {
        let [r, g, b] = Tone::Night.of([255, 255, 255], true);
        assert!(r == g && g == b && r > 128);
        assert_eq!(Tone::Night.of([0; 3], true), [0; 3]);
    }

    #[test]
    fn the_light_goes_round_and_spares_the_alpha() {
        assert_eq!(Tone::Paper.next().next().next(), Tone::Paper);
        let mut picture = [255, 255, 255, 7];
        Tone::Sepia.light(&mut picture, false);
        assert_eq!(picture, [0xcc, 0xe6, 0xf4, 7]);
    }

    #[test]
    fn a_highlight_is_dark_at_night_under_light_letters() {
        for marked in [[255, 255, 0], [255, 232, 143], [0, 255, 0], [169, 220, 255]] {
            let [r, g, b] = Tone::Night.of(marked, false).map(i32::from);
            let light = (r * 54 + g * 183 + b * 19) / 256;
            assert!((40..125).contains(&light), "{marked:?} gives {light}");
        }
    }
}
