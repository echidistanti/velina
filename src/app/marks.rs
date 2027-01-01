//! The reader's own bookmarks. They are kept with the place where the file was left, and not in the file: so a comic
//! has them too, and no document is changed.

use super::{State, Velina};
use crate::look::{self, Pal, icon, press, text, u};
use crate::memory::{self, Mark};
use crate::outline;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, MouseButton, Role, SharedString, Window, div};

impl Velina {
    /// The bookmark on what is being read, if there is one.
    pub(super) fn mark_here(&self) -> Option<usize> {
        let pages = self.rows.pages(self.row_seen());
        self.marks.iter().position(|mark| pages.contains(&mark.page))
    }

    /// Puts a bookmark where the reader is, or takes away the one there.
    pub(super) fn toggle_mark(&mut self, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        if let Some(ix) = self.mark_here() {
            self.drop_mark(ix, cx);
            return;
        }
        let page = self.page_seen();
        // Of the page at the top it is known how far down it is read.
        let into = self.place().filter(|at| at.page == page).map_or(0.0, |at| at.into);
        let chapter = outline::current(&doc.outline, page, into).and_then(|ix| doc.outline.get(ix));
        let name = match chapter.map(|entry| entry.title.trim()) {
            Some(title) if !title.is_empty() => title.to_owned(),
            _ => format!("{} {}", self.words.page_name, page + 1),
        };
        self.change_marks(
            |marks| {
                let at = marks.partition_point(|mark| mark.page < page);
                marks.insert(at, Mark { page, into, name });
            },
            cx,
        );
        self.tell(self.words.marked, cx);
    }

    fn drop_mark(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(gone) = self.marks.get(ix).cloned() else {
            return;
        };
        self.change_marks(|marks| marks.retain(|mark| *mark != gone), cx);
    }

    pub(super) fn rename_mark(&mut self, ix: usize, name: String, cx: &mut Context<Self>) {
        let Some(was) = self.marks.get(ix).cloned().filter(|_| !name.is_empty()) else {
            return;
        };
        self.change_marks(
            |marks| {
                marks
                    .iter_mut()
                    .filter(|mark| **mark == was)
                    .for_each(|mark| mark.name = name.clone())
            },
            cx,
        );
    }

    /// Changes them as they are on the disk now: the same file may be open elsewhere.
    pub(super) fn change_marks(&mut self, change: impl FnOnce(&mut Vec<Mark>), cx: &mut Context<Self>) {
        let (Some(path), Some(place)) = (&self.path, self.place()) else {
            return;
        };
        match memory::keep(path, place, change) {
            Ok(marks) => self.marks = marks,
            Err(e) => self.tell(self.words.form_not_saved.replace('#', &e.to_string()), cx),
        }
        cx.notify();
    }

    // shortcut: every row is drawn, seen or not; with thousands of bookmarks use `uniform_list`, as the notes do.
    pub(super) fn marks_list(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        if self.marks.is_empty() {
            return div()
                .p(u(16.0))
                .child(text(self.words.no_marks, 13.0, p.muted))
                .into_any_element();
        }
        let here = self.mark_here();
        div()
            .id("marks")
            .size_full()
            .overflow_y_scroll()
            .px(u(6.0))
            .children((0..self.marks.len()).map(|ix| self.mark_row(ix, here == Some(ix), p, cx)))
            .into_any_element()
    }

    fn mark_row(&self, ix: usize, on: bool, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let Mark { page, into, name } = self.marks[ix].clone();
        let name: SharedString = name.into();
        let app = cx.entity().downgrade();
        let button = |id: &'static str,
                      image,
                      words: &'static str,
                      act: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
            let app = app.clone();
            press(
                look::control((id, ix), Role::Button, format!("{words}: {name}"), true, p)
                    .size(u(24.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(4.0))
                    .hover(move |s| s.bg(p.pressed))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .child(icon(image, 15.0, p.muted)),
                true,
                Some(words.into()),
                move |_, window, cx| {
                    // Not the row under it too.
                    cx.stop_propagation();
                    let _ = app.update(cx, |app, cx| act(app, ix, window, cx));
                },
            )
        };
        let rename = button(
            "mark-rename",
            "pencil",
            self.words.mark_rename,
            |app, ix, window, cx| app.ask_name(Some(ix), window, cx),
        );
        let delete = button("mark-delete", "delete", self.words.mark_delete, |app, ix, _, cx| {
            app.drop_mark(ix, cx)
        });
        let app = app.clone();
        press(
            look::control(("mark", ix), Role::Button, name.clone(), true, p)
                .w_full()
                .h(u(34.0))
                .pl(u(8.0))
                .pr(u(4.0))
                .gap(u(4.0))
                .flex()
                .items_center()
                .rounded(u(6.0))
                .aria_selected(on)
                .when(on, |s| s.bg(p.dim).border_1().border_color(p.accent))
                .when(!on, |s| s.hover(move |s| s.bg(p.hover)))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(
                    text(name.clone(), 13.0, if on { p.accent } else { p.text })
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .child(text((page + 1).to_string(), 12.0, p.muted).flex_shrink_0())
                .child(h_flex().flex_shrink_0().child(rename).child(delete)),
            true,
            // The whole name, which the column may cut.
            Some(name),
            move |_, _, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.leave();
                    app.jump_into(page, into, cx);
                    app.done_with_side(cx);
                });
            },
        )
    }
}
