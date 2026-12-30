//! What is selected, and which match of a search is the current one. Pages and letters, nothing of the screen.

use std::ops::Range;

/// A letter of the document: its page, and its place in the page's text.
pub type At = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    /// The ends, both taken: the first is never after the second.
    pub from: At,
    pub to: At,
}

impl Selection {
    pub fn between(a: At, b: At) -> Self {
        Self {
            from: a.min(b),
            to: a.max(b),
        }
    }

    /// The letters selected on a page that has that many.
    pub fn on_page(&self, page: usize, letters: usize) -> Option<Range<usize>> {
        if page < self.from.0 || page > self.to.0 {
            return None;
        }
        let start = if page == self.from.0 { self.from.1 } else { 0 };
        let end = if page == self.to.0 {
            (self.to.1 + 1).min(letters)
        } else {
            letters
        };
        (start < end).then_some(start..end)
    }
}

/// The match after or before the current one, going round. `counts` holds how many each page has.
pub fn step(counts: &[usize], current: Option<At>, from_page: usize, forward: bool) -> Option<At> {
    let all = || {
        counts
            .iter()
            .enumerate()
            .flat_map(|(page, &n)| (0..n).map(move |i| (page, i)))
    };
    match current {
        Some(here) if forward => all().find(|&at| at > here).or_else(|| all().next()),
        Some(here) => all().take_while(|&at| at < here).last().or_else(|| all().last()),
        // A new search starts from the page being read.
        None => all().find(|at| at.0 >= from_page).or_else(|| all().next()),
    }
}

/// The place of a match among them all, from 1.
pub fn number(counts: &[usize], (page, i): At) -> usize {
    counts.iter().take(page).sum::<usize>() + i + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_spans_pages_whichever_way_it_was_dragged() {
        let s = Selection::between((2, 4), (0, 7));
        assert_eq!(s.on_page(0, 10), Some(7..10));
        assert_eq!(s.on_page(1, 10), Some(0..10));
        assert_eq!(s.on_page(2, 10), Some(0..5));
        assert_eq!(s.on_page(3, 10), None);
    }

    #[test]
    fn matches_are_walked_round_the_document() {
        let counts = [1, 0, 2];
        assert_eq!(step(&counts, None, 1, true), Some((2, 0)));
        assert_eq!(step(&counts, Some((2, 1)), 0, true), Some((0, 0)));
        assert_eq!(step(&counts, Some((0, 0)), 0, false), Some((2, 1)));
        assert_eq!(step(&[0, 0], None, 0, true), None);
        assert_eq!(number(&counts, (2, 1)), 3);
    }
}
