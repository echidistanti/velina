mod app;
mod assets;
mod comic;
mod document;
mod draft;
mod i18n;
mod letters;
mod links;
mod look;
mod memory;
mod notes;
mod outline;
mod press;
mod selection;
mod sheets;
mod spread;
mod tone;
mod turn;
mod zoom;

use gpui_kit::component::Root;
use gpui_kit::prelude::*;
use gpui_kit::{App, Decorations, px, size};
use std::path::PathBuf;

const START: [f32; 2] = [900.0, 1000.0];
const MIN: [f32; 2] = [480.0, 400.0];

/// A window with its document, or an empty one.
pub fn open_window(path: Option<PathBuf>, cx: &mut App) {
    // The identifier ties the window to velina.desktop, and so to its icon.
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut options = look::window_options("velina", "Velina", START, MIN, cx);
    #[cfg(target_os = "linux")]
    if let Ok(icon) = image::load_from_memory(include_bytes!("../assets/icon-256.png")) {
        options.icon = Some(std::sync::Arc::new(icon.into_rgba8()));
    }
    let window = gpui_kit::open_window(options, cx, move |window, cx| {
        // An X11 desktop without a compositor puts its own frame and no shadow: that room is given back.
        if cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Server) {
            window.resize(size(px(START[0]), px(START[1])));
        }
        cx.new(|cx| app::Velina::new(path, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(e) = window.await {
            eprintln!("Velina: {e:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// Closes every window, each asking first if it has something not saved: the last one ends the program.
pub fn quit(cx: &mut App) {
    // Not while the window that asked for it is busy.
    cx.defer(|cx| {
        for window in cx.windows() {
            // One already closed needs nothing.
            let _ = window.update(cx, |root, window, cx| {
                let view = root.downcast::<Root>().ok().map(|root| root.read(cx).view().clone());
                match view.and_then(|view| view.downcast::<app::Velina>().ok()) {
                    Some(app) => app.update(cx, |app, cx| app.close(window, cx)),
                    None => window.remove_window(),
                }
            });
        }
    });
}

/// The pictures of the pages, and the file with its notes, are tens of megabytes that come and go. Left to itself glibc
/// begins to keep such buffers once they are freed: with a big scan, some hundred megabytes more than are in use.
fn give_memory_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // Sound: it only sets two numbers of the allocator, before any other thread is there.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 4 << 20);
    }
}

fn main() {
    give_memory_back();
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    gpui_kit::application().with_assets(assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        let settings = memory::settings();
        look::apply(look::system_dark(cx), settings.text as f32 / 100.0, cx);
        cx.set_global(settings);
        look::use_system_font(cx);
        app::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        if files.is_empty() {
            open_window(None, cx);
        } else {
            for file in files {
                open_window(Some(file), cx);
            }
        }
        cx.activate(true);
    });
}
