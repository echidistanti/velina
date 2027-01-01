//! Velina's own icons; what the component library asks for by name comes from its set.

use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let ours: Option<&'static [u8]> = match path {
            "velina/mark.svg" => Some(include_bytes!("../assets/icon.svg")),
            "velina/open.svg" => Some(include_bytes!("../assets/icons/open.svg")),
            "velina/zoom-in.svg" => Some(include_bytes!("../assets/icons/zoom-in.svg")),
            "velina/zoom-out.svg" => Some(include_bytes!("../assets/icons/zoom-out.svg")),
            "velina/find.svg" => Some(include_bytes!("../assets/icons/find.svg")),
            "velina/up.svg" => Some(include_bytes!("../assets/icons/up.svg")),
            "velina/down.svg" => Some(include_bytes!("../assets/icons/down.svg")),
            "velina/previous.svg" => Some(include_bytes!("../assets/icons/previous.svg")),
            "velina/next.svg" => Some(include_bytes!("../assets/icons/next.svg")),
            "velina/fit-width.svg" => Some(include_bytes!("../assets/icons/fit-width.svg")),
            "velina/fit-page.svg" => Some(include_bytes!("../assets/icons/fit-page.svg")),
            "velina/pages.svg" => Some(include_bytes!("../assets/icons/pages.svg")),
            "velina/index.svg" => Some(include_bytes!("../assets/icons/index.svg")),
            "velina/notes.svg" => Some(include_bytes!("../assets/icons/notes.svg")),
            "velina/side.svg" => Some(include_bytes!("../assets/icons/side.svg")),
            "velina/two-pages.svg" => Some(include_bytes!("../assets/icons/two-pages.svg")),
            "velina/back.svg" => Some(include_bytes!("../assets/icons/back.svg")),
            "velina/turn-left.svg" => Some(include_bytes!("../assets/icons/turn-left.svg")),
            "velina/turn-right.svg" => Some(include_bytes!("../assets/icons/turn-right.svg")),
            "velina/save.svg" => Some(include_bytes!("../assets/icons/save.svg")),
            "velina/more.svg" => Some(include_bytes!("../assets/icons/more.svg")),
            "velina/cover.svg" => Some(include_bytes!("../assets/icons/cover.svg")),
            "velina/pencil.svg" => Some(include_bytes!("../assets/icons/pencil.svg")),
            "velina/highlight.svg" => Some(include_bytes!("../assets/icons/highlight.svg")),
            "velina/underline.svg" => Some(include_bytes!("../assets/icons/underline.svg")),
            "velina/strike.svg" => Some(include_bytes!("../assets/icons/strike.svg")),
            "velina/comment.svg" => Some(include_bytes!("../assets/icons/comment.svg")),
            "velina/words.svg" => Some(include_bytes!("../assets/icons/words.svg")),
            "velina/draw.svg" => Some(include_bytes!("../assets/icons/draw.svg")),
            "velina/eraser.svg" => Some(include_bytes!("../assets/icons/eraser.svg")),
            "velina/delete.svg" => Some(include_bytes!("../assets/icons/delete.svg")),
            "velina/picture.svg" => Some(include_bytes!("../assets/icons/picture.svg")),
            "velina/drop.svg" => Some(include_bytes!("../assets/icons/drop.svg")),
            "velina/print.svg" => Some(include_bytes!("../assets/icons/print.svg")),
            "velina/bookmark.svg" => Some(include_bytes!("../assets/icons/bookmark.svg")),
            "velina/close.svg" => Some(include_bytes!("../assets/icons/close.svg")),
            "velina/lock.svg" => Some(include_bytes!("../assets/icons/lock.svg")),
            _ => None,
        };
        match ours {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
