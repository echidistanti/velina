//! Velina's own icons; what the component library asks for by name comes from its set.

use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let ours: Option<&'static [u8]> = match path {
            "velina/open.svg" => Some(include_bytes!("../assets/icons/open.svg")),
            "velina/zoom-in.svg" => Some(include_bytes!("../assets/icons/zoom-in.svg")),
            "velina/zoom-out.svg" => Some(include_bytes!("../assets/icons/zoom-out.svg")),
            "velina/find.svg" => Some(include_bytes!("../assets/icons/find.svg")),
            "velina/up.svg" => Some(include_bytes!("../assets/icons/up.svg")),
            "velina/down.svg" => Some(include_bytes!("../assets/icons/down.svg")),
            "velina/close.svg" => Some(include_bytes!("../assets/icons/close.svg")),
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
