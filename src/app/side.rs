//! The column on the left: the pages in small, or the index of the PDF.

use super::{State, Velina, menu};
use crate::document::{self, Document, Thumb};
use crate::look::{self, Pal, icon, press, text, u};
use crate::memory::Settings;
use crate::outline;
use crate::turn::Turn;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, CursorStyle, FontWeight, MouseButton, MouseMoveEvent, RenderImage, Role, ScrollStrategy,
    SharedString, UniformListScrollHandle, Window, div, img, uniform_list,
};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, mpsc};

/// How wide the column is until it is pulled, and the least and the most it can be.
pub const COLUMN: (f32, f32, f32) = (236.0, 228.0, 480.0);
/// The pictures kept before and after the ones in view.
const KEPT: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tab {
    Pages,
    Index,
    Notes,
    Marks,
}

enum Small {
    Asked,
    Failed,
    Drawn(Arc<RenderImage>),
}

#[derive(Default)]
pub struct Side {
    wants: Option<mpsc::Sender<document::Small>>,
    small: HashMap<usize, Small>,
    /// The entries of the index whose own entries show.
    open: HashSet<usize>,
    pages: UniformListScrollHandle,
    index: UniformListScrollHandle,
    /// The tab last looked at, to open again on that.
    last: Option<Tab>,
    /// Where the lists were last brought to: only when the reader moves on do they follow.
    page_seen: Option<usize>,
    entry_seen: Option<usize>,
}

impl Velina {
    /// The room for a page in small: it grows with the column.
    fn small_room(&self) -> (f32, f32) {
        let wide = self.side_width - 80.0;
        (wide, wide * 1.2)
    }

