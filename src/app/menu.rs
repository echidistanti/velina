//! The menu at the end of the toolbar: everything there is to do, whatever the width of the window; and the window
//! before anything is opened.

use super::*;
use crate::document;
use crate::look::{Accent, Mode, icon};
use crate::memory::Settings;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Undo;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::{Anchor, FontWeight};
#[cfg(target_os = "macos")]
use gpui_kit::{Menu, MenuItem, SystemMenuType, component::input::Redo};
use std::path::Path;

/// The side of a file read lately, in the window with nothing in it, and the room between two.
const TILE: f32 = 152.0;
const BETWEEN: f32 = 16.0;

/// The sizes of the text of the window, in hundredths.
const TEXTS: [u32; 6] = [90, 100, 115, 130, 150, 200];

/// The name of a command without its key, which the menu writes by itself.
fn bare(name: &'static str) -> &'static str {
    name.split(" (").next().unwrap_or(name)
}

/// The bar at the top of the screen of a Mac: the system leaves what is there to do now, and turns the rest off.
#[cfg(target_os = "macos")]
pub fn menu_bar(cx: &mut App) {
    let w = words();
    let line = MenuItem::separator;
    cx.set_menus([
        Menu::new("Velina").items([
            MenuItem::os_submenu(w.services, SystemMenuType::Services),
            line(),
            MenuItem::action(w.hide_app, Hide),
            MenuItem::action(w.hide_others, HideOthers),
            MenuItem::action(w.show_all, ShowAll),
            line(),
            MenuItem::action(w.quit, Quit),
        ]),
        Menu::new(w.menu_file).items([
            MenuItem::action(bare(w.open), Open),
            line(),
            MenuItem::action(bare(w.close_tab), CloseTab),
            MenuItem::action(w.close_window, CloseWindow),
            MenuItem::action(bare(w.save), Save),
            MenuItem::action(bare(w.form_save), SaveAs),
            MenuItem::action(w.export, ExportNotes),
            line(),
            MenuItem::action(bare(w.print), Print),
        ]),
        Menu::new(w.menu_edit).items([
            MenuItem::action(bare(w.undo), Undo),
            MenuItem::action(w.redo, Redo),
            line(),
            MenuItem::action(w.menu_copy, CopyText),
            line(),
            MenuItem::action(bare(w.find), Find),
            line(),
            MenuItem::action(bare(w.mark), Bookmark),
            MenuItem::action(bare(w.pens), Pens),
            MenuItem::action(w.name_item, NameNotes),
        ]),
        Menu::new(w.view).items([
            MenuItem::action(bare(w.zoom_in), ZoomIn),
            MenuItem::action(bare(w.zoom_out), ZoomOut),
            MenuItem::action(bare(w.actual_size), ActualSize),
            MenuItem::action(bare(w.fit_width), FitWidth),
            MenuItem::action(bare(w.fit_page), FitPage),
            line(),
            MenuItem::action(bare(w.two_pages), TwoPages),
            MenuItem::action(bare(w.cover), CoverAlone),
            MenuItem::action(bare(w.side), SidePanel),
            line(),
            MenuItem::action(bare(w.turn_left), TurnLeft),
            MenuItem::action(bare(w.turn_right), TurnRight),
            MenuItem::action(w.light_next, NextLight),
            line(),
            // The system adds full screen by itself.
            MenuItem::action(bare(w.present), Present),
        ]),
        Menu::new(w.menu_go).items([
            MenuItem::action(bare(w.back), Back),
            MenuItem::action(bare(w.forward), Forward),
            line(),
            MenuItem::action(w.first_page, First),
            MenuItem::action(w.last_page, Last),
        ]),
    ]);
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
    let (settings, trouble) = memory::change_settings(change);
    if let Some(e) = trouble {
        eprintln!("Velina: cannot remember the settings: {e}");
    }
    look::apply(&settings, cx);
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
                        .menu(bare(w.print), Box::new(Print))
                        .separator()
                        .menu_with_enable(bare(w.back), Box::new(Back), past)
                        .menu_with_enable(bare(w.forward), Box::new(Forward), ahead)
                        .menu_with_enable(bare(w.find), Box::new(Find), text_too)
                        .menu(bare(w.mark), Box::new(Bookmark))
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
                    .submenu(w.options, window, cx, move |menu, _, _| {
                        let tabs = PopupMenuItem::new(w.tabs)
                            .checked(now.tabs)
                            .on_click(move |_, _, cx| set(|s| s.tabs = !s.tabs, cx));
                        let menu = menu.item(tabs).separator().label(w.mode);
                        let names = [w.mode_system, w.mode_light, w.mode_dark];
                        let menu = Mode::ALL.into_iter().zip(names).fold(menu, |menu, (mode, name)| {
                            menu.item(
                                PopupMenuItem::new(name)
                                    .checked(mode == now.mode)
                                    .on_click(move |_, _, cx| set(|s| s.mode = mode, cx)),
                            )
                        });
                        let menu = menu.separator().label(w.accent);
                        Accent::ALL
                            .into_iter()
                            .zip(w.accents.split(' '))
                            .fold(menu, |menu, (accent, name)| {
                                menu.item(
                                    PopupMenuItem::element(move |_, _| {
                                        let sample = div().size(u(12.0)).rounded_full().bg(accent.sample());
                                        h_flex().gap(u(8.0)).child(sample).child(name)
                                    })
                                    .accessibility_label(name)
                                    .checked(accent == now.accent)
                                    .on_click(move |_, _, cx| set(|s| s.accent = accent, cx)),
                                )
                            })
                    })
            })
            .into_any_element()
    }

    /// Draws the first pages of the last files read, one after the other.
    pub(super) fn draw_covers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (files, width) = (self.recents.clone(), (TILE * window.scale_factor() * 1.2) as u32);
        let (out, covers) = async_channel::unbounded();
        std::thread::spawn(move || {
            for path in files {
                let cover = document::cover(&path, width);
                // Nobody waits for them any more.
                if out.send_blocking((path, cover)).is_err() {
                    return;
                }
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok((path, cover)) = covers.recv().await {
                let going = this.update(cx, |app, cx| {
                    let empty = matches!(app.state, State::Empty | State::Trouble(_));
                    if empty {
                        app.covers.insert(path, cover);
                        cx.notify();
                    }
                    empty
                });
                if !matches!(going, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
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
        let files = self.recents.iter().enumerate();
        let files: Vec<AnyElement> = files.map(|(ix, path)| self.tile(ix, path, p, cx)).collect();
        let (words, ink) = match trouble {
            Some(why) => (why, p.warn),
            None => (w.empty.into(), p.text),
        };
        let wide = 3.0 * TILE + 2.0 * BETWEEN;
        v_flex()
            .id("empty")
            .size_full()
            .overflow_y_scroll()
            .items_center()
            .p(u(MARGIN))
            .child(div().flex_1())
            .child(
                v_flex()
                    .flex_shrink_0()
                    .w_full()
                    .max_w(u(wide))
                    .items_center()
                    .py(u(20.0))
                    .rounded(u(18.0))
                    .border_2()
                    .border_dashed()
                    .border_color(p.edge.opacity(0.6))
                    .bg(p.panel)
                    .child(icon("drop", 100.0, p.accent))
                    .child(text(words, 18.0, ink).mt(u(12.0)).mb(u(18.0)).px(u(16.0)).text_center())
                    .child(open),
            )
            .when(!files.is_empty(), |s| {
                s.child(
                    v_flex()
                        .flex_shrink_0()
                        .mt(u(22.0))
                        .w_full()
                        .max_w(u(wide))
                        .child(
                            text(w.recents, 13.0, p.muted)
                                .font_weight(FontWeight::SEMIBOLD)
                                .pb(u(10.0)),
                        )
                        .child(div().flex().flex_wrap().gap(u(BETWEEN)).children(files)),
                )
            })
            .child(div().flex_1())
            .into_any_element()
    }

    /// One of the last files read: the top of its first page, and its name.
    fn tile(&self, ix: usize, path: &Path, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let (app, file, name) = (cx.entity().downgrade(), path.to_owned(), file_name(path));
        let sheet = div()
            .size(u(TILE))
            .flex()
            .justify_center()
            .overflow_hidden()
            .rounded(u(8.0))
            .border_1()
            .border_color(p.line)
            .bg(p.list);
        let blank = |image: &'static str| {
            let middle = div().size_full().flex().items_center().justify_center();
            middle.child(icon(image, 40.0, p.edge))
        };
        let sheet = match self.covers.get(path) {
            Some(Cover::Drawn(picture)) => {
                let size = picture.size(0);
                let tall = size.height.0 as f32 / (size.width.0 as f32).max(1.0);
                // It fills the square: a page shows its top, a wide one its middle.
                let (wide, tall) = if tall >= 1.0 {
                    (1.0, tall)
                } else {
                    (1.0 / tall.max(0.1), 1.0)
                };
                let picture = img(picture.clone()).flex_shrink_0();
                sheet.child(picture.w(u(TILE * wide)).h(u(TILE * tall)))
            }
            Some(Cover::Locked) => sheet.child(blank("lock")),
            _ => sheet.child(blank("open")),
        };
        press(
            look::control(("recent", ix), Role::Button, name.clone(), true, p)
                .w(u(TILE))
                .flex()
                .flex_col()
                .gap(u(6.0))
                .rounded(u(8.0))
                .hover(move |s| s.bg(p.hover))
                .child(sheet)
                .child(
                    text(name, 12.5, p.text)
                        .w_full()
                        .px(u(4.0))
                        .pb(u(6.0))
                        .text_center()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                ),
            true,
            // The whole name, and where it is.
            Some(path.to_string_lossy().into_owned().into()),
            move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.take(vec![file.clone()], window, cx));
            },
        )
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
