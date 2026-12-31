#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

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

/// The file of an address such as "file:///Users/ada/a%20book.pdf": macOS tells which files to open this way.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn file_of(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.get(path.find('/')?..)?.as_bytes();
    while let [first, others @ ..] = rest {
        rest = others;
        let coded = (*first == b'%').then(|| std::str::from_utf8(others.get(..2)?).ok());
        match coded.flatten().and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &others[2..];
            }
            None => bytes.push(*first),
        }
    }
    Some(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes).into())
}

/// Opens the files the Finder asks for: the first in a window with nothing in it, if there is one.
#[cfg(target_os = "macos")]
fn open_files(files: Vec<PathBuf>, cx: &mut App) {
    let free = cx.windows().into_iter().find_map(|window| {
        let free = window.update(cx, |root, _, cx| {
            let view = root.downcast::<Root>().ok()?.read(cx).view().clone();
            view.downcast::<app::Velina>().ok().filter(|app| app.read(cx).is_free())
        });
        Some((window, free.ok()??))
    });
    match free {
        Some((window, app)) => {
            // One closed in the meantime has nothing to show.
            let _ = window.update(cx, |_, window, cx| {
                app.update(cx, |app, cx| app.take(files, window, cx))
            });
        }
        None => files.into_iter().for_each(|file| open_window(Some(file), cx)),
    }
    cx.activate(true);
}

fn main() {
    give_memory_back();
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut files: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let app = gpui_kit::application().with_assets(assets::Assets);
    #[cfg(target_os = "macos")]
    let asked = {
        let (ask, asked) = async_channel::unbounded::<Vec<PathBuf>>();
        app.on_open_urls(move |all| {
            let _ = ask.try_send(all.iter().filter_map(|address| file_of(address)).collect());
        });
        asked
    };
    app.run(move |cx| {
        gpui_kit::init(cx);
        let settings = memory::settings();
        look::apply(look::system_dark(cx), settings.text as f32 / 100.0, cx);
        cx.set_global(settings);
        look::use_system_font(cx);
        app::bind_keys(cx);
        #[cfg(target_os = "macos")]
        {
            app::menu_bar(cx);
            // Those it was started with may be here already.
            while let Ok(more) = asked.try_recv() {
                files.extend(more);
            }
            cx.spawn(async move |cx| {
                while let Ok(files) = asked.recv().await {
                    cx.update(|cx| open_files(files, cx));
                }
            })
            .detach();
        }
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

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn the_finder_tells_files_by_their_address() {
        let file = |address| super::file_of(address).map(|path| path.display().to_string());
        let accented = file("file:///Users/ada/un%20caff%C3%A8.pdf");
        assert_eq!(accented.as_deref(), Some("/Users/ada/un caffè.pdf"));
        assert_eq!(file("file://localhost/a%zz.pdf%2").as_deref(), Some("/a%zz.pdf%2"));
        assert_eq!(file("https://example.org/a.pdf"), None);
    }
}
