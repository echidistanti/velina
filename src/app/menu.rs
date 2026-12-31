//! The menu at the end of the toolbar: everything there is to do, whatever the width of the window; and the window
//! before anything is opened.

use super::*;
use crate::look::icon;
use crate::memory::Settings;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Undo;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::{Anchor, FontWeight, WeakEntity};
use std::path::Path;

/// The sizes of the text of the window, in hundredths.
const TEXTS: [u32; 6] = [90, 100, 115, 130, 150, 200];

/// The name of a command without its key, which the menu writes by itself.
fn bare(name: &'static str) -> &'static str {
    name.split(" (").next().unwrap_or(name)
}

fn file_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
        .into()
}

/// Changes the settings in every window, and writes them down.
pub(super) fn set(change: impl FnOnce(&mut Settings), cx: &mut App) {
    let settings = memory::change_settings(change).unwrap_or_else(|(settings, e)| {
        eprintln!("Velina: cannot remember the settings: {e}");
        settings
    });
    look::apply(look::system_dark(cx), settings.text as f32 / 100.0, cx);
    cx.set_global(settings);
    cx.refresh_windows();
}

fn recent(menu: PopupMenu, files: &[PathBuf], app: &WeakEntity<Velina>) -> PopupMenu {
    files.iter().fold(menu, |menu, path| {
        let (path, app) = (path.clone(), app.clone());
        menu.item(PopupMenuItem::new(file_name(&path)).on_click(move |_, window, cx| {
            // Nothing to do if the window is already gone.
            let _ = app.update(cx, |app, cx| app.take(vec![path.clone()], window, cx));
        }))
    })
}

