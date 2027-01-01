//! Where each file was left: page, height in the page and zoom. Never anything of its content, nor its password.

use crate::app::{COLUMN, Tab};
use crate::look::{Accent, Mode};
use crate::notes::Face;
use crate::spread::Spread;
use crate::tone::Tone;
use crate::turn::Turn;
use crate::zoom::Zoom;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What holds for every file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tone: Tone,
    pub mode: Mode,
    pub accent: Accent,
    /// Whether more files share a window, each with its tab.
    pub tabs: bool,
    /// The size of the text of the window, in hundredths.
    pub text: u32,
    /// The name the notes are signed with, if the reader wrote one.
    pub author: String,
    /// What is written on a page with, and how big.
    pub face: Face,
    pub letters: u32,
    /// How wide the column on the left is.
    pub column: f32,
    pub print: Printed,
}

/// How one last printed. The pages and the copies are another matter each time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Printed {
    pub printer: Option<String>,
    pub paper: Option<String>,
    pub two_sided: bool,
    pub grey: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tone: Tone::Paper,
            mode: Mode::default(),
            accent: Accent::default(),
            tabs: true,
            text: 100,
            author: String::new(),
            face: Face::default(),
            letters: 12,
            column: COLUMN.0,
            print: Printed::default(),
        }
    }
}

impl gpui_kit::Global for Settings {}

pub fn settings() -> Settings {
    let Some(folder) = folder() else {
        return Settings::default();
    };
    // Up to 0.3.0 it also said where the last picture was, maybe a signature: written again, it no longer does.
    let old = std::fs::read_to_string(folder.join("settings.json"));
    if old.is_ok_and(|old| old.contains("\"picture\"")) {
        return change_settings(|_| {}).0;
    }
    settings_in(&folder)
}

/// Changes the settings as they are on the disk now: another Velina may have changed others since. Where they cannot be
/// written, they come back with the reason.
pub fn change_settings(change: impl FnOnce(&mut Settings)) -> (Settings, Option<std::io::Error>) {
    let Some(folder) = folder() else {
        let mut settings = Settings::default();
        change(&mut settings);
        return (settings, None);
    };
    let _alone = alone(&folder);
    let mut settings = settings_in(&folder);
    change(&mut settings);
    let written = serde_json::to_vec(&settings)
        .map_err(std::io::Error::from)
        .and_then(|bytes| write(&folder, "settings", &bytes));
    (settings, written.err())
}

/// Keeps the other Velinas from writing until it is dropped: each file opened from the desktop is a program of its own.
/// Where the disk has no such thing, one goes on without.
fn alone(folder: &Path) -> Option<File> {
    std::fs::create_dir_all(folder).ok()?;
    let file = File::create(folder.join("lock")).ok()?;
    file.lock().ok()?;
    Some(file)
}

fn settings_in(folder: &Path) -> Settings {
    let mut found: Settings = std::fs::read(folder.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    // Whatever is written there, the window has to be usable.
    found.text = found.text.clamp(80, 300);
    found.letters = found.letters.clamp(4, 200);
    found.column = found.column.clamp(COLUMN.1, COLUMN.2);
    found
}

/// The last files read that are still there, the latest first.
pub fn recent() -> Vec<PathBuf> {
    folder().map_or_else(Vec::new, |f| recent_in(&f))
}

fn recent_in(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = read(folder).into_iter().map(|(path, e)| (e.seen, path)).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter()
        .map(|(_, path)| PathBuf::from(path))
        .filter(|path| path.is_file())
        .take(9)
        .collect()
}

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
    #[serde(default)]
    pub turn: Turn,
}

/// A bookmark of the reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub page: usize,
    /// How far down the page, from 0 to 1.
    pub into: f32,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    place: Place,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<Mark>,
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
    let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let whole = whole.to_string_lossy();
    // Windows puts this before it, and then its file dialogs do not know the folder.
    match whole.strip_prefix(r"\\?\") {
        Some(plain) if !plain.starts_with("UNC\\") => plain.to_owned(),
        _ => whole.into_owned(),
    }
}

