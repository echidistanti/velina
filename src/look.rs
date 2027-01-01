//! How the window looks. The greys and the shapes are those of Bollino, Stiva, Pressa and RenameBot; the accent is the
//! reader's choice, and teal until then.

use crate::memory::Settings;
use crate::tone::Tone;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, TitleBar, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, Bounds, BoxShadow, ClickEvent, DefiniteLength, Div, ElementId, ExternalPaths, Global,
    Hsla, MouseButton, PathBuilder, Pixels, Point, Rems, Role, SharedString, Stateful, Svg, Window, WindowAppearance,
    WindowBounds, WindowControlArea, WindowDecorations, WindowOptions, canvas, div, font, point, px, relative, rems,
    rgb, size, svg, white,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The size of text the library calls one rem.
const REM: f32 = 16.0;

/// Light or dark, for the window: a page has a light of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// As the rest of the desktop, and along with it when it changes.
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Whether the window is dark, on a system that is or is not.
    fn dark(self, system: bool) -> bool {
        match self {
            Self::System => system,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// The colour of what is chosen, pressed or to be pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    #[default]
    Teal,
    Blue,
    Violet,
    Magenta,
    Red,
    Green,
    Graphite,
}

/// The same colour for each of its uses: what these are, `Pal` says.
struct Shades {
    fill: u32,
    fill_hover: u32,
    /// In the dark window, and in the light one.
    accent: [u32; 2],
    dim: [u32; 2],
    /// Seen on a white page in a dark window, and on a dark page in a light one.
    caret: u32,
}

impl Accent {
    pub const ALL: [Self; 7] = [
        Self::Teal,
        Self::Blue,
        Self::Violet,
        Self::Magenta,
        Self::Red,
        Self::Green,
        Self::Graphite,
    ];

    /// As light as the teal, each of them: what is read on one is read on all.
    const fn shades(self) -> Shades {
        let (fill, fill_hover, accent, dim, caret) = match self {
            Self::Teal => (0x0f6e66, 0x138178, [0x7fd4c9, 0x0d625b], [0x173c39, 0xd5efec], 0x2a958a),
            Self::Blue => (0x265fa5, 0x2e70c0, [0x98c5ff, 0x215593], [0x24364d, 0xdbeafd], 0x448ae0),
            Self::Violet => (0x674ba4, 0x7858c0, [0xc6b5fe, 0x5b4293], [0x37304b, 0xeae5fb], 0x9675e4),
            Self::Magenta => (0x96376a, 0xaf427d, [0xfea0cd, 0x86315f], [0x472b38, 0xfae1eb], 0xd55f9d),
            Self::Red => (0x9f3735, 0xb9423f, [0xfea7a0, 0x8e312f], [0x4a2b29, 0xfde1de], 0xe05f59),
            Self::Green => (0x366e39, 0x408144, [0x96d497, 0x2f6232], [0x253b26, 0xddeedd], 0x529756),
            Self::Graphite => (0x5b6068, 0x6b707a, [0xbcc2cc, 0x50555c], [0x333539, 0xe7e9ec], 0x838993),
        };
        Shades {
            fill,
            fill_hover,
            accent,
            dim,
            caret,
        }
    }

    /// To be shown by: the one its button has.
    pub fn sample(self) -> Hsla {
        rgb(self.shades().fill_hover).into()
    }
}

/// The colours in use.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Hsla,
    pub panel: Hsla,
    /// The cards that stand on the window, and the lists in them.
    pub list: Hsla,
    pub field: Hsla,
    /// The outline of what one can write in or press.
    pub edge: Hsla,
    /// Between one part of the window and the next.
    pub line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub title: Hsla,
    /// Under the buttons of the toolbar, and under the pointer there.
    pub soft: Hsla,
    pub soft_hover: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    /// The accent as text or outline.
    pub accent: Hsla,
    /// Behind a selected row.
    pub dim: Hsla,
    pub warn: Hsla,
    /// The main button, with white on it in both appearances.
    pub fill: Hsla,
    pub fill_hover: Hsla,
    /// The accent over a page at night, and over a white one: a page has its own light, whatever the window has.
    pages: [Hsla; 2],
}

impl Global for Pal {}

