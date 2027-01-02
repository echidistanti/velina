//! The row of tools under the title: open, pages, zoom and finding. Round buttons, the ones of a kind joined in one; what
//! there is no room for goes to a menu at the end.

use super::{
    Back, FindNext, FindPrevious, FitPage, FitWidth, Pens, Print, State, TwoPages, Velina, ZoomIn, ZoomOut, menu,
};
use crate::look::{self, Pal, icon, press, text, u};
use crate::spread::Spread;
use crate::zoom::Zoom;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, Anchor, AnyElement, Context, Div, Focusable, MouseButton, Role, SharedString, Toggled, Window, div, px,
};

/// The width each group takes, in the order they are given up last: zoom buttons, arrows of the search, notes, fit, print,
/// two pages and going back. One not wanted takes none.
const GROUPS: usize = 7;
/// The button of the menu for the rest, with the room before it.
const MORE: f32 = 44.0;

/// Which of the groups there is room for, and whether the menu for the rest is needed.
fn fit(room: f32, wants: [f32; GROUPS]) -> ([bool; GROUPS], bool) {
    if wants.iter().sum::<f32>() <= room {
        return ([true; GROUPS], false);
    }
    let mut left = room - MORE;
    let mut full = false;
    let shown = wants.map(|width| {
        // After the first left out, those after it go too: the row does not shuffle as the window narrows.
        full |= width > left;
        if !full {
            left -= width;
        }
        !full || width == 0.0
    });
    (shown, true)
}