fn read(folder: &Path) -> HashMap<String, Entry> {
    // A missing or damaged file only means that nothing is remembered.
    std::fs::read(folder.join("places.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn recall(path: &Path) -> Option<(Place, Vec<Mark>)> {
    recall_in(&folder()?, path)
}

/// Writes down the place, changes the bookmarks as they are on the disk now, and gives them back.
pub fn keep(path: &Path, place: Place, change: impl FnOnce(&mut Vec<Mark>)) -> std::io::Result<Vec<Mark>> {
    let folder = folder().ok_or(std::io::ErrorKind::NotFound)?;
    keep_in(&folder, path, place, change)
}

fn recall_in(folder: &Path, path: &Path) -> Option<(Place, Vec<Mark>)> {
    read(folder).remove(&key(path)).map(|e| (e.place, e.marks))
}

fn keep_in(
    folder: &Path,
    path: &Path,
    place: Place,
    change: impl FnOnce(&mut Vec<Mark>),
) -> std::io::Result<Vec<Mark>> {
    let _alone = alone(folder);
    let mut all = read(folder);
    let seen = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let key = key(path);
    let mut marks = all.remove(&key).map(|e| e.marks).unwrap_or_default();
    change(&mut marks);
    let entry = Entry {
        place,
        marks: marks.clone(),
        seen,
    };
    all.insert(key, entry);
    while all.len() > MOST {
        // The bookmarks are the reader's own work: those are not forgotten.
        let idle = all.iter().filter(|(_, e)| e.marks.is_empty());
        let Some(oldest) = idle.min_by_key(|(_, e)| e.seen).map(|(k, _)| k.clone()) else {
            break;
        };
        all.remove(&oldest);
    }
    write(folder, "places", &serde_json::to_vec(&all)?)?;
    Ok(marks)
}

/// Written aside and then moved over: a crash half way leaves the old file whole.
fn write(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let aside = folder.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&aside, bytes)?;
    std::fs::rename(aside, folder.join(format!("{name}.json")))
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
            turn: Turn::default().left(),
        };
        keep_in(home.path(), file, place.clone(), |_| {}).expect("written");
        assert_eq!(recall_in(home.path(), file), Some((place, Vec::new())));
    }

    #[test]
    fn bookmarks_outlive_the_place_and_the_other_files() {
        let home = tempfile::tempdir().expect("a folder");
        let place: Place = serde_json::from_str(r#"{"page":2,"into":0.0,"zoom":"Width"}"#).expect("read");
        let mark = Mark {
            page: 3,
            into: 0.5,
            name: "here".into(),
        };
        let file = Path::new("/nowhere/book.pdf");
        keep_in(home.path(), file, place.clone(), |marks| marks.push(mark.clone())).expect("kept");
        keep_in(home.path(), file, place.clone(), |_| {}).expect("kept");
        for n in 0..MOST + 1 {
            keep_in(
                home.path(),
                Path::new(&format!("/nowhere/{n}.pdf")),
                place.clone(),
                |_| {},
            )
            .expect("kept");
        }
        assert_eq!(read(home.path()).len(), MOST);
        assert_eq!(recall_in(home.path(), file), Some((place, vec![mark])));
    }

    #[test]
    fn only_files_still_there_are_recent() {
        let home = tempfile::tempdir().expect("a folder");
        let there = home.path().join("there.pdf");
        std::fs::write(&there, b"x").expect("written");
        let place = Place {
            page: 0,
            into: 0.0,
            zoom: Zoom::Width,
            spread: Spread::One,
            side: None,
            turn: Turn::default(),
        };
        keep_in(home.path(), &there, place.clone(), |_| {}).expect("kept");
        keep_in(home.path(), Path::new("/nowhere/gone.pdf"), place, |_| {}).expect("kept");
        let found = recent_in(home.path());
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("there.pdf"));
    }

    #[test]
    fn many_at_once_lose_nothing() {
        let home = tempfile::tempdir().expect("a folder");
        std::thread::scope(|s| {
            for n in 0..20 {
                let home = home.path();
                s.spawn(move || {
                    let place = Place {
                        page: n,
                        into: 0.0,
                        zoom: Zoom::Width,
                        spread: Spread::One,
                        side: None,
                        turn: Turn::default(),
                    };
                    keep_in(home, Path::new(&format!("/nowhere/{n}.pdf")), place, |_| {}).expect("kept");
                });
            }
        });
        assert_eq!(read(home.path()).len(), 20);
    }

    #[test]
    fn strange_settings_are_put_right() {
        let home = tempfile::tempdir().expect("a folder");
        assert_eq!(settings_in(home.path()), Settings::default());
        std::fs::write(home.path().join("settings.json"), br#"{"text":9000}"#).expect("written");
        assert_eq!(settings_in(home.path()).text, 300);
    }

    #[test]
    fn a_place_written_before_the_column_is_still_read() {
        let old: Place = serde_json::from_str(r#"{"page":2,"into":0.0,"zoom":"Width"}"#).expect("read");
        assert_eq!((old.page, old.spread, old.side), (2, Spread::One, None));
    }
}