fn palette(dark: bool, accent: Accent) -> Pal {
    let c = |hex: u32| -> Hsla { rgb(hex).into() };
    let shades = accent.shades();
    let (fill, fill_hover) = (c(shades.fill), c(shades.fill_hover));
    let (pages, dims) = (shades.accent.map(c), shades.dim.map(c));
    if dark {
        Pal {
            bg: c(0x1a1c1e),
            panel: c(0x222527),
            list: c(0x2a2d30),
            field: c(0x34383b),
            edge: c(0x767b80),
            line: c(0x3b4044),
            text: c(0xe8eaec),
            muted: c(0x9ba1a7),
            title: c(0x0f1011),
            soft: c(0x2f3336),
            soft_hover: c(0x3b4044),
            hover: c(0x34383b),
            pressed: c(0x4c5258),
            accent: pages[0],
            dim: dims[0],
            warn: c(0xe3a63c),
            fill,
            fill_hover,
            pages,
        }
    } else {
        Pal {
            bg: c(0xecedee),
            panel: c(0xf5f6f7),
            list: c(0xffffff),
            field: c(0xffffff),
            edge: c(0x868b90),
            line: c(0xdadde0),
            text: c(0x1c1e20),
            muted: c(0x555b61),
            title: c(0xe0e2e4),
            soft: c(0xe3e5e8),
            soft_hover: c(0xd3d7da),
            // Dark enough to be seen on the title bar too.
            hover: c(0xcfd4d7),
            pressed: c(0xbec5c9),
            accent: pages[1],
            dim: dims[1],
            warn: c(0x855600),
            fill,
            fill_hover,
            pages,
        }
    }
}

pub fn pal(cx: &App) -> Pal {
    *cx.global::<Pal>()
}

/// Whether the system is dark. `VELINA_APPEARANCE` answers for it, for the screenshots.
fn system_dark(cx: &App) -> bool {
    match std::env::var("VELINA_APPEARANCE").as_deref() {
        Ok("dark") => true,
        Ok("light") => false,
        _ => matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

/// A length that follows the zoom of the window. `u(12.0)` is 12 pixels at 100%.
pub fn u(pixels: f32) -> Rems {
    rems(pixels / REM)
}

/// Dresses the library in the colours of the window. Called again when the system changes appearance, or the settings do.
pub fn apply(settings: &Settings, cx: &mut App) {
    let (dark, zoom) = (settings.mode.dark(system_dark(cx)), settings.text as f32 / 100.0);
    let p = palette(dark, settings.accent);
    cx.set_global(p);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |t| {
        t.font_size = px(REM * zoom);
        t.radius = px(8.0);
        t.radius_lg = px(14.0);
        t.shadow = true;
        t.background = p.bg;
        t.foreground = p.text;
        t.border = p.line;
        t.window_border = p.line;
        t.input = p.edge;
        t.ring = p.accent;
        t.caret = rgb(settings.accent.shades().caret).into();
        t.selection = p.fill.opacity(if dark { 0.55 } else { 0.25 });
        t.muted = p.hover;
        t.muted_foreground = p.muted;
        t.accent = p.hover;
        t.accent_foreground = p.text;
        t.popover = p.panel;
        t.popover_foreground = p.text;
        t.link = p.accent;
        t.primary = p.fill;
        t.primary_hover = p.fill_hover;
        t.primary_active = p.fill;
        t.primary_foreground = white();
        t.secondary = p.field;
        t.secondary_hover = p.hover;
        t.secondary_active = p.pressed;
        t.secondary_foreground = p.text;
        t.button_secondary = p.field;
        t.button_secondary_hover = p.hover;
        t.button_secondary_active = p.pressed;
        t.button_secondary_foreground = p.text;
        t.table = p.list;
        t.table_head = p.list;
        t.table_head_foreground = p.muted;
        t.table_even = p.list;
        t.table_hover = p.hover.opacity(0.5);
        t.table_active = p.dim;
        t.table_active_border = p.dim;
        t.table_row_border = p.line;
        t.list_active = p.dim;
        t.list_hover = p.hover;
        t.title_bar = p.title;
        t.title_bar_border = p.title;
        t.progress_bar = p.fill;
        t.scrollbar = p.list.opacity(0.0);
        t.scrollbar_thumb = p.edge.opacity(0.6);
        t.scrollbar_thumb_hover = p.edge;
        t.drag_border = p.accent;
    });
}

/// On Linux, the font fontconfig gives for "sans-serif", as the rest of the desktop shows it: the library would look
/// for one few systems have and fall back on a list of its own. Windows and macOS already get theirs. Called once,
/// after the first `apply`.
pub fn use_system_font(cx: &mut App) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let asked = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "sans-serif:weight=80"])
        .output();
    let Some(family) = asked
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
    else {
        return;
    };
    if cx.text_system().all_font_names().contains(&family) {
        Theme::update(cx, |t| t.font_family = family.into());
    }
}

/// The height of a line that the interface font itself asks for, which is what egui used; without this GPUI spreads
/// lines to 1.6 times the size of the text. For `.line_height(..)` on the root of the window.
pub fn line_height(cx: &App) -> DefiniteLength {
    let fonts = cx.text_system();
    let id = fonts.resolve_font(&font(cx.theme().font_family.clone()));
    let tall = f32::from(fonts.ascent(id, px(100.0))).abs() + f32::from(fonts.descent(id, px(100.0))).abs();
    relative((tall / 100.0).clamp(1.1, 1.6))
}

