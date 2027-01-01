//! The menus: everything there is to do, whatever the width of the window; and the window before anything is opened.

use super::*;
use crate::document;
use crate::look::icon;
use crate::memory::Settings;
use gpui_kit::component::GlobalState;
use gpui_kit::component::input::{Redo, Undo};
use gpui_kit::{FontWeight, Menu, MenuItem, SystemMenuType};
use std::path::Path;

/// The side of a file read lately, in the window with nothing in it, and the room between two.
const TILE: f32 = 152.0;
const BETWEEN: f32 = 16.0;

/// The name of a command without its key, which the menu writes by itself.
pub(super) fn bare(name: &'static str) -> &'static str {
    name.split(" (").next().unwrap_or(name)
}

/// What the menus show of the window: they are made again when any of it changes.
#[derive(Clone, PartialEq)]
pub(super) struct MenuState {
    open: bool,
    text: bool,
    savable: bool,
    unsaved: bool,
    noted: bool,
    pens: bool,
    past: bool,
    ahead: bool,
    zoom: Zoom,
    spread: Spread,
    side: bool,
    tone: Tone,
    recents: Vec<PathBuf>,
}

/// What the bar of a Mac shows now, which is one for all the windows.
struct Shown(MenuState);

impl gpui_kit::Global for Shown {}

/// The bar at the top of the screen of a Mac, before there is a window.
#[cfg(target_os = "macos")]
pub fn menu_bar(cx: &mut App) {
    let state = MenuState {
        open: false,
        text: false,
        savable: false,
        unsaved: false,
        noted: false,
        pens: false,
        past: false,
        ahead: false,
        zoom: Zoom::Width,
        spread: Spread::One,
        side: false,
        tone: cx.global::<Settings>().tone,
        recents: memory::recent(),
    };
    cx.set_menus(menus(&state));
}

fn menus(s: &MenuState) -> Vec<Menu> {
    let w = words();
    let mac = cfg!(target_os = "macos");
    let line = MenuItem::separator;
    let closed = !s.open;
    let mut file = vec![MenuItem::action(bare(w.open), Open)];
    if !s.recents.is_empty() {
        let files = s.recents.iter().enumerate();
        let files = files.map(|(ix, path)| MenuItem::action(file_name(path), OpenRecent(ix)));
        file.push(MenuItem::submenu(Menu::new(w.recents).items(files)));
    }
    file.extend([
        line(),
        MenuItem::action(bare(w.save), Save).disabled(!s.savable || !s.unsaved),
        MenuItem::action(bare(w.form_save), SaveAs).disabled(!s.savable),
        MenuItem::action(w.export, ExportNotes).disabled(!s.noted),
        line(),
        MenuItem::action(bare(w.print), Print).disabled(closed),
        line(),
        MenuItem::action(bare(w.close_tab), CloseTab),
    ]);
    // On a Mac these are in the menu of the program.
    if mac {
        file.push(MenuItem::action(w.close_window, CloseWindow));
    } else {
        file.extend([
            line(),
            MenuItem::action(bare(w.preferences), Preferences),
            line(),
            MenuItem::action(w.quit, Quit),
        ]);
    }
    let tone = |tone: Tone| s.tone == tone;
    let light = Menu::new(w.light).items([
        MenuItem::action(w.light_paper, LightPaper).checked(tone(Tone::ALL[0])),
        MenuItem::action(w.light_sepia, LightSepia).checked(tone(Tone::ALL[1])),
        MenuItem::action(w.light_night, LightNight).checked(tone(Tone::ALL[2])),
        line(),
        MenuItem::action(w.light_next, NextLight),
    ]);
    let mut view = vec![
        MenuItem::action(bare(w.zoom_in), ZoomIn).disabled(closed),
        MenuItem::action(bare(w.zoom_out), ZoomOut).disabled(closed),
        MenuItem::action(bare(w.actual_size), ActualSize)
            .checked(s.open && s.zoom == Zoom::Percent(1.0))
            .disabled(closed),
        MenuItem::action(bare(w.fit_width), FitWidth)
            .checked(s.open && s.zoom == Zoom::Width)
            .disabled(closed),
        MenuItem::action(bare(w.fit_page), FitPage)
            .checked(s.open && s.zoom == Zoom::Page)
            .disabled(closed),
        line(),
        MenuItem::action(bare(w.two_pages), TwoPages)
            .checked(s.spread != Spread::One)
            .disabled(closed),
        MenuItem::action(bare(w.cover), CoverAlone)
            .checked(s.spread == Spread::Cover)
            .disabled(closed || s.spread == Spread::One),
        MenuItem::action(bare(w.side), SidePanel)
            .checked(s.side)
            .disabled(closed),
        line(),
        MenuItem::action(bare(w.turn_left), TurnLeft).disabled(closed),
        MenuItem::action(bare(w.turn_right), TurnRight).disabled(closed),
        MenuItem::submenu(light),
        line(),
    ];
    // The Mac adds full screen by itself.
    if !mac {
        view.push(MenuItem::action(bare(w.full_screen), FullScreen));
    }
    view.push(MenuItem::action(bare(w.present), Present).disabled(closed));
    let mut help = vec![
        MenuItem::action(w.shortcuts, Shortcuts),
        MenuItem::action(w.website, Website),
    ];
    if !mac {
        help.extend([line(), MenuItem::action(w.about, About)]);
    }
    let mut all = Vec::new();
    if mac {
        all.push(Menu::new("Velina").items([
            MenuItem::action(w.about, About),
            line(),
            MenuItem::action(bare(w.preferences), Preferences),
            line(),
            MenuItem::os_submenu(w.services, SystemMenuType::Services),
            line(),
            MenuItem::action(w.hide_app, Hide),
            MenuItem::action(w.hide_others, HideOthers),
            MenuItem::action(w.show_all, ShowAll),
            line(),
            MenuItem::action(w.quit, Quit),
        ]));
    }
    all.extend([
        Menu::new(w.menu_file).items(file),
        Menu::new(w.menu_edit).items([
            MenuItem::action(bare(w.undo), Undo),
            MenuItem::action(w.redo, Redo),
            line(),
            MenuItem::action(w.menu_copy, CopyText),
            line(),
            MenuItem::action(bare(w.find), Find).disabled(!s.text),
            line(),
            MenuItem::action(bare(w.mark), Bookmark).disabled(closed),
            MenuItem::action(bare(w.pens), Pens).checked(s.pens).disabled(!s.text),
            MenuItem::action(w.name_item, NameNotes).disabled(!s.savable),
        ]),
        Menu::new(w.view).items(view),
        Menu::new(w.menu_go).items([
            MenuItem::action(bare(w.back), Back).disabled(!s.past),
            MenuItem::action(bare(w.forward), Forward).disabled(!s.ahead),
            line(),
            MenuItem::action(w.first_page, First).disabled(closed),
            MenuItem::action(w.last_page, Last).disabled(closed),
        ]),
    ]);
    if mac {
        all.push(Menu::new(w.menu_window).items([
            MenuItem::action(w.minimize, Minimize),
            MenuItem::action(w.zoom, ZoomWindow),
            line(),
            MenuItem::action(w.next_tab, NextTab),
            MenuItem::action(w.previous_tab, PreviousTab),
        ]));
    }
    all.push(Menu::new(w.menu_help).items(help));
    all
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

impl Velina {
    fn menu_state(&self, cx: &App) -> MenuState {
        let open = matches!(self.state, State::Open(_));
        MenuState {
            open,
            text: matches!(&self.state, State::Open(doc) if doc.has_text()),
            savable: self.may_save(),
            unsaved: self.unsaved(cx),
            noted: self.has_notes(),
            pens: self.noting.open(),
            past: !self.past.is_empty(),
            ahead: !self.ahead.is_empty(),
            zoom: self.zoom,
            spread: self.spread,
            side: self.side.is_some(),
            tone: cx.global::<Settings>().tone,
            recents: self.recents.clone(),
        }
    }

    /// Makes the menus again when what they show has changed: the ones of the window, or those of the Mac for the
    /// window in front.
    pub(super) fn sync_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.menu_state(cx);
        if cfg!(target_os = "macos") {
            if !window.is_window_active() || cx.try_global::<Shown>().is_some_and(|shown| shown.0 == state) {
                return;
            }
            cx.set_global(Shown(state.clone()));
            cx.defer(move |cx| cx.set_menus(menus(&state)));
        } else {
            if self.menu_state.as_ref() == Some(&state) {
                return;
            }
            self.menu_state = Some(state.clone());
            let bar = self.menu.clone();
            // Each bar keeps its own copy, made now: the next window may leave others there.
            window.defer(cx, move |_, cx| {
                let menus = menus(&state).into_iter().map(Menu::owned).collect();
                GlobalState::global_mut(cx).set_app_menus(menus);
                bar.update(cx, |bar, cx| bar.reload(cx));
            });
        }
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
