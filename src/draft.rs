//! A PDF as it is being written on: what is in the fields of its form, its notes, and how it is saved. What is written in
//! a form goes only into a copy; notes also into the file itself, when asked.

use crate::notes::{self, Note};
use crate::turn::Turn;
use pdfcraft_annot::AppearanceCache;
use pdfcraft_cos::{CosError, Document as Cos, Object, SaveOptions, pdf_date, write_incremental};
use pdfcraft_forms::af::{Format, Validate};
use pdfcraft_forms::{Field, FieldAppearanceCache, FieldKind, FieldValue, FormError, flags};
use pdfcraft_render::{DocInfo, PageInfo, Xfa, inspect};
use std::fmt::Display;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// A place on a page to write in, or to press.
pub struct Spot {
    pub field: usize,
    pub widget: usize,
    pub page: usize,
    /// Left, top, right and bottom, in points from the top left corner of the page as it is seen.
    pub rect: [f32; 4],
}

/// Why a form cannot be filled here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barred {
    /// Its pages are made by Adobe's program when it is opened: here there is nothing to fill.
    Dynamic,
    /// Who made it does not allow it.
    Forbidden,
}

/// Why a field did not take what was written.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// Not a number; and whether its decimals come after a comma.
    Number {
        comma: bool,
    },
    /// Written another way, such as `dd/mm/yyyy`.
    Like(String),
    Between(Option<f64>, Option<f64>),
    /// More letters than this.
    Long(usize),
    Other,
}

#[derive(Clone)]
pub struct Draft {
    pub(crate) cos: Cos,
    /// Shared by all the drafts to go back to in which the form is the same.
    fields: Arc<Vec<Field>>,
    /// In the order of the Tab key. None if there is no form, or none to be filled.
    pub spots: Arc<Vec<Spot>>,
    /// Something was written in the form.
    pub filled: bool,
    /// In the order of the pages.
    pub notes: Arc<Vec<Note>>,
    pub(crate) sheets: Arc<Vec<PageInfo>>,
    /// Whether who made the file allows notes.
    pub notable: bool,
    /// Whether somebody signed it: any change to the file would undo that.
    pub signed: bool,
    /// Another number each time a note is moved: see `Paper`.
    pub(crate) moved: u32,
}