/// On Linux the shadow around a window that draws its own frame is part of its surface: 20 pixels on every side, so this
/// is what the size GPUI knows has more than the window as it is seen. An app that saves its size has to take it off.
pub const SHADOW: f32 = if cfg!(target_os = "linux") { 40.0 } else { 0.0 };

fn on_wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// How the window opens: no frame of the system, since `title_bar` draws it, except for the three buttons on macOS.
/// `start` and `min` are the measures of the window as it is seen.
pub fn window_options(app_id: &str, title: &str, start: [f32; 2], min: [f32; 2], cx: &App) -> WindowOptions {
    // An X11 window counts the shadow in its size. A Wayland compositor hears the size before the library adds the
    // shadow, and gives it back as the size of the window as it is seen (measured on sway).
    let shadow = if on_wayland() { 0.0 } else { SHADOW };
    let (start, min) = (start.map(|side| side + shadow), min.map(|side| side + shadow));
    let bounds = Bounds::centered(None, size(px(start[0]), px(start[1])), cx);
    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(min[0]), px(min[1]))),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(app_id.to_owned()),
        ..TitleBar::window_options()
    };
    if let Some(bar) = &mut options.titlebar {
        bar.title = Some(title.to_owned().into());
    }
    options
}

#[derive(Clone, Copy, PartialEq)]
pub enum Caption {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// One button of the title bar. Not a stop of the Tab key: the caption buttons of a window never are, the system has
/// keys for them. On Windows the system does the click, from the area declared here.
pub fn caption_button(
    id: &'static str,
    icon: Caption,
    label: SharedString,
    p: Pal,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover = if icon == Caption::Close {
        rgb(0xe81123).into()
    } else {
        p.hover
    };
    let hover_ink = if icon == Caption::Close { white() } else { p.text };
    let tip = label.clone();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .w(u(46.0))
        .h_full()
        .text_color(p.muted)
        // Over the bar that drags the window: without this Windows would take a click here for a grab of the bar.
        .occlude()
        .hover(move |s| s.bg(hover).text_color(hover_ink))
        .when(cfg!(windows), |s| {
            s.window_control_area(match icon {
                Caption::Minimize => WindowControlArea::Min,
                Caption::Maximize | Caption::Restore => WindowControlArea::Max,
                Caption::Close => WindowControlArea::Close,
            })
        })
        .when(!cfg!(windows), |s| {
            // Without this the press would also start moving the window.
            s.on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                act(window, cx);
            })
        })
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    // Grey, and white under the pointer: the colour the button gives its text.
                    let ink = window.text_style().color;
                    let k = f32::from(window.rem_size()) / REM;
                    let c = b.center();
                    let at = |x: f32, y: f32| c + point(px(x * k), px(y * k));
                    let frame = |a: Point<Pixels>, b: Point<Pixels>| [a, point(b.x, a.y), b, point(a.x, b.y), a];
                    match icon {
                        Caption::Minimize => stroke(window, &[at(-5.0, 0.0), at(5.0, 0.0)], 1.3, ink),
                        Caption::Maximize => stroke(window, &frame(at(-5.0, -5.0), at(5.0, 5.0)), 1.3, ink),
                        Caption::Restore => {
                            stroke(window, &frame(at(-5.0, -3.0), at(3.0, 5.0)), 1.3, ink);
                            stroke(window, &[at(-2.0, -5.0), at(5.0, -5.0), at(5.0, 2.0)], 1.3, ink);
                        }
                        Caption::Close => {
                            stroke(window, &[at(-5.0, -5.0), at(5.0, 5.0)], 1.6, ink);
                            stroke(window, &[at(-5.0, 5.0), at(5.0, -5.0)], 1.6, ink);
                        }
                    }
                },
            )
            .size_full(),
        )
}

/// The mark of what the keyboard is on, over a page.
pub fn on_page(tone: Tone, cx: &App) -> Hsla {
    pal(cx).pages[usize::from(tone != Tone::Night)]
}

/// The outline of what is picked out, on something with a ground of its own. A shadow, so it takes no room and moves nothing.
pub fn ring(p: Pal) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), p.accent).spread_radius(px(2.0))]
}

/// The same inside the control, where there is nothing behind it: the other one is drawn whole, and would hide what the
/// control shows.
fn inner_ring(p: Pal) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), p.accent)
            .spread_radius(px(2.0))
            .inset(),
    ]
}

