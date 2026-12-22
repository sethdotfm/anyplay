//! The LUT of the picture: the file the operator loads, or a built-in log to Rec.709 transform.
//! A built-in is written as a `.cube` file, because mpv reads its LUT from a file (ADR 0012).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyplay_probe::{LutSource, LutState, Transform};
use anyplay_ui::model::LutView;

/// Points on each side of a built-in cube. A log curve needs more than the usual 33.
const BUILTIN_SIZE: usize = 65;

#[derive(Default)]
pub struct Lut {
    state: LutState,
    /// The cube on disk that mpv reads: the loaded file, or a written built-in.
    file: Option<PathBuf>,
    /// Holds the written built-ins. Removed with the `Lut`.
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
    pub fn path(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn name(&self) -> Option<String> {
        self.state.active().map(|a| a.name.clone())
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
            builtin: match self.state.active().map(|a| &a.source) {
                Some(LutSource::Builtin(t)) => Transform::ALL.iter().position(|x| x == t),
                _ => None,
            },
            fault: self.state.fault().map(str::to_owned),
            library: Vec::new(),
        }
    }

    /// A bad file keeps the old LUT and shows a fault.
    pub fn load(&mut self, path: &Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if self.state.load_file(path, &text).is_ok() {
                    self.file = Some(path.to_path_buf());
                }
            }
            Err(e) => self.state.fail(e.to_string()),
        }
    }

    pub fn select_transform(&mut self, index: usize) {
        let Some(&t) = Transform::ALL.get(index) else {
            return;
        };
        match self.write_builtin(t) {
            Ok(path) => {
                self.state.select(t);
                self.file = Some(path);
            }
            Err(e) => self.state.fail(e.to_string()),
        }
    }

    pub fn clear(&mut self) {
        self.state.clear();
        self.file = None;
    }

    fn write_builtin(&mut self, t: Transform) -> std::io::Result<PathBuf> {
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
        let path = dir.join(format!("{}.cube", t.id()));
        std::fs::write(&path, t.cube(BUILTIN_SIZE).to_text())?;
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
        l.select_transform(0);
        let p = l.path().unwrap().to_path_buf();
        assert!(
            std::fs::read_to_string(&p)
                .unwrap()
                .contains("LUT_3D_SIZE 65")
        );
        assert_eq!(l.view().builtin, Some(0));
        l.clear();
        assert!(l.path().is_none());
        drop(l);
        assert!(!p.exists());
    }

    #[test]
    fn a_bad_file_keeps_the_old_lut() {
        let mut l = Lut::default();
        l.select_transform(1);
        let old = l.path().map(Path::to_path_buf);
        l.load(Path::new("/no/such/file.cube"));
        assert_eq!(l.path().map(Path::to_path_buf), old);
        assert!(l.view().fault.is_some());
    }
}