impl Draft {
    /// The file ready to be written on, and why its form cannot be, if so. None if it can only be read.
    pub fn open(bytes: &Arc<Vec<u8>>, password: Option<&str>, info: &DocInfo) -> (Option<Self>, Option<Barred>) {
        let read = catch_unwind(AssertUnwindSafe(|| {
            let cos = Cos::open_with_password(bytes.clone(), password).ok()?;
            let some = !info.fields.is_empty();
            let fields = if some { pdfcraft_forms::fields(&cos) } else { Vec::new() };
            let notes = if info.annotations.is_empty() {
                Vec::new()
            } else {
                notes::list(&cos, &info.pages)
            };
            Some((cos, fields, notes))
        }));
        let Ok(Some((cos, fields, notes))) = read else {
            return (None, None);
        };
        let signed = fields.iter().any(|f| {
            let value = |d: &Cos| d.get(f.obj).as_dict().is_some_and(|d| d.get(b"V").is_some());
            f.kind == FieldKind::Signature && value(&cos)
        });
        let (spots, barred) = match Self::places(&cos, &fields, info) {
            Ok(spots) => (spots, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let draft = Self {
            notable: cos.permissions().is_none_or(|p| p.annotate()),
            cos,
            fields: Arc::new(fields),
            spots: Arc::new(spots),
            filled: false,
            notes: Arc::new(notes),
            sheets: Arc::new(info.pages.clone()),
            signed,
            moved: 0,
        };
        (Some(draft), barred)
    }

    /// Where there is something to fill.
    fn places(cos: &Cos, fields: &[Field], info: &DocInfo) -> Result<Vec<Spot>, Barred> {
        if info.xfa == Some(Xfa::Dynamic) {
            return Err(Barred::Dynamic);
        }
        let mut spots = Vec::new();
        for (field, f) in fields.iter().enumerate() {
            if f.read_only() || matches!(f.kind, FieldKind::PushButton | FieldKind::Signature) {
                continue;
            }
            for (widget, w) in f.widgets.iter().enumerate() {
                let Some((page, seen)) = w.page.and_then(|page| Some((page, info.pages.get(page)?))) else {
                    continue;
                };
                if w.hidden || w.read_only {
                    continue;
                }
                let [x0, y0, x1, y1] = w.rect.map(|v| v as f32);
                let (a, b) = (seen.user_to_view(x0, y0), seen.user_to_view(x1, y1));
                let rect = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
                if rect[2] - rect[0] < 1.0 || rect[3] - rect[1] < 1.0 {
                    continue;
                }
                let spot = Spot {
                    field,
                    widget,
                    page,
                    rect,
                };
                spots.push((page, w.tab, spot));
            }
        }
        if !spots.is_empty() && cos.permissions().is_some_and(|p| !p.fill_forms()) {
            return Err(Barred::Forbidden);
        }
        spots.sort_by_key(|&(page, tab, _)| (page, tab));
        Ok(spots.into_iter().map(|(_, _, spot)| spot).collect())
    }

    /// The place, and the field it belongs to.
    pub fn at(&self, spot: usize) -> Option<(&Spot, &Field)> {
        let spot = self.spots.get(spot)?;
        Some((spot, self.fields.get(spot.field)?))
    }

    /// What is written in a field, its lines ended as they are here.
    pub fn text(&self, spot: usize) -> String {
        self.at(spot)
            .and_then(|(_, f)| f.value.first())
            .map(|v| v.replace("\r\n", "\n").replace('\r', "\n"))
            .unwrap_or_default()
    }

    /// What pressing a box or a round button gives: on, or off again where that may be.
    pub fn pressed(&self, spot: usize) -> Option<FieldValue> {
        let (spot, f) = self.at(spot)?;
        if f.widget_on(spot.widget) {
            return match f.kind {
                FieldKind::CheckBox => Some(FieldValue::Check(false)),
                _ => (!f.has(flags::NO_TOGGLE_TO_OFF)).then_some(FieldValue::Radio(None)),
            };
        }
        // Of more fields with one name, the first is written to: there this button would be another one.
        let first = self.fields.iter().position(|other| other.name == f.name) == Some(spot.field);
        if first {
            return Some(FieldValue::Widget(spot.widget));
        }
        let state = f.widgets.get(spot.widget)?.on_state.clone();
        Some(FieldValue::Radio(state))
    }

    /// Writes in a field, and says which pages look different now. A refused value changes nothing.
    pub fn set(&mut self, spot: usize, value: &FieldValue) -> Result<Vec<usize>, Refusal> {
        let Some((_, field)) = self.at(spot) else {
            return Err(Refusal::Other);
        };
        if let (FieldValue::Text(text), Some(most)) = (value, field.max_len)
            && text.chars().count() > most
        {
            return Err(Refusal::Long(most));
        }
        let mut cos = self.cos.clone();
        let done = catch_unwind(AssertUnwindSafe(|| {
            drop_xfa(&mut cos)?;
            pdfcraft_forms::set_value(&mut cos, &field.name, value)?;
            Ok::<_, FormError>(pdfcraft_forms::fields(&cos))
        }));
        let fields = match done {
            Ok(Ok(fields)) => fields,
            Ok(Err(FormError::Format(_) | FormError::Rejected(_))) => return Err(refusal(field)),
            _ => return Err(Refusal::Other),
        };
        // A calculated field may be on another page.
        let mut pages: Vec<usize> = (self.fields.iter().zip(&fields))
            .filter(|(old, new)| old != new)
            .flat_map(|(_, new)| new.widgets.iter().filter_map(|w| w.page))
            .collect();
        pages.sort_unstable();
        pages.dedup();
        self.cos = cos;
        self.fields = Arc::new(fields);
        self.filled = true;
        Ok(pages)
    }

    /// The first place where the two are filled differently.
    pub fn differs(&self, other: &Self) -> Option<usize> {
        let same = |field: usize| self.fields.get(field) == other.fields.get(field);
        self.spots.iter().position(|spot| !same(spot.field))
    }

    /// A letter written in the field that its font does not have.
    pub fn undrawn(&self, spot: usize) -> Option<char> {
        let (_, field) = self.at(spot)?;
        let all = pdfcraft_forms::undrawn_fields(&self.cos);
        all.into_iter().find(|(name, _)| *name == field.name).map(|(_, c)| c)
    }
}

/// Why a copy was not saved.
#[derive(Debug)]
pub enum Unsaved {
    /// Who made the file does not allow its pages to be turned.
    Forbidden,
    /// Something else has written in the file since it was read.
    Changed,
    Failed(String),
}

impl<E: Display> From<E> for Unsaved {
    fn from(why: E) -> Self {
        Self::Failed(why.to_string())
    }
}

/// How a file was when last read or written here: its length, and when it was changed.
pub type Stamp = Option<(u64, SystemTime)>;

pub fn stamp(path: &Path) -> Stamp {
    let about = std::fs::metadata(path).ok()?;
    Some((about.len(), about.modified().ok()?))
}

/// All it takes to write the document down, as it was filled, noted and turned.
pub struct Copy {
    /// None if it could only be read.
    pub draft: Option<Draft>,
    pub paper: Arc<Paper>,
    pub password: Option<Arc<str>>,
    pub pages: usize,
    pub original: PathBuf,
    pub turn: Turn,
}

impl Copy {
    /// Writes the copy, and never over the file it comes from.
    pub fn save(&self, to: &Path) -> Result<Stamp, Unsaved> {
        if same(to, &self.original) {
            return Err("this is the original".into());
        }
        self.put(to, None)
    }

    /// Writes in the file itself, unless it is no longer as it was then.
    pub fn save_over(&self, file: &Path, then: Stamp) -> Result<Stamp, Unsaved> {
        // One reached by a link is changed where it is, and the link stays.
        let file = file.canonicalize()?;
        if then.is_none() || stamp(&file) != then {
            return Err(Unsaved::Changed);
        }
        self.put(&file, Some(std::fs::metadata(&file)?.permissions()))
    }

    fn put(&self, to: &Path, rights: Option<std::fs::Permissions>) -> Result<Stamp, Unsaved> {
        let bytes = catch_unwind(AssertUnwindSafe(|| self.bytes())).map_err(|_| "the file is damaged")??;
        let folder = to.parent().filter(|f| !f.as_os_str().is_empty());
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = tempfile::Builder::new();
        // As readable as any other file one makes: a temporary one is for its owner alone.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        // Whole or not at all: a copy cut short would be worse than none.
        let mut file = builder.tempfile_in(folder.unwrap_or(Path::new(".")))?;
        file.write_all(&bytes)?;
        if let Some(rights) = rights {
            file.as_file().set_permissions(rights)?;
        }
        file.as_file().sync_all()?;
        file.persist(to)?;
        Ok(stamp(to))
    }

    /// The bytes of the copy, read again before anyone relies on them.
    fn bytes(&self) -> Result<Arc<Vec<u8>>, Unsaved> {
        let mut cos = match &self.draft {
            Some(draft) => draft.cos.clone(),
            None => Cos::open_with_password(self.paper.latest().1, self.password.as_deref())?,
        };
        if self.turn != Turn::default() {
            if cos.permissions().is_some_and(|p| !p.modify() && !p.assemble()) {
                return Err(Unsaved::Forbidden);
            }
            turn_pages(&mut cos, self.turn)?;
        }
        // What is written in a password field stays out of the file, as the standard asks.
        if pdfcraft_forms::has_password_values(&cos) {
            pdfcraft_forms::clear_password_values(&mut cos)?;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let options = SaveOptions {
            mod_date: Some(pdf_date(now.as_secs() as i64)),
            ..Default::default()
        };
        let bytes = Arc::new(write_incremental(&cos, &options)?);
        let again = inspect(bytes.clone(), self.password.as_deref()).map_err(|e| format!("{e:?}"))?;
        if again.pages.len() != self.pages {
            return Err("the copy lost some pages".into());
        }
        Ok(bytes)
    }

    pub fn is_original(&self, path: &Path) -> bool {
        same(path, &self.original)
    }
}

pub fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn refusal(field: &Field) -> Refusal {
    if let Validate::Range { min, max } = &field.actions.validate {
        // A date has limits too, but what is wrong is more likely how it is written.
        if !matches!(field.actions.format, Format::Date(_) | Format::Time(_)) {
            return Refusal::Between(*min, *max);
        }
    }
    match &field.actions.format {
        // The third and fourth of the styles Adobe numbers have the comma.
        Format::Number { sep, .. } | Format::Percent { sep, .. } => Refusal::Number {
            comma: matches!(sep, 2 | 3),
        },
        Format::Date(like) | Format::Time(like) | Format::Mask(like) => Refusal::Like(like.clone()),
        _ => Refusal::Other,
    }
}

/// Turns every page, besides how it is turned already.
pub fn turn_pages(cos: &mut Cos, turn: Turn) -> Result<(), CosError> {
    if turn == Turn::default() {
        return Ok(());
    }
    for page in pdfcraft_model::pages(cos) {
        let turned = page.rotation(cos) + 90 * i64::from(turn.quarters());
        cos.update_dict(page.obj, |d| d.set(b"Rotate".to_vec(), Object::Int(turned % 360)))?;
    }
    Ok(())
}

/// Some forms are described twice, and Adobe's program would show the other description, still empty.
fn drop_xfa(cos: &mut Cos) -> Result<(), CosError> {
    let Some(root) = cos.root() else {
        return Ok(());
    };
    let Some(entry) = cos.get(root).as_dict().and_then(|d| d.get(b"AcroForm").cloned()) else {
        return Ok(());
    };
    if let Some(form) = entry.as_ref() {
        if cos.get(form).as_dict().is_some_and(|d| d.get(b"XFA").is_some()) {
            cos.update_dict(form, |d| {
                d.remove(b"XFA");
            })?;
        }
        return Ok(());
    }
    let mut entry = entry;
    if entry.as_dict_mut().and_then(|d| d.remove(b"XFA")).is_some() {
        cos.update_dict(root, |d| d.set(b"AcroForm".to_vec(), entry))?;
    }
    Ok(())
}

/// The bytes, and after how many changes.
struct Ready {
    edition: u32,
    bytes: Arc<Vec<u8>>,
    /// What the file leaves to who opens it to draw, once drawn: with many notes that is most of the work.
    fields: FieldAppearanceCache,
    notes: AppearanceCache,
    /// A note is not drawn anew when it changes place: when this is another, all of them are.
    moved: u32,
}

/// The PDF the drawing threads read. It changes with what is written on it.
pub struct Paper {
    /// How many times it has changed, and the last change until somebody needs its bytes.
    next: Mutex<(u32, Option<Box<Draft>>)>,
    ready: Mutex<Ready>,
    /// The bytes of the file, for when all is undone.
    file: Arc<Vec<u8>>,
}

impl Paper {
    pub fn new(bytes: Arc<Vec<u8>>, draft: Option<&Draft>) -> Self {
        // Some files leave it to who opens them to draw what is in the fields, and the notes.
        let draft = draft.filter(|draft| !draft.fields.is_empty() || !draft.notes.is_empty());
        Self {
            next: Mutex::new((0, draft.map(|draft| Box::new(draft.clone())))),
            ready: Mutex::new(Ready {
                edition: 0,
                bytes: bytes.clone(),
                fields: FieldAppearanceCache::default(),
                notes: AppearanceCache::default(),
                moved: 0,
            }),
            file: bytes,
        }
    }

    /// Never waits for a drawing thread that is making the bytes.
    pub fn change(&self, draft: &Draft) {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        *next = (next.0 + 1, Some(Box::new(draft.clone())));
    }

    /// The bytes as they are now. Slow after a change: not for the thread of the window.
    pub fn latest(&self) -> (u32, Arc<Vec<u8>>) {
        let mut ready = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
        let (edition, changed) = {
            let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
            (next.0, next.1.take())
        };
        if let Some(draft) = changed {
            let ready = &mut *ready;
            ready.edition = edition;
            // If it cannot be drawn anew, better the pages of before than none.
            if let Ok(bytes) = catch_unwind(AssertUnwindSafe(|| ready.drawn(&draft))) {
                ready.bytes = bytes.map_or_else(|| self.file.clone(), Arc::new);
            }
        }
        (ready.edition, ready.bytes.clone())
    }
}

impl Ready {
    /// None if there is nothing to add to the file.
    fn drawn(&mut self, draft: &Draft) -> Option<Vec<u8>> {
        if self.moved != draft.moved {
            self.notes.clear();
            self.moved = draft.moved;
        }
        let cos = &draft.cos;
        // Looking for fields goes through the whole file.
        let filled = (!draft.fields.is_empty())
            .then(|| pdfcraft_forms::with_field_appearances_cached(cos, &mut self.fields))
            .flatten();
        let cos = filled.as_ref().unwrap_or(cos);
        let noted = (!draft.notes.is_empty())
            .then(|| pdfcraft_annot::with_missing_appearances_cached(cos, &mut self.notes))
            .flatten();
        let cos = noted.as_ref().unwrap_or(cos);
        let changed = filled.is_some() || noted.is_some() || cos.is_modified();
        changed.then(|| write_incremental(cos, &SaveOptions::default()).ok())?
    }
}

/// A name for what is made of a file, next to it, that no other file there has.
pub fn beside(path: &Path, filled: &str, kind: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    // The copy of a copy is not called "filled filled".
    let trimmed = stem.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    let base = trimmed
        .strip_suffix(filled)
        .map(str::trim_end)
        .filter(|s| !s.is_empty());
    let base = base.unwrap_or(&stem);
    let mut to = path.with_file_name(format!("{base} {filled}.{kind}"));
    let mut number = 2;
    while to.exists() {
        to = path.with_file_name(format!("{base} {filled} {number}.{kind}"));
        number += 1;
    }
    to
}

/// The size of the letters in a field, in points, if it says.
pub fn letters(field: &Field) -> Option<f32> {
    let words: Vec<&str> = field.da.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "Tf")?;
    words.get(at.checked_sub(1)?)?.parse().ok().filter(|size| *size > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/form.pdf")
    }

    fn read(path: &Path) -> Draft {
        let bytes = Arc::new(std::fs::read(path).expect("it is there"));
        let info = inspect(bytes.clone(), None).expect("it is a PDF");
        let (draft, barred) = Draft::open(&bytes, None, &info);
        assert_eq!(barred, None);
        draft.expect("it can be written on")
    }

    fn copy(form: &Draft, turn: Turn) -> Copy {
        let bytes = Arc::new(std::fs::read(file()).expect("it is there"));
        Copy {
            draft: Some(form.clone()),
            paper: Arc::new(Paper::new(bytes, None)),
            password: None,
            pages: 2,
            original: file(),
            turn,
        }
    }

    fn spot(form: &Draft, name: &str, widget: usize) -> usize {
        (0..form.spots.len())
            .find(|&ix| form.at(ix).is_some_and(|(s, f)| f.name == name && s.widget == widget))
            .expect("the field is there")
    }

    fn write(form: &mut Draft, name: &str, text: &str) -> Result<Vec<usize>, Refusal> {
        let at = spot(form, name, 0);
        form.set(at, &FieldValue::Text(text.into()))
    }

    #[test]
    fn a_filled_copy_keeps_everything_and_the_original_is_untouched() {
        let before = std::fs::read(file()).expect("it is there");
        let mut form = read(&file());
        // The total is worked out, not written: it is no place to write in.
        assert!((0..form.spots.len()).all(|ix| form.at(ix).is_some_and(|(_, f)| f.name != "total")));
        assert_eq!(write(&mut form, "name", "Mario Rossi"), Ok(vec![0]));
        assert_eq!(write(&mut form, "place", "Napoli"), Ok(vec![1]));
        write(&mut form, "a", "10.5").expect("a number");
        write(&mut form, "b", "2").expect("a number");
        write(&mut form, "notes", "one\ntwo").expect("some text");
        let agree = spot(&form, "agree", 0);
        let on = form.pressed(agree).expect("a box");
        form.set(agree, &on).expect("it goes on");
        let green = spot(&form, "colour", 1);
        let on = form.pressed(green).expect("a button");
        form.set(green, &on).expect("it goes on");
        let city = spot(&form, "city", 0);
        form.set(city, &FieldValue::ChoiceIndices(vec![2])).expect("a city");

        let home = tempfile::tempdir().expect("a folder");
        let to = home.path().join("copy.pdf");
        copy(&form, Turn::default()).save(&to).expect("it is saved");
        let copy = read(&to);
        let value = |name: &str| {
            let f = copy.fields.iter().find(|f| f.name == name).expect("the field is there");
            f.value.first().cloned().unwrap_or_default()
        };
        assert_eq!(value("name"), "Mario Rossi");
        assert_eq!(value("place"), "Napoli");
        assert_eq!(value("total"), "12.5");
        assert_eq!(value("colour"), "green");
        assert_eq!(value("city"), "Torino");
        assert_eq!(copy.text(spot(&copy, "notes", 0)), "one\ntwo");
        assert!(copy.at(agree).is_some_and(|(_, f)| f.widget_on(0)));
        assert_eq!(std::fs::read(file()).expect("it is there"), before);
    }

    #[test]
    fn a_copy_is_saved_as_it_was_turned() {
        let home = tempfile::tempdir().expect("a folder");
        let turned = |copy: Copy, name: &str| {
            let to = home.path().join(name);
            copy.save(&to).expect("it is saved");
            let info = inspect(Arc::new(std::fs::read(&to).expect("it is there")), None).expect("it is a PDF");
            info.pages.iter().map(|p| p.rotation).collect::<Vec<_>>()
        };
        let mut form = read(&file());
        write(&mut form, "name", "Mario Rossi").expect("some text");
        assert_eq!(turned(copy(&form, Turn::default().left()), "form.pdf"), [270, 270]);
        assert_eq!(read(&home.path().join("form.pdf")).text(0), "Mario Rossi");
        // One without a form, or with nothing written in it, turns too.
        let mut plain = copy(&form, Turn::default().right());
        plain.draft = None;
        assert_eq!(turned(plain, "plain.pdf"), [90, 90]);
    }

    #[test]
    fn what_changes_between_two_forms_is_told() {
        let mut before = read(&file());
        // The first change also works out the total, on the first page.
        write(&mut before, "name", "Mario Rossi").expect("some text");
        let mut after = before.clone();
        assert_eq!(before.differs(&after), None);
        assert_eq!(write(&mut after, "place", "Napoli"), Ok(vec![1]));
        assert_eq!(before.differs(&after), Some(spot(&before, "place", 0)));
    }

    #[test]
    fn a_box_goes_off_again() {
        let mut form = read(&file());
        let agree = spot(&form, "agree", 0);
        for expected in [true, false, true] {
            let value = form.pressed(agree).expect("a box");
            form.set(agree, &value).expect("it is pressed");
            assert_eq!(form.at(agree).map(|(_, f)| f.widget_on(0)), Some(expected));
        }
    }

    #[test]
    fn what_does_not_fit_a_field_is_refused() {
        let mut form = read(&file());
        assert_eq!(write(&mut form, "a", "ten"), Err(Refusal::Number { comma: false }));
        assert_eq!(write(&mut form, "code", "abcdef"), Err(Refusal::Long(5)));
        assert_eq!(
            write(&mut form, "date", "soon"),
            Err(Refusal::Like("dd/mm/yyyy".into()))
        );
        assert_eq!(form.text(spot(&form, "date", 0)), "");
        assert!(write(&mut form, "date", "31/12/2026").is_ok());
    }

    #[test]
    fn the_original_is_never_written_over() {
        assert!(copy(&read(&file()), Turn::default()).save(&file()).is_err());
    }

    #[test]
    fn the_file_itself_is_written_only_if_nobody_else_did() {
        let home = tempfile::tempdir().expect("a folder");
        let mine = home.path().join("mine.pdf");
        std::fs::copy(file(), &mine).expect("copied");
        let mut form = read(&mine);
        write(&mut form, "name", "Mario Rossi").expect("some text");
        let mut copy = copy(&form, Turn::default());
        copy.original = mine.clone();
        let then = stamp(&mine);
        let now = copy.save_over(&mine, then).expect("it is saved");
        assert_eq!(read(&mine).text(0), "Mario Rossi");
        // Again, over what was just written; and not after another program.
        let now = copy.save_over(&mine, now).expect("it is saved again");
        std::fs::write(&mine, b"%PDF-1.7 another").expect("written");
        assert!(matches!(copy.save_over(&mine, now), Err(Unsaved::Changed)));
        assert_eq!(std::fs::read(&mine).expect("it is there"), b"%PDF-1.7 another");
    }

    #[test]
    fn the_threads_that_draw_get_the_filled_pages() {
        let mut form = read(&file());
        let bytes = Arc::new(std::fs::read(file()).expect("it is there"));
        let paper = Paper::new(bytes, Some(&form));
        let (first, old) = paper.latest();
        write(&mut form, "name", "Mario Rossi").expect("some text");
        paper.change(&form);
        let (second, new) = paper.latest();
        assert!(second > first && new.len() > old.len());
        assert!(Arc::ptr_eq(&new, &paper.latest().1));
        // All undone: the pages of the file, and not the last ones drawn.
        paper.change(&read(&file()));
        assert_eq!(paper.latest().1.len(), old.len());
    }

    #[test]
    fn a_plain_document_has_no_form() {
        let path = file().with_file_name("sample.pdf");
        let plain = read(&path);
        assert!(plain.spots.is_empty() && plain.notes.is_empty() && plain.notable && !plain.signed);
    }

    #[test]
    fn copies_have_names_of_their_own() {
        let home = tempfile::tempdir().expect("a folder");
        let at = |name: &str| home.path().join(name);
        assert_eq!(beside(&at("form.pdf"), "filled", "pdf"), at("form filled.pdf"));
        std::fs::write(at("form filled.pdf"), "").expect("written");
        assert_eq!(beside(&at("form.pdf"), "filled", "pdf"), at("form filled 2.pdf"));
        assert_eq!(beside(&at("form filled.pdf"), "filled", "pdf"), at("form filled 2.pdf"));
        assert_eq!(
            beside(&at("form 2026.pdf"), "filled", "pdf"),
            at("form 2026 filled.pdf")
        );
    }
}