/// What every hand-made control starts from: a name and a role for a screen reader, a stop of the Tab key, and the ring
/// while the keyboard is on it. Enter and Space click it, as the mouse does.
pub fn control(
    id: impl Into<ElementId>,
    role: Role,
    name: impl Into<SharedString>,
    enabled: bool,
    p: Pal,
) -> Stateful<Div> {
    let el = div().id(id).role(role).aria_label(name);
    if enabled {
        el.focusable()
            .tab_stop(true)
            .focus_visible(move |s| s.shadow(inner_ring(p)))
    } else {
        el.opacity(0.45)
    }
}

/// Ends a control: what a press does and its tooltip, or its being off for a screen reader too.
pub fn press(
    el: Stateful<Div>,
    enabled: bool,
    hint: Option<SharedString>,
    on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let el = if enabled { el.on_click(on_press) } else { el };
    el.when_some(hint, |el, hint| el.tooltip(tip(hint)))
        .a11y_disabled(!enabled)
        .into_any_element()
}

/// The one button to press on a window that has nothing else to do.
pub fn primary(
    id: &'static str,
    name: &'static str,
    hint: Option<SharedString>,
    p: Pal,
    on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let el = control(id, Role::Button, name, true, p)
        .h(u(34.0))
        .px(u(18.0))
        .flex()
        .items_center()
        .rounded_full()
        .bg(p.fill)
        .hover(move |s| s.bg(p.fill_hover))
        .child(text(name, 14.0, white()));
    press(el, true, hint, on_press)
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// One of Velina's icons, by file name.
pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("velina/{name}.svg")))
        .size(u(size))
        .flex_shrink_0()
        .text_color(color)
}

pub fn text(s: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
    let s: SharedString = s.into();
    div().text_size(u(size)).text_color(color).child(s)
}

const DROP_GROUP: &str = "drop-files";

/// Makes the whole of `el` take files dragged from the file manager, wherever they are let go. Works on Windows, macOS,
/// X11 and native Wayland. `drop_cover` shows it, in whatever part of `el` it is put.
pub fn drop_zone(el: Stateful<Div>, on_files: impl Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    el.relative()
        .group(DROP_GROUP)
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            on_files(paths.paths().to_vec(), window, cx);
        })
}

/// Covers the element it is put in (which has to be `relative`) with `label` while files are over the `drop_zone`
/// around it. It goes in last, to be above everything else.
pub fn drop_cover(label: impl Into<SharedString>, p: Pal) -> Div {
    div()
        .invisible()
        .absolute()
        .inset(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(14.0))
        .border_2()
        .border_color(p.accent)
        .bg(p.dim.opacity(0.94))
        // GPUI looks at the style for the group only on an element that listens to something itself.
        .drag_over::<ExternalPaths>(|s, _, _, _| s)
        .group_drag_over::<ExternalPaths>(DROP_GROUP, |s| s.visible())
        .child(text(label, 20.0, p.text))
}

/// Says `label` at the foot of the element while files are over the `drop_zone` around it, and leaves the rest to be seen.
pub fn drop_hint(label: impl Into<SharedString>, p: Pal) -> Div {
    div()
        .invisible()
        .absolute()
        .bottom(u(28.0))
        .left_0()
        .w_full()
        .flex()
        .justify_center()
        .drag_over::<ExternalPaths>(|s, _, _, _| s)
        .group_drag_over::<ExternalPaths>(DROP_GROUP, |s| s.visible())
        .child(
            text(label, 13.0, p.text)
                .px(u(14.0))
                .py(u(7.0))
                .rounded_full()
                .bg(p.panel)
                .border_2()
                .border_color(p.accent)
                .shadow_md(),
        )
}

/// The same in a colour already worked out, such as the one of the text around it.
pub fn stroke(window: &mut Window, points: &[Point<Pixels>], width: f32, color: Hsla) {
    let mut path = PathBuilder::stroke(px(width));
    path.add_polygon(points, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much lighter one is than the other, as WCAG counts it.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let light = |c: Hsla| {
            let c = c.to_rgb();
            let [r, g, b] = [c.r, c.g, c.b].map(|v| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_accent_can_be_read() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = palette(dark, accent);
                for (ink, ground) in [
                    (white(), p.fill),
                    (white(), p.fill_hover),
                    (p.accent, p.dim),
                    (p.accent, p.panel),
                    (p.accent, p.title),
                    (p.text, p.dim),
                ] {
                    assert!(contrast(ink, ground) >= 4.5, "{accent:?}, dark: {dark}");
                }
                let caret: Hsla = rgb(accent.shades().caret).into();
                assert!(
                    contrast(caret, white()) >= 3.0 && contrast(caret, p.field) >= 3.0,
                    "{accent:?}"
                );
            }
        }
    }
}
