//! The bookmarks of a PDF, as the flat list the sidebar shows.

use pdfcraft_render::{DestView, OutlineItem, PageInfo};
use std::collections::HashSet;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub depth: usize,
    /// The page it goes to, and how far down it, from 0 to 1. None if it goes nowhere in this file.
    pub to: Option<(usize, f32)>,
    /// Whether it has others under it, and whether they show from the start.
    pub parent: bool,
    pub open: bool,
}

pub fn flat(items: &[OutlineItem], pages: &[PageInfo]) -> Vec<Entry> {
    let mut out = Vec::new();
    add(items, pages, 0, &mut out);
    out
}

/// The page something goes to, if there is one, and how far down it, from 0 to 1.
pub fn place(page: usize, view: &DestView, pages: &[PageInfo]) -> Option<(usize, f32)> {
    let info = pages.get(page)?;
    let (left, top) = match *view {
        DestView::Xyz { left, top, .. } => (left, top),
        DestView::FitH { top } => (None, top),
        DestView::FitV { left } => (left, None),
        DestView::FitR { rect } => (Some(rect[0]), Some(rect[3])),
        DestView::Top | DestView::Fit => (None, None),
    };
    Some((page, info.dest_fraction(left, top, 0)[1].unwrap_or(0.0)))
}

fn add(items: &[OutlineItem], pages: &[PageInfo], depth: usize, out: &mut Vec<Entry>) {
    for item in items {
        let to = item.page.and_then(|page| place(page, &item.view, pages));
        out.push(Entry {
            // Some files break a title over two lines.
            title: item.title.split_whitespace().collect::<Vec<_>>().join(" "),
            depth,
            to,
            parent: !item.children.is_empty(),
            open: item.open,
        });
        add(&item.children, pages, depth + 1, out);
    }
}

/// The entries to show, without those under a closed one.
pub fn shown(entries: &[Entry], open: &HashSet<usize>) -> Vec<usize> {
    let mut under: Option<usize> = None;
    let mut out = Vec::new();
    for (ix, entry) in entries.iter().enumerate() {
        if under.is_some_and(|depth| entry.depth > depth) {
            continue;
        }
        under = (entry.parent && !open.contains(&ix)).then_some(entry.depth);
        out.push(ix);
    }
    out
}

/// The entry the reader is in: the last one that starts before that point of that page.
pub fn current(entries: &[Entry], page: usize, down: f32) -> Option<usize> {
    entries
        .iter()
        .rposition(|e| e.to.is_some_and(|(p, d)| p < page || (p == page && d <= down)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(depth: usize, page: usize, parent: bool) -> Entry {
        Entry {
            title: String::new(),
            depth,
            to: Some((page, 0.0)),
            parent,
            open: false,
        }
    }

    #[test]
    fn what_is_under_a_closed_entry_is_not_shown() {
        let all = [
            entry(0, 0, true),
            entry(1, 1, true),
            entry(2, 2, false),
            entry(0, 3, false),
        ];
        assert_eq!(shown(&all, &HashSet::new()), [0, 3]);
        assert_eq!(shown(&all, &HashSet::from([0])), [0, 1, 3]);
        assert_eq!(shown(&all, &HashSet::from([0, 1])), [0, 1, 2, 3]);
        // Open under a closed one: still hidden.
        assert_eq!(shown(&all, &HashSet::from([1])), [0, 3]);
    }

    #[test]
    fn the_reader_is_in_the_last_entry_begun() {
        let all = [entry(0, 1, false), entry(0, 3, false)];
        assert_eq!(current(&all, 0, 0.9), None);
        assert_eq!(current(&all, 2, 0.0), Some(0));
        assert_eq!(current(&all, 3, 0.0), Some(1));
    }
}
