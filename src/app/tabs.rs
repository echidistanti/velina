//! The files that share a window. Each tab is a whole `Velina`, and the window shows one of them; the strip is drawn
//! by that one, in its title bar.

use super::{State, Velina};
use crate::draft::same;
use crate::look::{self, Pal, icon, press, text, u};
use crate::memory::Settings;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EntityId, MouseButton, Role, ScrollHandle, SharedString, Window, div, px,
};
use std::path::{Path, PathBuf};

pub struct Tabs {
    all: Vec<Entity<Velina>>,
    at: usize,
    /// Whether what was last asked about something not saved was asked to close them all.
    leaving: bool,
    scroll: ScrollHandle,
}

impl Tabs {
    /// With the files to begin with, or with nothing.
    pub fn new(files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // Nothing to ask if the view is already gone.
            weak.update(cx, |tabs, cx| tabs.may_close_all(window, cx))
                .unwrap_or(true)
        });
        cx.observe_window_appearance(window, |_, _, cx| {
            let settings = cx.global::<Settings>().clone();
            look::apply(&settings, cx);
            cx.notify();
        })
        .detach();
        let weak = cx.entity().downgrade();
        let mut this = Self {
            all: vec![cx.new(|cx| Velina::new(None, weak, window, cx))],
            at: 0,
            leaving: false,
            scroll: ScrollHandle::new(),
        };
        if files.is_empty() {
            this.show(0, window, cx);
        } else {
            this.open(files, window, cx);
        }
        this
    }

    /// The first file goes in the tab in view if there is nothing in it. The others have a tab each, or a window each if
    /// that is what the reader chose.
    pub fn open(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let tabbed = cx.global::<Settings>().tabs;
        let mut first = None;
        for file in files {
            let open = self.all.iter().position(|tab| tab.read(cx).has(&file));
            let ix = if let Some(ix) = open.filter(|_| tabbed) {
                ix
            } else if let Some(tab) = self.all.get(self.at).filter(|tab| tab.read(cx).is_free()) {
                tab.update(cx, |app, _| app.expect(file));
                self.at
            } else if tabbed {
                let weak = cx.entity().downgrade();
                self.all.push(cx.new(|cx| Velina::new(Some(file), weak, window, cx)));
                self.all.len() - 1
            } else {
                cx.defer(move |cx| crate::open_window(vec![file], cx));
                continue;
            };
            first.get_or_insert(ix);
        }
        if let Some(ix) = first {
            self.show(ix, window, cx);
        }
        cx.notify();
    }

    /// Brings a tab in view. A file is read only the first time.
    fn show(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(from), Some(to)) = (self.all.get(self.at).cloned(), self.all.get(ix).cloned()) else {
            return;
        };
        if from != to {
            // Not away from a question, nor from a page shown alone.
            if from.read(cx).busy() {
                return;
            }
            from.update(cx, |app, cx| app.hide(window, cx));
        }
        self.at = ix;
        self.scroll.scroll_to_item(ix);
        to.update(cx, |app, cx| app.shown(window, cx));
        cx.notify();
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.all.len();
        let by = if forward { 1 } else { count - 1 };
        self.show((self.at + by) % count, window, cx);
    }

    fn at(&self, id: EntityId) -> Option<usize> {
        self.all.iter().position(|tab| tab.entity_id() == id)
    }

    /// Closes a tab, unless there is something to ask first.
    fn close(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.at(id) else {
            return;
        };
        self.leaving = false;
        let tab = self.all[ix].clone();
        if tab.update(cx, |app, cx| app.may_close(window, cx)) {
            self.gone(id, window, cx);
        } else {
            self.show(ix, window, cx);
        }
    }

    /// Takes away a tab that has nothing more to ask, and the window with the last.
    fn gone(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.at(id) else {
            return;
        };
        self.all.remove(ix).update(cx, |app, cx| {
            app.finish();
            app.hide(window, cx);
        });
        if self.all.is_empty() {
            window.remove_window();
            return;
        }
        let seen = self.at == ix;
        if self.at > ix || self.at == self.all.len() {
            self.at -= 1;
        }
        if seen {
            self.show(self.at, window, cx);
        }
        if self.leaving {
            self.close_all(window, cx);
        }
        cx.notify();
    }

    /// Whether the window can go. If not, the tab with something not saved asks what to do, and no tab is closed before
    /// the answer.
    fn may_close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.leaving = true;
        let count = self.all.len();
        // First the one in view.
        for ix in (0..count).map(|ix| (self.at + ix) % count) {
            let tab = self.all[ix].clone();
            if !tab.update(cx, |app, cx| app.may_close(window, cx)) {
                self.show(ix, window, cx);
                return false;
            }
        }
        for tab in &self.all {
            tab.update(cx, |app, _| app.finish());
        }
        true
    }

    pub fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close_all(window, cx) {
            window.remove_window();
        }
    }
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.all.get(self.at).cloned())
    }
}

impl Velina {
    /// Has something done to the tabs, once this one is no longer busy: they look into it in turn.
    fn tabs(
        &self,
        window: &mut Window,
        cx: &mut App,
        act: impl FnOnce(&mut Tabs, &mut Window, &mut Context<Tabs>) + 'static,
    ) {
        let tabs = self.tabs.clone();
        window.defer(cx, move |window, cx| {
            // Nothing to do if the window is already gone.
            let _ = tabs.update(cx, |tabs, cx| act(tabs, window, cx));
        });
    }

