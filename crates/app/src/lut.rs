//! The LUT of the picture: the file the operator loads, or a built-in log to Rec.709 transform.
//! A built-in is written as a `.cube` file, because mpv reads its LUT from a file (ADR 0012).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyplay_probe::{Cube, LutSource, LutState, Transform};
use anyplay_ui::labels;
use anyplay_ui::model::LutView;

/// Points on each side of a built-in cube. A log curve needs more than the usual 33.
const BUILTIN_SIZE: usize = 65;

/// What a slot of LOG TO 709 holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    /// The factory LUT of this place.
    #[default]
    Own,
    /// The factory LUT of another place. The one of this place is `Own`.
    Factory(Transform),
    /// The operator's file.
    File(PathBuf),
}

impl Slot {
    /// The factory LUT `t` in the slot at `index`, in its one form.
    pub fn factory(index: usize, t: Transform) -> Self {
        if Transform::ALL.get(index) == Some(&t) {
            Slot::Own
        } else {
            Slot::Factory(t)
        }
    }

    /// The factory LUT that the slot at `index` gives, `None` for a file.
    fn transform(&self, index: usize) -> Option<Transform> {
        match self {
            Slot::Own => Transform::ALL.get(index).copied(),
            Slot::Factory(t) => Some(*t),
            Slot::File(_) => None,
        }
    }
}

fn place(t: Transform) -> Option<usize> {
    Transform::ALL.iter().position(|x| *x == t)
}

fn factory_label(t: Transform) -> Option<String> {
    place(t).map(|i| labels::TRANSFORMS[i].to_owned())
}

#[derive(Default)]
pub struct Lut {
    state: LutState,
    /// The cube on disk that mpv reads: a clean copy of the loaded file, or a written built-in.
    file: Option<PathBuf>,
    slots: [Slot; 4],
    /// The slot in use. Kept, not looked up: two slots can hold the same file.
    slot: Option<usize>,
    /// Holds the written cubes. Removed with the `Lut`.
    dir: Option<PathBuf>,
}

/// The file dialog for a LUT. It starts in `start` when that folder exists.
pub async fn pick(start: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new().add_filter("LUT", &["cube"]);
    if let Some(dir) = start.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let file = dialog.pick_file().await?;
    Some(file.path().to_path_buf())
}

/// The `.cube` files in `dir`, by name. Reads the folder only; a file is parsed when chosen.
/// macOS writes a `._` file beside each file on an exFAT drive. It is not a LUT.
pub fn library(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("cube"))
        })
        .collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    files
}

impl Lut {
    /// `slots` as the settings file has them. A file is read only when its slot is chosen, and
    /// the picture keeps its LUT.
    pub fn set_slots(&mut self, slots: [Slot; 4]) {
        let changed = self.slot.is_some_and(|i| self.slots[i] != slots[i]);
        self.slots = slots;
        if changed {
            self.slot = self.slot_in_use();
        }
    }

    /// The slot that holds the LUT in use. A factory LUT takes its own place when that has it.
    fn slot_in_use(&self) -> Option<usize> {
        match &self.state.active()?.source {
            LutSource::File(p) => {
                let held = |s: &Slot| matches!(s, Slot::File(f) if f == p);
                self.slots.iter().position(held)
            }
            LutSource::Builtin(t) => {
                let gives = |i: &usize| self.slots[*i].transform(*i) == Some(*t);
                place(*t).filter(gives).or_else(|| (0..4).find(gives))
            }
        }
    }

