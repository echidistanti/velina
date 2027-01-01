//! The row of tools under the title: open, pages, zoom and finding.

use super::{State, Velina};
use crate::look::{self, Pal, icon, press, text, u};
use crate::spread::Spread;
use crate::zoom::Zoom;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Focusable, MouseButton, Role, SharedString, Toggled, Window, div, px};

impl Velina {
    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = look::pal(cx);
        let w = self.words;
        let row = h_flex()
            .flex_shrink_0()
            .w_full()
            .h(u(40.0))
            .px(u(8.0))
            .gap(u(2.0))
            .bg(p.title)
            .border_b_1()
            .border_color(p.line)
            .child(self.tool("open", "open", w.open, None, p, cx, |app, window, cx| {
                app.choose(window, cx)
            }));
        let State::Open(doc) = &self.state else {
            return row.child(div().flex_1()).child(self.more(p, cx)).into_any_element();
        };
        let pages = doc.pages.len();
        let here = (self.page_seen() + 1).min(pages);
        // The field follows the reading, unless one is writing in it.
        if !Focusable::focus_handle(self.page_field.read(cx), cx).is_focused(window) {
            let number = here.to_string();
            if self.page_field.read(cx).value().as_ref() != number {
                self.page_field.update(cx, |f, cx| f.set_value(number, window, cx));
            }
        }
        // As if the text of the window were at its own size: bigger, it leaves less room.
        let wide = window.viewport_size().width * (16.0 / f32::from(window.rem_size()));
        let line = || div().w(px(1.0)).h(u(20.0)).mx(u(6.0)).bg(p.line).flex_shrink_0();
        let field = Input::new(&self.page_field)
            .aria_label(w.page)
            .px(u(6.0))
            .py(px(0.0))
            .rounded(px(6.0))
            .bg(p.field)
            .text_size(u(13.0));
        let percent: SharedString = format!("{:.0}%", self.scale_now() * 100.0).into();
        row.child(self.tool(
            "side",
            "side",
            w.side,
            Some(self.side.is_some()),
            p,
            cx,
            |app, _, cx| app.toggle_side(cx),
        ))
        // In a narrow window it is in the menu.
        .when(wide >= px(890.0), |row| {
            row.child(self.tool("print", "print", w.print, None, p, cx, |app, window, cx| {
                app.open_print(window, cx)
            }))
        })
        .child(line())
        .child(self.tool(
            "previous-page",
            "previous",
            w.previous_page,
            None,
            p,
            cx,
            |app, _, cx| app.turn_page(false, cx),
        ))
        .child(div().w(u(44.0)).flex_shrink_0().child(Styled::h(field, u(28.0))))
        .child(text(format!("/ {pages}"), 13.0, p.muted).px(u(4.0)).flex_shrink_0())
        .child(self.tool("next-page", "next", w.next_page, None, p, cx, |app, _, cx| {
            app.turn_page(true, cx)
        }))
        .when(wide >= px(730.0), |row| {
            row.child(self.tool(
                "bookmark",
                "bookmark",
                w.mark,
                Some(self.mark_here().is_some()),
                p,
                cx,
                |app, _, cx| app.toggle_mark(cx),
            ))
        })
        .child(line())
        .when(wide >= px(640.0), |row| {
            row.child(
                self.tool("zoom-out", "zoom-out", w.zoom_out, None, p, cx, |app, _, cx| {
                    app.zoom_step(false, cx)
                }),
            )
        })
        .child(self.percent(percent, p, cx))
        .when(wide >= px(640.0), |row| {
            row.child(self.tool("zoom-in", "zoom-in", w.zoom_in, None, p, cx, |app, _, cx| {
                app.zoom_step(true, cx)
            }))
        })
        // In a narrow window these are in the menu.
        .when(wide >= px(820.0), |row| {
            row.child(line())
                .child(self.tool(
                    "fit-width",
                    "fit-width",
                    w.fit_width,
                    Some(self.zoom == Zoom::Width),
                    p,
                    cx,
                    |app, _, cx| app.set_zoom(Zoom::Width, cx),
                ))
                .child(self.tool(
                    "fit-page",
                    "fit-page",
                    w.fit_page,
                    Some(self.zoom == Zoom::Page),
                    p,
                    cx,
                    |app, _, cx| app.set_zoom(Zoom::Page, cx),
                ))
        })
        .when(wide >= px(920.0), |row| {
            row.child(line())
                .child(self.tool(
                    "two-pages",
                    "two-pages",
                    w.two_pages,
                    Some(self.spread != Spread::One),
                    p,
                    cx,
                    |app, _, cx| app.toggle_spread(cx),
                ))
                // Which page starts the pairs matters only with pairs.
                .when(self.spread != Spread::One, |row| {
                    row.child(self.tool(
                        "cover",
                        "cover",
                        w.cover,
                        Some(self.spread == Spread::Cover),
                        p,
                        cx,
                        |app, _, cx| app.toggle_cover(cx),
                    ))
                })
        })
        // Where there is no room for both, turning right three times is turning left.
        .when(wide >= px(910.0), |row| {
            row.child(line())
                .when(wide >= px(1010.0), |row| {
                    row.child(
                        self.tool("turn-left", "turn-left", w.turn_left, None, p, cx, |app, window, cx| {
                            app.turn(false, window, cx)
                        }),
                    )
                })
                .child(self.tool(
                    "turn-right",
                    "turn-right",
                    w.turn_right,
                    None,
                    p,
                    cx,
                    |app, window, cx| app.turn(true, window, cx),
                ))
        })
        .child(div().flex_1().min_w(u(8.0)))
        .when(!self.past.is_empty(), |row| {
            row.child(self.tool("back", "back", w.back, None, p, cx, |app, _, cx| app.go_back(true, cx)))
                .child(div().w(u(6.0)).flex_shrink_0())
        })
        .children(self.save_button(wide >= px(1030.0), p, cx))
        // In a narrow window it is in the menu, and has its key.
        .when(doc.has_text() && wide >= px(730.0), |row| {
            row.child(self.tool(
                "pens",
                "pencil",
                w.pens,
                Some(self.noting.open()),
                p,
                cx,
                |app, window, cx| app.toggle_pens(window, cx),
            ))
            .child(line())
        })
        .when(doc.has_text(), |row| row.child(self.find_box(wide >= px(660.0), p, cx)))
        .child(self.more(p, cx))
        .into_any_element()
    }

    /// A button with an icon alone, named by its tip. `on` is for the ones that stay pressed.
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
                .rounded(u(6.0))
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
        .into_any_element()
    }

    /// The zoom in use; pressing it goes back to the true size.
    fn percent(&self, label: SharedString, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let name = self.words.actual_size;
        let app = cx.entity().downgrade();
        press(
            look::control("actual-size", Role::Button, name, true, p)
                .h(u(28.0))
                .min_w(u(52.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                .child(text(label, 13.0, p.text)),
            true,
            Some(name.into()),
            move |_, _, cx| {
                let _ = app.update(cx, |app, cx| app.set_zoom(Zoom::Percent(1.0), cx));
            },
        )
        .into_any_element()
    }
}