impl Velina {
    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = look::pal(cx);
        let w = self.words;
        // As if the text of the window were at its own size: bigger, it leaves less room.
        let wide = f32::from(window.viewport_size().width) * (16.0 / f32::from(window.rem_size())) - look::SHADOW;
        let row = h_flex()
            .flex_shrink_0()
            .w_full()
            .h(u(58.0))
            .px(u(12.0))
            .gap(u(4.0))
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line);
        let State::Open(doc) = &self.state else {
            return row.child(self.open_button(true, p, cx)).into_any_element();
        };
        let pages = doc.pages.len();
        let text_too = doc.has_text();
        let here = (self.page_seen() + 1).min(pages);
        // The field follows the reading, unless one is writing in it.
        if !Focusable::focus_handle(self.page_field.read(cx), cx).is_focused(window) {
            let number = here.to_string();
            if self.page_field.read(cx).value().as_ref() != number {
                self.page_field.update(cx, |f, cx| f.set_value(number, window, cx));
            }
        }
        let searching = text_too && !self.reading.query.is_empty();
        let named = wide >= 560.0;
        let find = if wide >= 1100.0 { 170.0 } else { 150.0 };
        let unsaved = self.unsaved(cx);
        // What is always there: side, open, pages, zoom in use, search and the room between them.
        let base = 24.0
            + 54.0
            + if named { 84.0 } else { 44.0 }
            + 180.0
            + 65.0
            + 8.0
            + if text_too { find + 4.0 } else { 0.0 }
            + if searching { 50.0 } else { 0.0 }
            + if unsaved { 44.0 } else { 0.0 };
        let want = |wanted: bool, width: f32| if wanted { width } else { 0.0 };
        let past = !self.past.is_empty();
        let (shown, more) = fit(
            wide - base,
            [
                76.0,
                want(searching, 74.0),
                want(text_too, 44.0),
                95.0,
                44.0,
                49.0,
                want(past, 44.0),
            ],
        );
        let [zoom, arrows, pens, fitting, print, two, back] = shown;
        let line = || div().w(px(1.0)).h(u(22.0)).mx(u(2.0)).bg(p.line).flex_shrink_0();
        let field = Input::new(&self.page_field)
            .aria_label(w.page)
            .px(u(6.0))
            .py(px(0.0))
            .rounded(px(10.0))
            .bg(p.field)
            .text_size(u(14.0));
        let percent: SharedString = format!("{:.0}%", self.scale_now() * 100.0).into();
        let turned = capsule(p)
            .child(self.pill(
                "previous-page",
                "previous",
                w.previous_page,
                None,
                true,
                p,
                cx,
                |app, _, cx| app.turn_page(false, cx),
            ))
            .child(div().w(u(44.0)).flex_shrink_0().child(Styled::h(field, u(34.0))))
            .child(text(format!("/ {pages}"), 13.0, p.muted).px(u(6.0)).flex_shrink_0())
            .child(
                self.pill("next-page", "next", w.next_page, None, true, p, cx, |app, _, cx| {
                    app.turn_page(true, cx)
                }),
            );
        let zooming = capsule(p)
            .when(zoom, |s| {
                s.child(
                    self.pill("zoom-out", "zoom-out", w.zoom_out, None, true, p, cx, |app, _, cx| {
                        app.zoom_step(false, cx)
                    }),
                )
            })
            .child(self.percent(percent, p, cx))
            .when(zoom, |s| {
                s.child(
                    self.pill("zoom-in", "zoom-in", w.zoom_in, None, true, p, cx, |app, _, cx| {
                        app.zoom_step(true, cx)
                    }),
                )
            });
        row.child(self.pill(
            "side",
            "side",
            w.side,
            Some(self.side.is_some()),
            false,
            p,
            cx,
            |app, _, cx| app.toggle_side(cx),
        ))
        .child(div().w(u(6.0)).flex_shrink_0())
        .child(self.open_button(named, p, cx))
        .when(print, |row| {
            row.child(
                self.pill("print", "print", w.print, None, false, p, cx, |app, window, cx| {
                    app.open_print(window, cx)
                }),
            )
        })
        .child(line())
        .child(turned)
        .child(line())
        .child(zooming)
        .when(fitting, |row| {
            row.child(line()).child(
                capsule(p)
                    .child(self.pill(
                        "fit-width",
                        "fit-width",
                        w.fit_width,
                        Some(self.zoom == Zoom::Width),
                        true,
                        p,
                        cx,
                        |app, _, cx| app.set_zoom(Zoom::Width, cx),
                    ))
                    .child(self.pill(
                        "fit-page",
                        "fit-page",
                        w.fit_page,
                        Some(self.zoom == Zoom::Page),
                        true,
                        p,
                        cx,
                        |app, _, cx| app.set_zoom(Zoom::Page, cx),
                    )),
            )
        })
        .when(two, |row| {
            row.child(line()).child(self.pill(
                "two-pages",
                "two-pages",
                w.two_pages,
                Some(self.spread != Spread::One),
                false,
                p,
                cx,
                |app, _, cx| app.toggle_spread(cx),
            ))
        })
        .child(div().flex_1().min_w(u(4.0)))
        .when(past && back, |row| {
            row.child(self.pill("back", "back", w.back, None, false, p, cx, |app, _, cx| {
                app.go_back(true, cx)
            }))
        })
        .children(self.save_button(wide >= 1150.0, p, cx))
        .when(text_too && pens, |row| {
            row.child(self.pill(
                "pens",
                "pencil",
                w.pens,
                Some(self.noting.open()),
                false,
                p,
                cx,
                |app, window, cx| app.toggle_pens(window, cx),
            ))
        })
        .when(text_too, |row| {
            row.child(self.find_box(searching && arrows, find, p, cx))
        })
        .when(more, |row| {
            // Each with whether it is wanted at all.
            let rest: Vec<(bool, &'static str, Box<dyn Action>)> = vec![
                (!zoom, w.zoom_in, Box::new(ZoomIn)),
                (!zoom, w.zoom_out, Box::new(ZoomOut)),
                (searching && !arrows, w.previous, Box::new(FindPrevious)),
                (searching && !arrows, w.next, Box::new(FindNext)),
                (text_too && !pens, w.pens, Box::new(Pens)),
                (!fitting, w.fit_width, Box::new(FitWidth)),
                (!fitting, w.fit_page, Box::new(FitPage)),
                (!print, w.print, Box::new(Print)),
                (!two, w.two_pages, Box::new(TwoPages)),
                (past && !back, w.back, Box::new(Back)),
            ];
            let rest = rest
                .into_iter()
                .filter(|(wanted, ..)| *wanted)
                .map(|(_, name, action)| (menu::bare(name), action))
                .collect();
            row.child(self.more(rest, p))
        })
        .into_any_element()
    }

    /// The one button with its name beside the icon, where there is room for it.
    fn open_button(&self, named: bool, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let name = self.words.open;
        let app = cx.entity().downgrade();
        press(
            look::control("open", Role::Button, name, true, p)
                .h(u(34.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(u(7.0))
                .map(|s| if named { s.pl(u(11.0)).pr(u(14.0)) } else { s.w(u(40.0)) })
                .rounded_full()
                .bg(p.soft)
                .hover(move |s| s.bg(p.soft_hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(icon("open", 18.0, p.text))
                .when(named, |s| {
                    s.child(text(menu::bare(name), 14.5, p.text).whitespace_nowrap())
                }),
            true,
            Some(name.into()),
            move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| app.choose(window, cx));
            },
        )
    }

    /// The commands there is no room for.
    fn more(&self, rest: Vec<(&'static str, Box<dyn Action>)>, p: Pal) -> AnyElement {
        let name = self.words.more;
        let focus = self.focus.clone();
        let button = Button::new("more")
            .accessibility_label(name)
            .tooltip(name)
            .ghost()
            // Round under the pointer too, as the ground it lies on.
            .rounded(px(999.0))
            .w(u(40.0))
            .h(u(34.0))
            // The library leaves room for words, and the icon would be squeezed.
            .p_0()
            .child(icon("more", 18.0, p.text))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                rest.iter()
                    .fold(menu.action_context(focus.clone()), |menu, (name, action)| {
                        menu.menu(*name, action.boxed_clone())
                    })
            });
        div()
            .flex_shrink_0()
            .rounded_full()
            .bg(p.soft)
            .child(button)
            .into_any_element()
    }

    /// A round button with an icon alone, named by its tip. `on` is for the ones that stay pressed, `joined` for one in a
    /// group, which has the ground already.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pill(
        &self,
        id: &'static str,
        image: &'static str,
        name: &'static str,
        on: Option<bool>,
        joined: bool,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        let held = on == Some(true);
        press(
            look::control(id, Role::Button, name, true, p)
                .w(u(if joined { 36.0 } else { 40.0 }))
                .h(u(if joined { 32.0 } else { 34.0 }))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when_some(on, |s, on| {
                    s.aria_toggled(if on { Toggled::True } else { Toggled::False })
                })
                .when(!joined, |s| s.bg(p.soft))
                // Told by its shape too, not only by its colour.
                .when(held, |s| s.bg(p.dim).border_1().border_color(p.accent))
                .hover(move |s| s.bg(p.soft_hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(icon(image, 18.0, if held { p.accent } else { p.text })),
            true,
            Some(name.into()),
            move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| act(app, window, cx));
            },
        )
    }

    /// A small flat button, for the bar of the tools of the notes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tool(
        &self,
        id: &'static str,
        image: &'static str,
        name: &'static str,
        on: Option<bool>,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        let held = on == Some(true);
        press(
            look::control(id, Role::Button, name, true, p)
                .size(u(28.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when_some(on, |s, on| {
                    s.aria_toggled(if on { Toggled::True } else { Toggled::False })
                })
                // Told by its shape too, not only by its colour.
                .when(held, |s| s.bg(p.dim).border_1().border_color(p.accent))
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(icon(image, 18.0, if held { p.accent } else { p.text })),
            true,
            Some(name.into()),
            move |_, window, cx| {
                // Nothing to do if the window is already gone.
                let _ = app.update(cx, |app, cx| act(app, window, cx));
            },
        )
    }

    /// The zoom in use; pressing it goes back to the true size.
    fn percent(&self, label: SharedString, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let name = self.words.actual_size;
        let app = cx.entity().downgrade();
        press(
            look::control("actual-size", Role::Button, name, true, p)
                .h(u(32.0))
                .min_w(u(52.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .hover(move |s| s.bg(p.soft_hover))
                .child(text(label, 14.0, p.text)),
            true,
            Some(name.into()),
            move |_, _, cx| {
                let _ = app.update(cx, |app, cx| app.set_zoom(Zoom::Percent(1.0), cx));
            },
        )
    }
}

/// The ground of the buttons joined in one.
fn capsule(p: Pal) -> Div {
    h_flex().h(u(34.0)).px(u(1.0)).flex_shrink_0().rounded_full().bg(p.soft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_no_room_goes_from_the_end() {
        let wants = [76.0, 0.0, 44.0, 95.0, 44.0, 49.0, 0.0];
        assert_eq!(fit(308.0, wants), ([true; GROUPS], false));
        // The button for the rest needs room too.
        let (shown, more) = fit(250.0, wants);
        assert!(more);
        assert_eq!(shown, [true, true, true, false, false, false, true]);
    }
}
