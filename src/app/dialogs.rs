//! The settings, the keys and what Velina is: a card in the middle of the window.

use super::{State, Velina, menu};
use crate::look::{self, Accent, Mode, Pal, press, text, u};
use crate::memory::Settings;
use crate::tone::Tone;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, ElementId, FontWeight, Role, SharedString, Window, div, img};

/// The sizes of the text of the window, in hundredths.
const TEXTS: [u32; 6] = [90, 100, 115, 130, 150, 200];

#[derive(Clone, Copy, PartialEq)]
pub enum Dialog {
    Settings,
    Shortcuts,
    About,
}

/// One of the answers to a setting: a round button, outlined when it is the one in use.
fn choice(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    sample: Option<Accent>,
    on: bool,
    p: Pal,
    change: impl Fn(&mut Settings) + 'static,
) -> AnyElement {
    let name: SharedString = name.into();
    press(
        look::control(id, Role::Button, name.clone(), true, p)
            .h(u(30.0))
            .px(u(12.0))
            .flex()
            .items_center()
            .gap(u(6.0))
            .rounded_full()
            .border_1()
            .aria_selected(on)
            .map(|s| {
                if on {
                    s.bg(p.dim).border_color(p.accent)
                } else {
                    s.bg(p.soft).border_color(p.soft).hover(move |s| s.bg(p.soft_hover))
                }
            })
            .children(sample.map(|accent| div().size(u(12.0)).rounded_full().bg(accent.sample())))
            .child(text(name, 13.0, if on { p.accent } else { p.text }).whitespace_nowrap()),
        true,
        None,
        move |_, _, cx: &mut App| menu::set(&change, cx),
    )
}

fn setting(name: &'static str, p: Pal, choices: impl IntoIterator<Item = AnyElement>) -> Div {
    v_flex()
        .gap(u(6.0))
        .child(text(name, 12.5, p.muted))
        .child(h_flex().flex_wrap().gap(u(6.0)).children(choices))
}

impl Velina {
    pub(super) fn open_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        // Not over another question.
        if self.filling.asking || self.printing.is_some() || self.presenting.is_some() {
            return;
        }
        self.dialog = Some(dialog);
        self.dialog_focus.focus(window, cx);
        cx.notify();
    }

    /// Whether there was one to close.
    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.dialog.take().is_some();
        if was {
            self.focus.focus(window, cx);
            cx.notify();
        }
        was
    }

    fn settings_body(&self, p: Pal, cx: &App) -> Div {
        let w = self.words;
        let now = cx.global::<Settings>().clone();
        let modes = [w.mode_system, w.mode_light, w.mode_dark];
        let modes =
            Mode::ALL.into_iter().zip(modes).enumerate().map(|(ix, (mode, name))| {
                choice(("mode", ix), name, None, mode == now.mode, p, move |s| s.mode = mode)
            });
        let accents = Accent::ALL.into_iter().zip(w.accents.split(' ')).enumerate();
        let accents = accents.map(|(ix, (accent, name))| {
            choice(("accent", ix), name, Some(accent), accent == now.accent, p, move |s| {
                s.accent = accent
            })
        });
        let tones = [w.light_paper, w.light_sepia, w.light_night];
        let tones =
            Tone::ALL.into_iter().zip(tones).enumerate().map(|(ix, (tone, name))| {
                choice(("tone", ix), name, None, tone == now.tone, p, move |s| s.tone = tone)
            });
        let sizes = TEXTS.into_iter().enumerate().map(|(ix, size)| {
            choice(("text", ix), format!("{size}%"), None, size == now.text, p, move |s| {
                s.text = size
            })
        });
        let tabs = choice("tabs", w.tabs, None, now.tabs, p, |s| s.tabs = !s.tabs);
        v_flex()
            .gap(u(14.0))
            .child(setting(w.mode, p, modes))
            .child(setting(w.accent, p, accents))
            .child(setting(w.light, p, tones))
            .child(setting(w.text_size, p, sizes))
            .child(h_flex().child(tabs))
    }

    /// The commands that have a key, as their tips write it.
    fn shortcuts_body(&self, p: Pal) -> Div {
        let w = self.words;
        let all = [
            w.open,
            w.save,
            w.form_save,
            w.print,
            w.close_tab,
            w.undo,
            w.find,
            w.zoom_in,
            w.zoom_out,
            w.actual_size,
            w.fit_width,
            w.fit_page,
            w.two_pages,
            w.cover,
            w.side,
            w.turn_left,
            w.turn_right,
            w.back,
            w.forward,
            w.mark,
            w.pens,
            w.full_screen,
            w.present,
            w.preferences,
        ];
        v_flex().children(all.into_iter().filter_map(|full| {
            let (name, keys) = full.split_once(" (")?;
            Some(
                h_flex()
                    .h(u(24.0))
                    .justify_between()
                    .gap(u(16.0))
                    .child(text(name.trim_end_matches('…'), 13.0, p.text))
                    .child(text(keys.trim_end_matches(')'), 13.0, p.muted).flex_shrink_0()),
            )
        }))
    }

    fn about_body(&self, p: Pal) -> Div {
        v_flex()
            .items_center()
            .gap(u(6.0))
            .child(img(SharedString::from("velina/mark.svg")).size(u(64.0)))
            .child(text("Velina", 18.0, p.text).font_weight(FontWeight::SEMIBOLD))
            .child(text(env!("CARGO_PKG_VERSION"), 13.0, p.muted))
            .child(text("MIT OR Apache-2.0 · echidistanti", 12.0, p.muted))
    }

    pub(super) fn dialog_card(&self, p: Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog?;
        // Settings can be open on the empty window too, and so can the rest.
        if matches!(self.state, State::Loading) {
            return None;
        }
        let w = self.words;
        let (title, body) = match dialog {
            Dialog::Settings => (w.preferences_title, self.settings_body(p, cx)),
            Dialog::Shortcuts => (w.shortcuts, self.shortcuts_body(p)),
            Dialog::About => (w.about, self.about_body(p)),
        };
        let app = cx.entity().downgrade();
        let done = look::primary("dialog-done", w.done, None, p, move |_, window, cx| {
            // Nothing to do if the window is already gone.
            let _ = app.update(cx, |app, cx| app.close_dialog(window, cx));
        });
        let card = v_flex()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(title)
            .track_focus(&self.dialog_focus)
            // As for printing: the letters of the tools do nothing behind it.
            .key_context("Printing")
            .w(u(420.0))
            .max_h_full()
            .p(u(20.0))
            .gap(u(14.0))
            .rounded(u(14.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .child(text(title, 16.0, p.text).font_weight(FontWeight::SEMIBOLD))
            .child(div().id("dialog-body").min_h_0().overflow_y_scroll().child(body))
            .child(h_flex().flex_shrink_0().justify_end().child(done));
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .p(u(24.0))
            .bg(gpui_kit::black().opacity(0.35))
            .flex()
            .items_center()
            .justify_center();
        Some(veil.child(card).into_any_element())
    }
}