    /// The mouse moves with the edge of the column in hand.
    pub(super) fn pull_side(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, was)) = self.pulling else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // The button came up out of the window.
            self.release_side(window, cx);
            return;
        }
        let one = 16.0 / f32::from(window.rem_size());
        let by = f32::from(event.position.x - from) * one;
        // The pages keep at least a part of the window.
        let most = (f32::from(window.viewport_size().width) * one * 0.6).clamp(COLUMN.1, COLUMN.2);
        let wide = (was + by).round().clamp(COLUMN.1, most);
        if wide != self.side_width {
            self.side_width = wide;
            cx.notify();
        }
    }

    pub(super) fn release_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pulling.take().is_none() {
            return;
        }
        let wide = self.side_width;
        if wide != cx.global::<Settings>().column {
            // As sharp as they are big now.
            self.forget_small(window, cx);
            menu::set(|settings| settings.column = wide, cx);
        }
        cx.notify();
    }

    /// Has the small pages drawn again.
    pub(super) fn forget_small(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, small) in self.column.small.drain() {
            if let Small::Drawn(picture) = small {
                cx.drop_image(picture, Some(window));
            }
        }
    }

    /// Forgets the old file, and starts on this one.
    pub(super) fn new_side(&mut self, doc: &Document, turn: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_small(window, cx);
        let (wants, thumbs) = doc.draw_thumbs();
        self.column = Side {
            wants: Some(wants),
            open: (0..doc.outline.len()).filter(|&ix| doc.outline[ix].open).collect(),
            last: self.side,
            ..Default::default()
        };
        cx.spawn(async move |this, cx| {
            while let Ok((page, tone, thumb)) = thumbs.recv().await {
                let going = this.update(cx, |app, cx| {
                    // One in the light of before is no use now.
                    if app.turn == turn && tone == app.toned {
                        let before = match thumb {
                            Thumb::Drawn(picture) => app.column.small.insert(page, Small::Drawn(picture)),
                            Thumb::Failed => app.column.small.insert(page, Small::Failed),
                            // Asked again if it comes back in view.
                            Thumb::Skipped => app.column.small.remove(&page),
                        };
                        if let Some(Small::Drawn(old)) = before {
                            cx.drop_image(old, None);
                        }
                        cx.notify();
                    }
                    app.turn == turn
                });
                if !matches!(going, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Opens the column on the tab last used, or else on the index if there is one; or closes it.
    pub(super) fn toggle_side(&mut self, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let first = if doc.outline.is_empty() { Tab::Pages } else { Tab::Index };
        let tab = self.column.last.unwrap_or(first);
        self.show_side(self.side.is_none().then_some(tab), cx);
    }

    pub(super) fn show_side(&mut self, tab: Option<Tab>, cx: &mut Context<Self>) {
        self.side = tab;
        self.column.last = tab.or(self.column.last);
        self.column.page_seen = None;
        self.column.entry_seen = None;
        cx.notify();
    }

    pub(super) fn side(&mut self, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.side?;
        if self.presenting.is_some() || !matches!(self.state, State::Open(_)) {
            return None;
        }
        let w = self.words;
        // A comic has neither an index nor notes.
        let text_too = matches!(&self.state, State::Open(doc) if doc.has_text());
        let tab = if text_too || tab == Tab::Marks { tab } else { Tab::Pages };
        let floating = self.floating;
        let app = cx.entity().downgrade();
        let pulled = self.pulling.is_some();
        let edge = div()
            .id("side-edge")
            .absolute()
            .top_0()
            .right_0()
            .w(u(6.0))
            .h_full()
            .cursor(CursorStyle::ResizeLeftRight)
            .occlude()
            .when(pulled, |s| s.bg(p.edge.opacity(0.5)))
            .hover(move |s| s.bg(p.edge.opacity(0.5)))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                // Or the window would take the keyboard from where it is.
                window.prevent_default();
                cx.stop_propagation();
                let _ = app.update(cx, |app, cx| {
                    // Pressed twice, it goes back as it was at first.
                    if event.click_count == 2 {
                        app.side_width = COLUMN.0;
                    }
                    app.pulling = Some((event.position.x, app.side_width));
                    cx.notify();
                });
            });
        let body = match tab {
            Tab::Pages => self.pages_list(cx),
            Tab::Index => self.index_list(p, cx),
            Tab::Notes => self.notes_list(p, cx),
            Tab::Marks => self.marks_list(p, cx),
        };
        let tabs = div()
            .id("tabs")
            .role(Role::TabList)
            .aria_label(w.side)
            .flex()
            .flex_shrink_0()
            .h(u(32.0))
            .gap(u(4.0))
            .child(self.tab("tab-pages", tab, Tab::Pages, w.thumbnails, p, cx))
            .when(text_too, |s| {
                s.child(self.tab("tab-index", tab, Tab::Index, w.index, p, cx))
                    .child(self.tab("tab-notes", tab, Tab::Notes, w.notes, p, cx))
            })
            .child(self.tab("tab-marks", tab, Tab::Marks, w.marks, p, cx));
        // The buttons have pictures alone: the name of the one chosen is written under them.
        let chosen = match tab {
            Tab::Pages => w.thumbnails,
            Tab::Index => w.index,
            Tab::Notes => w.notes,
            Tab::Marks => w.marks,
        };
        // A card that stands on the window.
        let card = v_flex()
            .size_full()
            .overflow_hidden()
            .p(u(6.0))
            .rounded(u(14.0))
            .bg(p.list)
            .border_1()
            .border_color(p.line)
            .when(floating, |s| s.shadow_lg())
            .child(tabs)
            .child(
                text(chosen, 11.5, p.muted)
                    .flex_shrink_0()
                    .px(u(10.0))
                    .pt(u(4.0))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(div().flex_1().min_h_0().w_full().pt(u(6.0)).child(body));
        Some(
            v_flex()
                .relative()
                .w(u(self.side_width))
                .h_full()
                .flex_shrink_0()
                .pl(u(12.0))
                .py(u(12.0))
                .when(floating, |s| s.absolute().top_0().left_0().occlude())
                .child(card)
                .child(edge)
                .into_any_element(),
        )
    }

    /// After a choice, where the column hides the pages it goes away.
    pub(super) fn done_with_side(&mut self, cx: &mut Context<Self>) {
        if self.floating {
            self.show_side(None, cx);
        }
    }

    fn tab(
        &self,
        id: &'static str,
        now: Tab,
        tab: Tab,
        name: &'static str,
        p: Pal,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = now == tab;
        let picture = match tab {
            Tab::Pages => "pages",
            Tab::Index => "index",
            Tab::Notes => "notes",
            Tab::Marks => "bookmark",
        };
        let app = cx.entity().downgrade();
        press(
            look::control(id, Role::Tab, name, true, p)
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .aria_selected(on)
                .when(on, |s| s.bg(p.soft))
                .when(!on, |s| s.hover(move |s| s.bg(p.hover)))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(icon(picture, 18.0, if on { p.text } else { p.muted })),
            true,
            Some(name.into()),
            move |_, _, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| app.show_side(Some(tab), cx));
            },
        )
    }

    fn pages_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let State::Open(doc) = &self.state else {
            return div().into_any_element();
        };
        let count = doc.pages.len();
        let here = self.page_seen();
        if self.column.page_seen.replace(here) != Some(here) {
            self.column.pages.scroll_to_item(here, ScrollStrategy::Nearest);
        }
        let app = cx.entity();
        uniform_list("pages", count, move |range, window, cx| {
            app.update(cx, |app, cx| app.small_pages(range, window, cx))
        })
        .track_scroll(&self.column.pages)
        .size_full()
        .into_any_element()
    }

    fn small_pages(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = look::pal(cx);
        // The list also asks for the first page alone, each time, to know how tall they are: that says nothing of what is
        // in view. And so the first page is always kept, not to draw it again and again.
        let in_view = range != (0..1);
        self.column.small.retain(|&ix, small| {
            let kept = !in_view || ix == 0 || ix + KEPT >= range.start && ix < range.end + KEPT;
            if !kept && let Small::Drawn(picture) = small {
                cx.drop_image(picture.clone(), Some(window));
            }
            // One asked for is waited for, not to ask twice.
            kept || matches!(small, Small::Asked)
        });
        let shown = self.rows.pages(self.row_seen());
        range
            .filter_map(|ix| self.small_page(ix, shown.contains(&ix), p, window, cx))
            .collect()
    }

    /// Has a page drawn in small, again if it was already; not one that nobody has looked at.
    pub(super) fn ask_small(&self, ix: usize, window: &Window) {
        let State::Open(doc) = &self.state else {
            return;
        };
        if let (Some(&(w, h)), Some(wants), true) = (
            doc.pages.get(ix),
            &self.column.wants,
            self.column.small.contains_key(&ix),
        ) {
            let room = self.small_room();
            let width = w * (room.0 / w).min(room.1 / h) * window.scale_factor();
            // With the thread gone the pages stay as they are, and can still be pressed.
            let _ = wants.send((
                ix,
                (width.ceil() as u32, self.toned, self.filling.edition(ix), doc.turn()),
            ));
        }
    }

    fn small_page(
        &mut self,
        ix: usize,
        on: bool,
        p: Pal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let State::Open(doc) = &self.state else {
            return None;
        };
        let &(w, h) = doc.pages.get(ix)?;
        let paper = cx.global::<Settings>().tone.paper(!doc.has_text());
        let room = self.small_room();
        let fit = (room.0 / w).min(room.1 / h);
        if let Entry::Vacant(none) = self.column.small.entry(ix) {
            none.insert(Small::Asked);
            self.ask_small(ix, window);
        }
        let picture = match self.column.small.get(&ix) {
            Some(Small::Drawn(picture)) => Some(picture.clone()),
            _ => None,
        };
        let failed = matches!(self.column.small.get(&ix), Some(Small::Failed));
        let sheet = div()
            .w(u(w * fit))
            .h(u(h * fit))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::rgb(paper))
            .map(|s| if on { s.shadow(look::ring(p)) } else { s.shadow_sm() })
            .when_some(picture, |s, picture| s.child(img(picture).size_full()))
            .when(failed, |s| s.child(text("⚠", 20.0, p.warn)));
        let number = text((ix + 1).to_string(), 12.0, if on { p.accent } else { p.muted })
            .when(on, |s| s.font_weight(FontWeight::SEMIBOLD));
        let app = cx.entity().downgrade();
        let name: SharedString = format!("{} {}", self.words.page_name, ix + 1).into();
        Some(press(
            look::control(("small", ix), Role::Button, name, true, p)
                .w_full()
                .h(u(room.1 + 36.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_end()
                .gap(u(6.0))
                .pb(u(6.0))
                .aria_selected(on)
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(sheet)
                .child(number),
            true,
            None,
            move |_, _, cx| {
                let _ = app.update(cx, |app, cx| {
                    // Pressed in the column, the page is in view there already.
                    app.column.page_seen = Some(app.rows.pages(app.rows.of(ix)).start);
                    app.leave();
                    app.jump(ix, cx);
                    app.done_with_side(cx);
                });
            },
        ))
    }

    fn index_list(&mut self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let place = self.place();
        let State::Open(doc) = &self.state else {
            return div().into_any_element();
        };
        if doc.outline.is_empty() {
            return div()
                .p(u(16.0))
                .child(text(self.words.no_index, 13.0, p.muted))
                .into_any_element();
        }
        let shown = outline::shown(&doc.outline, &self.column.open);
        // Under a closed entry, that one stands for it.
        let current = place
            .and_then(|at| {
                outline::current(
                    &doc.outline,
                    at.page,
                    if doc.turn() == Turn::default() {
                        at.into + 0.02
                    } else {
                        1.0
                    },
                )
            })
            .and_then(|ix| shown.iter().copied().take_while(|&s| s <= ix).last());
        if self.column.entry_seen != current {
            self.column.entry_seen = current;
            if let Some(row) = current.and_then(|c| shown.iter().position(|&s| s == c)) {
                self.column.index.scroll_to_item(row, ScrollStrategy::Nearest);
            }
        }
        let app = cx.entity();
        uniform_list("index", shown.len(), move |range, _, cx| {
            app.update(cx, |app, cx| {
                let rows = shown.get(range).unwrap_or_default();
                rows.iter()
                    .filter_map(|&ix| app.entry(ix, current == Some(ix), cx))
                    .collect()
            })
        })
        .track_scroll(&self.column.index)
        .size_full()
        .into_any_element()
    }

    fn entry(&self, ix: usize, on: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = look::pal(cx);
        let State::Open(doc) = &self.state else {
            return None;
        };
        let entry = doc.outline.get(ix)?;
        let title: SharedString = entry.title.clone().into();
        let open = self.column.open.contains(&ix);
        let app = cx.entity().downgrade();
        let fold = if entry.parent {
            let w = self.words;
            let name = if open { w.fold } else { w.unfold };
            let app = app.clone();
            press(
                look::control(("fold", ix), Role::Button, name, true, p)
                    .size(u(20.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(4.0))
                    .hover(move |s| s.bg(p.pressed))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .child(icon(if open { "down" } else { "next" }, 14.0, p.muted)),
                true,
                None,
                move |_, _, cx| {
                    // Not the entry under it too.
                    cx.stop_propagation();
                    let _ = app.update(cx, |app, cx| {
                        if !app.column.open.remove(&ix) {
                            app.column.open.insert(ix);
                        }
                        cx.notify();
                    });
                },
            )
        } else {
            div().size(u(20.0)).flex_shrink_0().into_any_element()
        };
        // How far down a page something was says nothing once the page is turned.
        let straight = doc.turn() == Turn::default();
        let to = entry.to.map(|(page, down)| (page, if straight { down } else { 0.0 }));
        // Past some levels a title would have no room left.
        let indent = entry.depth.min(6) as f32 * 14.0;
        Some(
            div()
                .w_full()
                .h(u(28.0))
                .px(u(6.0))
                .child(press(
                    look::control(("entry", ix), Role::Button, title.clone(), to.is_some(), p)
                        .w_full()
                        .h(u(28.0))
                        .pl(u(indent))
                        .pr(u(8.0))
                        .gap(u(2.0))
                        .flex()
                        .items_center()
                        .rounded(u(6.0))
                        .aria_selected(on)
                        .when(entry.parent, |s| s.aria_expanded(open))
                        .when(on, |s| s.bg(p.dim).border_1().border_color(p.accent))
                        .when(!on && to.is_some(), |s| s.hover(move |s| s.bg(p.hover)))
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .child(fold)
                        .child(
                            text(title.clone(), 13.0, if on { p.accent } else { p.text })
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        )
                        .when_some(to, |s, (page, _)| {
                            s.child(text((page + 1).to_string(), 12.0, p.muted).flex_shrink_0().pl(u(6.0)))
                        }),
                    to.is_some(),
                    // The whole title, which the column may cut.
                    Some(title),
                    move |_, _, cx| {
                        if let Some((page, down)) = to {
                            let _ = app.update(cx, |app, cx| {
                                app.leave();
                                app.jump_into(page, down, cx);
                                app.done_with_side(cx);
                            });
                        }
                    },
                ))
                .into_any_element(),
        )
    }
}