impl Velina {
    pub(super) fn more(&self, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let open = matches!(self.state, State::Open(_));
        let (savable, unsaved, undo) = (self.may_save(), self.unsaved(cx), self.may_undo());
        let (tools, noted) = (self.noting.open(), self.has_notes());
        let text_too = matches!(&self.state, State::Open(doc) if doc.has_text());
        let (zoom, spread, side) = (self.zoom, self.spread, self.side.is_some());
        let (past, ahead) = (!self.past.is_empty(), !self.ahead.is_empty());
        let (files, focus, app) = (self.recents.clone(), self.focus.clone(), cx.entity().downgrade());
        Button::new("more")
            .accessibility_label(w.more)
            .tooltip(w.more)
            .ghost()
            .w(u(28.0))
            .h(u(28.0))
            // The library leaves room for words, and the icon would be squeezed.
            .p_0()
            .flex_shrink_0()
            .child(icon("more", 18.0, p.text))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                let now = cx.global::<Settings>().clone();
                // As tall as the window has room for under the toolbar.
                let room = window.viewport_size().height - px(look::SHADOW) - window.rem_size() * 5.5;
                let menu = menu.action_context(focus.clone()).scrollable(true).max_h(room);
                let mut menu = menu.menu(bare(w.open), Box::new(Open));
                if !files.is_empty() {
                    let (files, app) = (files.clone(), app.clone());
                    menu = menu.submenu(w.recents, window, cx, move |menu, _, _| recent(menu, &files, &app));
                }
                if savable {
                    menu = menu
                        .menu_with_enable(bare(w.save), Box::new(Save), unsaved)
                        .menu(bare(w.form_save), Box::new(SaveAs))
                        .menu_with_enable(bare(w.undo), Box::new(Undo), undo)
                        .submenu(w.notes, window, cx, move |menu, _, _| {
                            menu.menu_with_check(bare(w.pens), tools, Box::new(Pens))
                                .menu_with_enable(w.export, Box::new(ExportNotes), noted)
                                .separator()
                                .menu(w.name_item, Box::new(NameNotes))
                        });
                }
                if open {
                    menu = menu
                        .separator()
                        .menu_with_enable(bare(w.back), Box::new(Back), past)
                        .menu_with_enable(bare(w.forward), Box::new(Forward), ahead)
                        .menu_with_enable(bare(w.find), Box::new(Find), text_too)
                        .separator()
                        // A menu with a mark opens on that, and not from the top, where it does not fit in the window:
                        // the ones with marks are all in menus of their own.
                        .submenu(w.zoom, window, cx, move |menu, _, _| {
                            menu.menu(bare(w.zoom_in), Box::new(ZoomIn))
                                .menu(bare(w.zoom_out), Box::new(ZoomOut))
                                .separator()
                                .menu_with_check(bare(w.fit_width), zoom == Zoom::Width, Box::new(FitWidth))
                                .menu_with_check(bare(w.fit_page), zoom == Zoom::Page, Box::new(FitPage))
                                .menu_with_check(bare(w.actual_size), zoom == Zoom::Percent(1.0), Box::new(ActualSize))
                        })
                        .submenu(w.view, window, cx, move |menu, _, _| {
                            menu.menu_with_check(bare(w.two_pages), spread != Spread::One, Box::new(TwoPages))
                                .menu_with_check_and_disabled(
                                    bare(w.cover),
                                    spread == Spread::Cover,
                                    Box::new(CoverAlone),
                                    spread == Spread::One,
                                )
                                .separator()
                                .menu_with_check(bare(w.side), side, Box::new(SidePanel))
                        })
                        .menu(bare(w.turn_left), Box::new(TurnLeft))
                        .menu(bare(w.turn_right), Box::new(TurnRight))
                        .separator()
                        .menu(bare(w.full_screen), Box::new(FullScreen))
                        .menu(bare(w.present), Box::new(Present));
                }
                menu.separator()
                    .submenu(w.light, window, cx, move |menu, _, _| {
                        let names = [w.light_paper, w.light_sepia, w.light_night];
                        let menu = Tone::ALL.into_iter().zip(names).fold(menu, |menu, (tone, name)| {
                            menu.item(
                                PopupMenuItem::new(name)
                                    .checked(tone == now.tone)
                                    .on_click(move |_, _, cx| set(|s| s.tone = tone, cx)),
                            )
                        });
                        menu.separator().menu(w.light_next, Box::new(NextLight))
                    })
                    .submenu(w.text_size, window, cx, move |menu, _, _| {
                        TEXTS.into_iter().fold(menu, |menu, size| {
                            menu.item(
                                PopupMenuItem::new(format!("{size}%"))
                                    .checked(size == now.text)
                                    .on_click(move |_, _, cx| set(|s| s.text = size, cx)),
                            )
                        })
                    })
            })
            .into_any_element()
    }

    /// The window with nothing in it, or with what went wrong: how to open a file, and the last ones read.
    pub(super) fn empty(&self, trouble: Option<SharedString>, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let app = cx.entity().downgrade();
        let open = look::primary(
            "empty-open",
            bare(w.open),
            Some(w.open.into()),
            p,
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.choose(window, cx));
            },
        );
        let files = self.recents.iter().enumerate().map(|(ix, path)| {
            let (app, file) = (cx.entity().downgrade(), path.clone());
            let name = file_name(path);
            let folder = path
                .parent()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            press(
                look::control(("recent", ix), Role::Button, name.clone(), true, p)
                    .w_full()
                    .px(u(10.0))
                    .py(u(6.0))
                    .rounded(u(8.0))
                    .hover(move |s| s.bg(p.hover))
                    .child(
                        text(name, 14.0, p.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    )
                    .child(
                        text(folder, 12.0, p.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    ),
                true,
                None,
                move |_, window, cx| {
                    let _ = app.update(cx, |app, cx| app.take(vec![file.clone()], window, cx));
                },
            )
        });
        let (words, ink) = match trouble {
            Some(why) => (why, p.warn),
            None => (w.empty.into(), p.text),
        };
        v_flex()
            .id("empty")
            .size_full()
            .overflow_y_scroll()
            .items_center()
            .p(u(MARGIN))
            .child(div().flex_1())
            .child(icon("open", 44.0, p.edge))
            .child(text(words, 16.0, ink).mt(u(12.0)).mb(u(16.0)).text_center())
            .child(open)
            .when(!self.recents.is_empty(), |s| {
                s.child(
                    v_flex()
                        .mt(u(32.0))
                        .w_full()
                        .max_w(u(420.0))
                        .child(
                            text(w.recents, 12.0, p.muted)
                                .font_weight(FontWeight::SEMIBOLD)
                                .px(u(10.0))
                                .pb(u(4.0)),
                        )
                        .children(files),
                )
            })
            .child(div().flex_1())
            .into_any_element()
    }

    /// For a moment, over the page: what the keys do now that the toolbar is gone, or about to go.
    pub(super) fn tell(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.told += 1;
        let this_one = self.told;
        self.notice = Some(what.into());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3500)).await;
            // The window may be gone, or be saying something else.
            let _ = this.update(cx, |app, cx| {
                if app.told == this_one {
                    app.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn notice(&self, p: Pal) -> Option<AnyElement> {
        let words = self.notice.clone()?;
        Some(
            div()
                .absolute()
                .bottom(u(32.0))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(u(16.0))
                        .py(u(8.0))
                        .mx(u(16.0))
                        .rounded(u(18.0))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.line)
                        .shadow_lg()
                        .child(text(words, 14.0, p.text).text_center()),
                )
                .into_any_element(),
        )
    }

    /// Notes where the reader is before a jump, to be able to go back there.
    pub(super) fn leave(&mut self) {
        if let Some(spot) = self.spot()
            && self.past.last() != Some(&spot)
        {
            self.past.push(spot);
            // Enough steps back for anybody.
            if self.past.len() > 100 {
                self.past.remove(0);
            }
        }
        self.ahead.clear();
    }

    fn spot(&self) -> Option<(usize, f32)> {
        self.place().map(|place| (place.page, place.into))
    }

    pub(super) fn go_back(&mut self, back: bool, cx: &mut Context<Self>) {
        let here = self.spot();
        let from = if back { &mut self.past } else { &mut self.ahead };
        // The place one is in already is not a step.
        while from.last().is_some_and(|spot| Some(*spot) == here) {
            from.pop();
        }
        let Some((page, into)) = from.pop() else {
            return;
        };
        let to = if back { &mut self.ahead } else { &mut self.past };
        to.extend(here);
        let tall = self.size(page).1 + px(GAP);
        self.list.scroll_to(ListOffset {
            item_ix: self.rows.of(page),
            offset_in_item: tall * into,
        });
        cx.notify();
    }
}
