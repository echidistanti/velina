//! Where each file was left: page, height in the page and zoom. Never anything of its content, nor its password.

use crate::app::Tab;
use crate::spread::Spread;
use crate::zoom::Zoom;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many files are remembered.
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub page: usize,
    /// How far down the page, from 0 to 1.
    pub into: f32,
    pub zoom: Zoom,
    #[serde(default)]
    pub spread: Spread,
    /// The column on the left, if it was open.
    #[serde(default)]
    pub side: Option<Tab>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    place: Place,
    /// When it was last read, to forget the oldest.
    seen: u64,
}

/// The folder of Velina's own files. `VELINA_HOME` moves it, for the tests.
fn folder() -> Option<PathBuf> {
    std::env::var_os("VELINA_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::config_dir().map(|d| d.join("velina")))
}

fn key(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn read(folder: &Path) -> HashMap<String, Entry> {
    // A missing or damaged file only means that nothing is remembered.
    std::fs::read(folder.join("places.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn recall(path: &Path) -> Option<Place> {
    recall_in(&folder()?, path)
}

pub fn keep(path: &Path, place: Place) -> std::io::Result<()> {
    match folder() {
        Some(folder) => keep_in(&folder, path, place),
        None => Ok(()),
    }
}

fn recall_in(folder: &Path, path: &Path) -> Option<Place> {
    read(folder).remove(&key(path)).map(|e| e.place)
}

fn keep_in(folder: &Path, path: &Path, place: Place) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut all = read(folder);
    let seen = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    all.insert(key(path), Entry { place, seen });
    while all.len() > MOST {
        let Some(oldest) = all.iter().min_by_key(|(_, e)| e.seen).map(|(k, _)| k.clone()) else {
            break;
        };
        all.remove(&oldest);
    }
    // Written aside and then moved over: a crash half way leaves the old file whole.
    let aside = folder.join(format!("places.{}.tmp", std::process::id()));
    std::fs::write(&aside, serde_json::to_vec(&all)?)?;
    std::fs::rename(aside, folder.join("places.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_again() {
        let home = tempfile::tempdir().expect("a folder");
        let file = Path::new("/nowhere/book.pdf");
        assert_eq!(recall_in(home.path(), file), None);
        let place = Place {
            page: 41,
            into: 0.5,
            zoom: Zoom::Percent(1.25),
            spread: Spread::Cover,
            side: Some(Tab::Index),
        };
        keep_in(home.path(), file, place.clone()).expect("written");
        assert_eq!(recall_in(home.path(), file), Some(place));
    }

    #[test]
    fn a_place_written_before_the_column_is_still_read() {
        let old: Place = serde_json::from_str(r#"{"page":2,"into":0.0,"zoom":"Width"}"#).expect("read");
        assert_eq!((old.page, old.spread, old.side), (2, Spread::One, None));
    }
}
