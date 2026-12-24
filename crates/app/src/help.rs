//! HELP: the documentation of `site/docs`, which ships in the package and opens in the browser
//! from its file, with no network.

use eframe::egui;
use std::path::{Path, PathBuf};

/// Where `index.html` can be for the program `exe`, in the order to try.
fn candidates(exe: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe.parent() {
        // The Mac bundle: Contents/MacOS/anyplay beside Contents/Resources.
        if let Some(contents) = dir.parent() {
            out.push(contents.join("Resources/docs/index.html"));
        }
        // The Windows folder.
        out.push(dir.join("docs").join("index.html"));
    }
    // A dev checkout, after `cargo xtask docs`.
    out.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/site/offline/index.html"));
    out
}

/// The first page of the documentation for the program `exe`, or `None` with no copy.
pub fn index(exe: &Path) -> Option<PathBuf> {
    candidates(exe).into_iter().find(|p| p.is_file())
}

/// The `file:` address of an absolute path, with its drive letter or share and its odd characters.
pub fn file_url(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(String::from)
}

/// Opens the documentation in the browser. eframe starts it after the frame.
pub fn open(ctx: &egui::Context) {
    let url = std::env::current_exe()
        .ok()
        .and_then(|exe| index(&exe))
        .and_then(|page| file_url(&page));
    match url {
        Some(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
        None => eprintln!("help: no documentation beside the app"),
    }
}