    /// Opens some files, here or elsewhere.
    pub fn take(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !files.is_empty() {
            self.tabs(window, cx, move |tabs, window, cx| tabs.open(files, window, cx));
        }
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        self.tabs(window, cx, move |tabs, window, cx| tabs.close(id, window, cx));
    }

    /// Goes, whatever is not saved.
    pub(super) fn leave_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        self.tabs(window, cx, move |tabs, window, cx| tabs.gone(id, window, cx));
    }

    pub(super) fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs(window, cx, |tabs, window, cx| tabs.close_all(window, cx));
    }

    pub(super) fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs(window, cx, move |tabs, window, cx| tabs.step(forward, window, cx));
    }

    /// Whether there is nothing in this tab to be kept.
    fn is_free(&self) -> bool {
        self.later.is_none() && matches!(self.state, State::Empty | State::Locked { .. } | State::Trouble(_))
    }

    fn has(&self, file: &Path) -> bool {
        let read = self.path.as_ref().filter(|_| !matches!(self.state, State::Trouble(_)));
        self.later.as_ref().or(read).is_some_and(|own| same(own, file))
    }

    /// Something is on it that has to be dealt with before another tab is seen.
    fn busy(&self) -> bool {
        self.filling.asking || self.presenting.is_some() || self.printing.is_some()
    }

    fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hidden = false;
        self.entitle(window);
        if let Some(file) = self.later.take() {
            self.load(file, window, cx);
        } else if matches!(self.state, State::Empty) && self.covers.is_empty() {
            self.draw_covers(window, cx);
        }
        let focus = if self.filling.asking {
            &self.filling.ask
        } else {
            &self.focus
        };
        focus.focus(window, cx);
        cx.notify();
    }

    /// Out of view, it keeps no picture: they are most of the memory a file takes, and are soon drawn again.
    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remember();
        self.hidden = true;
        self.notice = None;
        self.forget_pages(window, cx);
        self.forget_small(window, cx);
        for (_, cover) in self.covers.drain() {
            if let super::Cover::Drawn(picture) = cover {
                cx.drop_image(picture, Some(window));
            }
        }
    }

    /// In the title bar: the name of the file, or all of them if there are more.
    pub(super) fn strip(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let own = cx.entity_id();
        let name = self.name.clone().unwrap_or_else(|| "Velina".into());
        let tabs = self.tabs.upgrade().filter(|tabs| tabs.read(cx).all.len() > 1);
        let Some(tabs) = tabs else {
            return h_flex()
                .min_w_0()
                .px(u(4.0))
                .child(
                    text(name, 13.0, p.text)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .into_any_element();
        };
        let (all, scroll) = (tabs.read(cx).all.clone(), tabs.read(cx).scroll.clone());
        let chips = all.iter().enumerate().map(|(ix, tab)| {
            let (id, on) = (tab.entity_id(), tab.entity_id() == own);
            // This one is being drawn, and cannot be looked into from outside.
            let (name, unsaved) = if on {
                (name.clone(), self.unsaved(cx))
            } else {
                let tab = tab.read(cx);
                (tab.name.clone().unwrap_or_else(|| "Velina".into()), tab.unsaved(cx))
            };
            self.chip(ix, id, name, unsaved, on, p, cx)
        });
        h_flex()
            .id("files")
            .role(Role::TabList)
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(u(4.0))
            // Room to take the window by.
            .mr(u(40.0))
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .children(chips)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &self,
        ix: usize,
        id: EntityId,
        name: SharedString,
        unsaved: bool,
        on: bool,
        p: Pal,
        cx: &Context<Self>,
    ) -> AnyElement {
        let w = self.words;
        let close = {
            let tabs = self.tabs.clone();
            move |window: &mut Window, cx: &mut App| {
                let tabs = tabs.clone();
                window.defer(cx, move |window, cx| {
                    let _ = tabs.update(cx, |tabs, cx| tabs.close(id, window, cx));
                });
            }
        };
        let middle = close.clone();
        let cross = press(
            look::control(
                ("file-close", ix),
                Role::Button,
                format!("{}: {name}", w.close_tab),
                true,
                p,
            )
            .size(u(20.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(4.0))
            .hover(move |s| s.bg(p.pressed))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(icon("close", 12.0, if on { p.text } else { p.muted })),
            true,
            Some(w.close_tab.into()),
            move |_, window, cx| {
                // Not the tab under it too.
                cx.stop_propagation();
                close(window, cx);
            },
        );
        // Told apart by its shape too, for who does not see the colours well.
        let label: SharedString = if unsaved {
            format!("• {name}").into()
        } else {
            name.clone()
        };
        let app = cx.entity().downgrade();
        press(
            look::control(("file", ix), Role::Tab, name.clone(), true, p)
                .flex_1()
                .min_w(u(72.0))
                .max_w(u(220.0))
                .h(u(28.0))
                .pl(u(10.0))
                .pr(u(4.0))
                .gap(u(4.0))
                .flex()
                .items_center()
                .rounded(u(7.0))
                .border_1()
                .aria_selected(on)
                .map(|s| {
                    if on {
                        s.bg(p.list).border_color(p.line)
                    } else {
                        s.border_color(p.title).hover(move |s| s.bg(p.hover))
                    }
                })
                // Over the bar that moves the window.
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_mouse_up(MouseButton::Middle, move |_, window, cx| middle(window, cx))
                .child(
                    text(label, 12.5, if on { p.text } else { p.muted })
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .child(cross),
            true,
            Some(name),
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.tabs(window, cx, move |tabs, window, cx| tabs.show(ix, window, cx));
                });
            },
        )
    }
}
