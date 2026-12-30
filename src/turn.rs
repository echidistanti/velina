//! Pages turned on their side, a quarter of a circle at a time. Only on screen: the file has them as they were.

use crate::document::Size;
use image::{RgbaImage, imageops};
use serde::{Deserialize, Serialize};

/// Quarters of a circle, clockwise.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Turn(u8);

impl Turn {
    pub fn quarters(self) -> u8 {
        self.0 % 4
    }

    pub fn right(self) -> Self {
        Self((self.quarters() + 1) % 4)
    }

    pub fn left(self) -> Self {
        Self((self.quarters() + 3) % 4)
    }

    /// What is left to turn once the other has been.
    pub fn without(self, other: Self) -> Self {
        Self((self.quarters() + 4 - other.quarters()) % 4)
    }

    /// The size of a page turned. Turning back and forth changes a size in the same way.
    pub fn size(self, (w, h): Size) -> Size {
        if self.quarters() % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// Where a point of a page this big comes to be.
    pub fn point(self, (x, y): (f32, f32), (w, h): Size) -> (f32, f32) {
        match self.quarters() {
            1 => (h - y, x),
            2 => (w - x, h - y),
            3 => (y, w - x),
            _ => (x, y),
        }
    }

    /// Where a point was, on a page this big now that it is turned.
    pub fn back(self, at: (f32, f32), turned: Size) -> (f32, f32) {
        Self::default().without(self).point(at, turned)
    }

    /// The same for a part of a page: left, top, right and bottom.
    pub fn rect(self, [x0, y0, x1, y1]: [f32; 4], size: Size) -> [f32; 4] {
        let (a, b) = (self.point((x0, y0), size), self.point((x1, y1), size));
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }

    pub fn picture(self, picture: RgbaImage) -> RgbaImage {
        match self.quarters() {
            1 => imageops::rotate90(&picture),
            2 => imageops::rotate180(&picture),
            3 => imageops::rotate270(&picture),
            _ => picture,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_quarters_are_none() {
        let turn = Turn::default();
        assert_eq!(turn.right().right().right().right(), turn);
        assert_eq!(turn.left().right(), turn);
        assert_eq!(turn.left().without(turn.right()), turn.right().right());
    }

    #[test]
    fn a_picture_and_a_part_of_it_turn_together() {
        // One dark pixel in a picture three wide and two high.
        let mut picture = RgbaImage::new(3, 2);
        picture.put_pixel(2, 0, image::Rgba([9; 4]));
        let mut turn = Turn::default();
        for _ in 0..4 {
            let turned = turn.picture(picture.clone());
            let [x0, y0, x1, y1] = turn.rect([2.0, 0.0, 3.0, 1.0], (3.0, 2.0));
            assert_eq!((x1 - x0, y1 - y0), (1.0, 1.0));
            assert_eq!(turned.get_pixel(x0 as u32, y0 as u32).0, [9; 4]);
            assert_eq!((turned.width() as f32, turned.height() as f32), turn.size((3.0, 2.0)));
            turn = turn.right();
        }
    }

    #[test]
    fn a_point_goes_back_where_it_was() {
        let (at, size) = ((10.0, 20.0), (100.0, 300.0));
        let mut turn = Turn::default();
        for _ in 0..4 {
            assert_eq!(turn.back(turn.point(at, size), turn.size(size)), at);
            turn = turn.right();
        }
    }
}
