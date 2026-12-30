//! Which pages stand side by side.

use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Spread {
    #[default]
    One,
    /// The first page with the second.
    Two,
    /// The first page alone, as the cover of a book or of a comic; then in pairs.
    Cover,
}

#[derive(Debug, PartialEq)]
struct Row {
    pages: Range<usize>,
    /// A page alone where there is room for two: as big as the ones in pairs.
    half: bool,
}

/// The rows the pages are laid out in: one or two pages each.
#[derive(Default)]
pub struct Rows {
    rows: Vec<Row>,
    /// The row of each page.
    of: Vec<usize>,
}

impl Rows {
    pub fn new(sizes: &[(f32, f32)], spread: Spread) -> Self {
        let lying = |&(w, h): &(f32, f32)| w > h;
        // Among upright pages one that lies down is a double page already, as in scanned comics. Where most lie down,
        // as in slides, they pair like any other.
        let upright = sizes.iter().filter(|s| lying(s)).count() * 2 < sizes.len();
        let whole = |ix: usize| upright && sizes.get(ix).is_some_and(lying);
        let mut rows = Vec::new();
        let mut ix = 0;
        while ix < sizes.len() {
            let alone = whole(ix) || (ix == 0 && spread == Spread::Cover);
            let pair = spread != Spread::One && !alone && ix + 1 < sizes.len() && !whole(ix + 1);
            let end = ix + if pair { 2 } else { 1 };
            rows.push(Row {
                pages: ix..end,
                half: spread != Spread::One && !pair && !whole(ix),
            });
            ix = end;
        }
        let of = rows
            .iter()
            .enumerate()
            .flat_map(|(row, r)| r.pages.clone().map(move |_| row))
            .collect();
        Self { rows, of }
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    /// The pages of a row; of the last one, past the end.
    pub fn pages(&self, row: usize) -> Range<usize> {
        self.rows
            .get(row)
            .or(self.rows.last())
            .map_or(0..0, |r| r.pages.clone())
    }

    pub fn of(&self, page: usize) -> usize {
        self.of.get(page).copied().unwrap_or(self.count().saturating_sub(1))
    }

    /// The width and height, in points, of what a row has to make room for. The pages of a pair are brought to the
    /// same height.
    pub fn extent(&self, row: usize, sizes: &[(f32, f32)]) -> (f32, f32) {
        let pages = sizes.get(self.pages(row)).unwrap_or_default();
        let tall = pages.iter().fold(1.0_f32, |tall, &(_, h)| tall.max(h));
        let wide: f32 = pages.iter().map(|&(w, h)| w * tall / h).sum();
        let half = self.rows.get(row).is_some_and(|r| r.half);
        (if half { wide * 2.0 } else { wide }, tall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: (f32, f32) = (600.0, 800.0);
    const WIDE: (f32, f32) = (1200.0, 800.0);

    fn laid(sizes: &[(f32, f32)], spread: Spread) -> Vec<Range<usize>> {
        let rows = Rows::new(sizes, spread);
        (0..rows.count()).map(|r| rows.pages(r)).collect()
    }

    #[test]
    fn pages_pair_with_or_without_a_cover() {
        assert_eq!(laid(&[UP; 3], Spread::One), [0..1, 1..2, 2..3]);
        assert_eq!(laid(&[UP; 5], Spread::Two), [0..2, 2..4, 4..5]);
        assert_eq!(laid(&[UP; 4], Spread::Cover), [0..1, 1..3, 3..4]);
        assert!(laid(&[], Spread::Cover).is_empty());
    }

    #[test]
    fn a_double_page_stands_alone_and_slides_pair() {
        assert_eq!(laid(&[UP, UP, WIDE, UP, UP], Spread::Two), [0..2, 2..3, 3..5]);
        assert_eq!(laid(&[UP, UP, WIDE, UP, UP], Spread::Cover), [0..1, 1..2, 2..3, 3..5]);
        assert_eq!(laid(&[WIDE; 4], Spread::Two), [0..2, 2..4]);
    }

    #[test]
    fn a_page_alone_is_as_big_as_the_paired_ones() {
        let sizes = [UP, UP, UP, WIDE];
        let rows = Rows::new(&sizes, Spread::Cover);
        assert_eq!(rows.extent(0, &sizes), (1200.0, 800.0));
        assert_eq!(rows.extent(1, &sizes), (1200.0, 800.0));
        assert_eq!(rows.extent(2, &sizes), (1200.0, 800.0));
        // A smaller page grows to the height of the one beside it.
        let uneven = [(300.0, 400.0), UP];
        assert_eq!(Rows::new(&uneven, Spread::Two).extent(0, &uneven), (1200.0, 800.0));
    }

    #[test]
    fn a_page_knows_its_row() {
        let rows = Rows::new(&[UP; 4], Spread::Cover);
        assert_eq!([0, 1, 2, 3, 99].map(|p| rows.of(p)), [0, 1, 1, 2, 2]);
    }
}