    pub fn slots(&self) -> &[Slot; 4] {
        &self.slots
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// The file name, or the label of a factory LUT.
    pub fn name(&self) -> Option<String> {
        let active = self.state.active()?;
        Some(match &active.source {
            LutSource::Builtin(t) => factory_label(*t).unwrap_or_else(|| active.name.clone()),
            LutSource::File(_) => active.name.clone(),
        })
    }

    /// Options for the next core, so a new file keeps the LUT.
    pub fn options(&self) -> Vec<(String, String)> {
        anyplay_player::lut::options(self.path())
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect()
    }

    pub fn view(&self) -> LutView {
        LutView {
            name: self.name(),
            is_file: self.loaded_file().is_some(),
            slot: self.slot,
            slots: self.slots.each_ref().map(|s| match s {
                Slot::Own => None,
                Slot::Factory(t) => factory_label(*t),
                Slot::File(p) => {
                    let name = p.file_name().unwrap_or(p.as_os_str());
                    Some(name.to_string_lossy().into_owned())
                }
            }),
            fault: self.state.fault().map(str::to_owned),
            library: Vec::new(),
        }
    }

    /// The file that the operator loaded, not a written built-in.
    fn loaded_file(&self) -> Option<&Path> {
        match &self.state.active()?.source {
            LutSource::File(p) => Some(p),
            LutSource::Builtin(_) => None,
        }
    }

    /// A bad file keeps the old LUT and shows a fault.
    pub fn load(&mut self, path: &Path) {
        if self.read(path) {
            self.slot = self.slot_in_use();
        }
    }

    fn read(&mut self, path: &Path) -> bool {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let old = self.state.clone();
                let Ok(cube) = self.state.load_file(path, &text) else {
                    return false;
                };
                // The lut3d filter refuses keywords that the parser reads or skips.
                match self.write_cube("file", &cube) {
                    Ok(copy) => {
                        self.file = Some(copy);
                        true
                    }
                    Err(e) => {
                        self.state = old;
                        self.state.fail(e.to_string());
                        false
                    }
                }
            }
            Err(e) => {
                self.state.fail(e.to_string());
                false
            }
        }
    }

    /// The factory LUT of place `index`, whatever the slots hold.
    pub fn load_factory(&mut self, index: usize) {
        if let Some(&t) = Transform::ALL.get(index)
            && self.use_factory(t)
        {
            self.slot = self.slot_in_use();
        }
    }

    fn use_factory(&mut self, t: Transform) -> bool {
        match self.write_cube(t.id(), &t.cube(BUILTIN_SIZE)) {
            Ok(path) => {
                self.state.select(t);
                self.file = Some(path);
                true
            }
            Err(e) => {
                self.state.fail(e.to_string());
                false
            }
        }
    }

    /// The LUT of a slot. A file that is gone keeps its slot, because the drive may come back.
    pub fn select_slot(&mut self, index: usize) {
        let Some(slot) = self.slots.get(index) else {
            return;
        };
        let used = match (slot.transform(index), slot.clone()) {
            (Some(t), _) => self.use_factory(t),
            (None, Slot::File(path)) => self.read(&path),
            (None, _) => false,
        };
        if used {
            self.slot = Some(index);
        }
    }

    /// The LUT in use takes the slot. With no LUT in use nothing changes.
    pub fn replace_slot(&mut self, index: usize) {
        let Some(held) = self.state.active().map(|a| match &a.source {
            LutSource::File(p) => Slot::File(p.clone()),
            LutSource::Builtin(t) => Slot::factory(index, *t),
        }) else {
            return;
        };
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = held;
            self.slot = Some(index);
        }
    }

    /// Each slot is its factory LUT again. The LUT in use stays on the picture.
    pub fn reset_slots(&mut self) {
        self.slots = Default::default();
        self.slot = self.slot_in_use();
    }

    pub fn clear(&mut self) {
        self.state.clear();
        self.file = None;
        self.slot = None;
    }

    fn write_cube(&mut self, name: &str, cube: &Cube) -> std::io::Result<PathBuf> {
        let dir = match &self.dir {
            Some(d) => d.clone(),
            None => {
                // One folder per `Lut`: its drop removes the folder, and another `Lut` may live
                // in this process (the tests run in parallel).
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                let d =
                    std::env::temp_dir().join(format!("anyplay-lut-{}-{n}", std::process::id()));
                std::fs::create_dir_all(&d)?;
                self.dir = Some(d.clone());
                d
            }
        };
        let path = dir.join(format!("{name}.cube"));
        std::fs::write(&path, cube.to_text())?;
        Ok(path)
    }
}

