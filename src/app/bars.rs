//! The scroll bars. Every page has a known height, seen or not, so they tell the truth from the start.

use super::{State, Velina};
use crate::look::{Pal, text, u};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Bounds, Context, ListOffset, Pixels, Point, Role, div, px};

/// The strip a bar is taken hold of in, and the bar in it.
const STRIP: f32 = 14.0;
const THICK: f32 = 8.0;
const SHORTEST: f32 = 36.0;

/// A bar being dragged, and how far down it, or along it, it was taken.
#[derive(Clone, Copy, PartialEq)]
pub enum Held {
    Down(f32),
    Across(f32),
}

/// Where a bar starts and how long it is, on a strip `room` long, for so much of `whole` scrolled by.
fn thumb(room: f32, whole: f32, by: f32) -> Option<(f32, f32)> {
    if whole <= room + 1.0 || room <= SHORTEST {
        return None;
    }
    let long = (room * room / whole).max(SHORTEST);
    Some(((by / (whole - room)).clamp(0.0, 1.0) * (room - long), long))
}

/// The other way round: how much is scrolled by with the bar there.
fn scrolled(room: f32, whole: f32, start: f32) -> f32 {
    let long = (room * room / whole).max(SHORTEST);
    (start / (room - long)).clamp(0.0, 1.0) * (whole - room)
}

impl Velina {
    fn whole(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    fn down(&self) -> Option<(f32, f32)> {
        let top = self.list.logical_scroll_top();
        let by = self.tops.get(top.item_ix)? + f32::from(top.offset_in_item);
        thumb(f32::from(self.laid.1), self.whole(), by)
    }

    fn across(&self) -> Option<(f32, f32)> {
        let room = f32::from(self.laid.0) - STRIP;
        thumb(room, room + f32::from(self.max_pan), f32::from(self.pan))
    }

    pub(super) fn bars(&self, p: Pal) -> Vec<AnyElement> {
        if self.presenting.is_some() {
            return Vec::new();
        }
        let colour = |held: bool| if held { p.muted } else { p.edge.opacity(0.65) };
        let mut out = Vec::new();
        if let (Some((start, long)), State::Open(doc)) = (self.down(), &self.state) {
            let held = matches!(self.held, Some(Held::Down(_)));
            let (page, pages) = (self.page_seen() + 1, doc.pages.len());
            out.push(
                div()
                    .id("scroll-down")
                    .role(Role::ScrollBar)
                    .aria_label(self.words.scroll_bar)
                    .aria_value(format!("{page} / {pages}"))
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(STRIP))
                    .h_full()
                    .cursor_default()
                    .child(
                        div()
                            .absolute()
                            .top(px(start))
                            .right(px((STRIP - THICK) * 0.5))
                            .w(px(THICK))
                            .h(px(long))
                            .rounded_full()
                            .bg(colour(held))
                            .hover(move |s| s.bg(p.muted)),
                    )
                    .into_any_element(),
            );
            if held {
                // While dragging, the page it would stop at.
                out.push(
                    div()
                        .absolute()
                        .top(px((start + long * 0.5 - 14.0).max(4.0)))
                        .right(px(STRIP + 6.0))
                        .h(px(28.0))
                        .px(u(10.0))
                        .flex()
                        .items_center()
                        .rounded(u(8.0))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.line)
                        .shadow_md()
                        .child(text(format!("{page} / {pages}"), 13.0, p.text))
                        .into_any_element(),
                );
            }
        }
        if let Some((start, long)) = self.across() {
            out.push(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right(px(STRIP))
                    .h(px(STRIP))
                    .cursor_default()
                    .child(
                        div()
                            .absolute()
                            .left(px(start))
                            .bottom(px((STRIP - THICK) * 0.5))
                            .w(px(long))
                            .h(px(THICK))
                            .rounded_full()
                            .bg(colour(matches!(self.held, Some(Held::Across(_)))))
                            .hover(move |s| s.bg(p.muted)),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    /// Takes hold of a bar, if there is one at that point. Off the bar, it comes there first.
    pub(super) fn hold(&mut self, at: Point<Pixels>, view: Bounds<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.presenting.is_some() {
            return false;
        }
        let taken = |(start, long): (f32, f32), along: f32| {
            let into = along - start;
            if (0.0..=long).contains(&into) { into } else { long * 0.5 }
        };
        let (x, y) = (f32::from(at.x - view.left()), f32::from(at.y - view.top()));
        self.held = if let Some(bar) = self.down().filter(|_| at.x >= view.right() - px(STRIP)) {
            Some(Held::Down(taken(bar, y)))
        } else if let Some(bar) = self.across().filter(|_| at.y >= view.bottom() - px(STRIP)) {
            Some(Held::Across(taken(bar, x)))
        } else {
            return false;
        };
        self.leave();
        self.pull(at, view, cx);
        true
    }

    /// Moves the pages with the bar held.
    pub(super) fn pull(&mut self, at: Point<Pixels>, view: Bounds<Pixels>, cx: &mut Context<Self>) {
        match self.held {
            Some(Held::Down(into)) => {
                let start = f32::from(at.y - view.top()) - into;
                let by = scrolled(f32::from(self.laid.1), self.whole(), start);
                let row = self.tops.partition_point(|&top| top <= by).saturating_sub(1);
                let row = row.min(self.rows.count().saturating_sub(1));
                let top = self.tops.get(row).copied().unwrap_or(0.0);
                self.list.scroll_to(ListOffset {
                    item_ix: row,
                    offset_in_item: px(by - top),
                });
            }
            Some(Held::Across(into)) => {
                let room = f32::from(self.laid.0) - STRIP;
                let start = f32::from(at.x - view.left()) - into;
                self.pan = px(scrolled(room, room + f32::from(self.max_pan), start));
            }
            None => return,
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_goes_from_one_end_to_the_other() {
        assert_eq!(thumb(500.0, 400.0, 0.0), None);
        assert_eq!(thumb(500.0, 1000.0, 0.0), Some((0.0, 250.0)));
        assert_eq!(thumb(500.0, 1000.0, 500.0), Some((250.0, 250.0)));
        // Never too short to be taken.
        assert_eq!(thumb(500.0, 1_000_000.0, 0.0), Some((0.0, SHORTEST)));
    }

    #[test]
    fn the_bar_and_the_pages_agree() {
        for by in [0.0, 120.0, 499.0, 9500.0] {
            let (start, _) = thumb(500.0, 10_000.0, by).expect("a bar");
            assert!((scrolled(500.0, 10_000.0, start) - by).abs() < 0.5);
        }
        assert_eq!(scrolled(500.0, 10_000.0, -30.0), 0.0);
        assert_eq!(scrolled(500.0, 10_000.0, 9000.0), 9500.0);
    }
}
