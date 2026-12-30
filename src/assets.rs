//! Velina's own icons; what the component library asks for by name comes from its set.

use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "velina/open.svg" {
            return Ok(Some(Cow::Borrowed(
                include_bytes!("../assets/icons/open.svg").as_slice(),
            )));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