impl Drop for Lut {
    fn drop(&mut self) {
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_built_in_is_written_and_cleared() {
        let mut l = Lut::default();
        l.select_slot(0);
        let p = l.path().unwrap().to_path_buf();
        assert!(
            std::fs::read_to_string(&p)
                .unwrap()
                .contains("LUT_3D_SIZE 65")
        );
        assert_eq!(l.view().slot, Some(0));
        assert!(!l.view().is_file);
        l.clear();
        assert!(l.path().is_none());
        drop(l);
        assert!(!p.exists());
    }

    #[test]
    fn a_bad_file_keeps_the_old_lut() {
        let mut l = Lut::default();
        l.select_slot(1);
        let old = l.path().map(Path::to_path_buf);
        l.load(Path::new("/no/such/file.cube"));
        assert_eq!(l.path().map(Path::to_path_buf), old);
        assert!(l.view().fault.is_some());
    }

    /// A folder with valid `.cube` files, removed on drop.
    struct Cubes(PathBuf);

    impl Cubes {
        fn new(name: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("anyplay-slots-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }

        fn file(&self, name: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, Transform::VLog.cube(2).to_text()).unwrap();
            p
        }
    }

    impl Drop for Cubes {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_filter_gets_a_clean_copy_of_a_loaded_file() {
        let d = Cubes::new("clean");
        let a = d.file("A.cube");
        let table = std::fs::read_to_string(&a).unwrap();
        // The lut3d filter refuses a keyword that it does not know between the size and the table.
        let odd = table.replace("LUT_3D_SIZE 2\n", "LUT_3D_SIZE 2\nVENDOR abc\n");
        std::fs::write(&a, format!("\u{feff}{odd}")).unwrap();
        let mut l = Lut::default();
        l.load(&a);
        assert_eq!(l.view().fault, None);
        assert_eq!(l.view().name.as_deref(), Some("A.cube"));
        let copy = l.path().unwrap().to_path_buf();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), table);
        drop(l);
        assert!(!copy.exists() && a.exists());
    }

    fn file_in(p: &Path) -> Slot {
        Slot::File(p.to_path_buf())
    }

    #[test]
    fn a_factory_lut_goes_into_any_slot() {
        let mut l = Lut::default();
        l.load_factory(2);
        // The COLOR tab takes `name`, SETTINGS the view.
        assert_eq!(l.name().as_deref(), Some(labels::V_LOG));
        assert_eq!(l.view().name.as_deref(), Some(labels::V_LOG));
        assert_eq!(l.view().slot, Some(2));
        l.replace_slot(0);
        assert_eq!(l.slots()[0], Slot::Factory(Transform::VLog));
        assert_eq!(l.view().slots[0].as_deref(), Some(labels::V_LOG));
        assert_eq!(l.view().slot, Some(0));
        // The slot gives that LUT, and the menu shows the factory place before a copy.
        l.load_factory(0);
        assert_eq!(l.view().slot, None, "no slot has S-LOG3 now");
        l.select_slot(0);
        assert_eq!(l.view().name.as_deref(), Some(labels::V_LOG));
        l.load_factory(2);
        assert_eq!(l.view().slot, Some(2));
        // Its own factory LUT is saved as the slot's own.
        l.load_factory(0);
        l.replace_slot(0);
        assert_eq!(l.slots(), &<[Slot; 4]>::default());
        assert_eq!(l.view().slots, <[Option<String>; 4]>::default());
        l.load_factory(9);
        assert_eq!(l.view().slot, Some(0));
    }

    #[test]
    fn a_loaded_file_replaces_a_slot() {
        let d = Cubes::new("replace");
        let (a, b) = (d.file("A.cube"), d.file("B.cube"));
        let mut l = Lut::default();
        // With no LUT in use nothing changes.
        l.replace_slot(1);
        assert_eq!(l.slots(), &<[Slot; 4]>::default());

        l.load(&a);
        assert!(l.view().is_file);
        assert_eq!(l.view().slot, None);
        l.replace_slot(1);
        assert_eq!(l.view().slot, Some(1));
        assert_eq!(l.view().slots[1].as_deref(), Some("A.cube"));
        // The slot now gives the file, and its neighbor still the built-in.
        l.select_slot(0);
        assert!(!l.view().is_file);
        l.select_slot(1);
        assert_eq!(l.loaded_file(), Some(a.as_path()));
        // The same file in a second slot: the second one is in use.
        l.replace_slot(3);
        assert_eq!(l.view().slot, Some(3));
        // A slot that holds a file is replaced too.
        l.load(&b);
        l.replace_slot(1);
        assert_eq!(l.slots()[1], file_in(&b));
        // LOAD of a file that a slot holds shows that slot.
        l.clear();
        assert_eq!(l.view().slot, None);
        l.load(&a);
        assert_eq!(l.view().slot, Some(3));
        l.replace_slot(9);
        assert_eq!(l.view().slot, Some(3));
    }

    #[test]
    fn reset_brings_the_built_ins_back_and_keeps_the_picture() {
        let d = Cubes::new("reset");
        let a = d.file("A.cube");
        let mut l = Lut::default();
        l.set_slots([file_in(&a), Slot::Own, Slot::Own, Slot::Own]);
        l.select_slot(0);
        l.reset_slots();
        assert_eq!(l.slots(), &<[Slot; 4]>::default());
        assert_eq!(l.loaded_file(), Some(a.as_path()));
        assert_eq!(l.view().slot, None);
        l.select_slot(0);
        assert!(!l.view().is_file);
        assert_eq!(l.view().slot, Some(0));
    }

    #[test]
    fn slots_from_another_window_keep_the_picture() {
        let d = Cubes::new("other");
        let (a, b) = (d.file("A.cube"), d.file("B.cube"));
        let mut l = Lut::default();
        l.load(&a);
        l.replace_slot(1);
        // The slot in use did not change.
        l.set_slots([file_in(&b), file_in(&a), Slot::Own, Slot::Own]);
        assert_eq!(l.view().slot, Some(1));
        // The other window put a different file in it.
        l.set_slots([Slot::Own, file_in(&b), Slot::Own, Slot::Own]);
        assert_eq!(l.view().slot, None);
        assert_eq!(l.loaded_file(), Some(a.as_path()));
    }

    #[test]
    fn a_slot_with_a_missing_file_keeps_the_old_lut_and_shows_a_fault() {
        let gone = PathBuf::from("/no/such/Gone.cube");
        let mut l = Lut::default();
        l.set_slots([Slot::Own, file_in(&gone), Slot::Own, Slot::Own]);
        l.select_slot(0);
        let old = l.path().map(Path::to_path_buf);
        l.select_slot(1);
        assert_eq!(l.path().map(Path::to_path_buf), old);
        assert_eq!(l.view().slot, Some(0));
        assert!(l.view().fault.is_some());
        assert_eq!(l.slots()[1], file_in(&gone));
    }
}
