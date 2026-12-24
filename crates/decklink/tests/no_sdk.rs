//! The main build never needs the Blackmagic SDK, and AnyPlay never links it (ADR 0013).

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let read = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in read.flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "target" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// Lossy, so one byte that is not UTF-8 cannot hide the rest of a file.
fn text(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn main_build_needs_no_decklink_sdk() {
    let root = root();
    let mut all = Vec::new();
    files(&root, &mut all);
    let ext = |p: &Path, e: &str| p.extension().is_some_and(|x| x == e);

    // No folder holds an SDK header or dispatch file.
    for p in &all {
        let name = p.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(
            !name.starts_with("decklinkapi"),
            "SDK file in the repository: {}",
            p.display()
        );
    }

    for p in &all {
        let rel = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // Notes can name anything: no build reads them.
        if ext(p, "md") {
            continue;
        }
        let body = text(p);
        // Only the helper source, its xtask target, the CI job and these tests name the SDK, so
        // a new crate or folder cannot start to need it.
        let allowed = rel.starts_with("helpers/decklink/")
            || rel == "xtask/src/decklink.rs"
            || rel == "xtask/src/main.rs"
            || rel == ".github/workflows/decklink-helper.yml"
            || rel.starts_with("docs/")
            || rel == "crates/decklink/tests/no_sdk.rs";
        assert!(
            allowed || !(body.contains("DECKLINK_SDK_DIR") || body.contains("DeckLinkAPI")),
            "{rel} names the DeckLink SDK"
        );
        // The helper is in no Cargo package, so it is never linked into AnyPlay.
        if rel.ends_with("Cargo.toml") {
            assert!(!body.contains("helpers"), "{rel} names helpers/");
        }
        // FFmpeg stays GPL-clean, whichever script builds it.
        assert!(
            rel == "crates/decklink/tests/no_sdk.rs" || !body.contains("--enable-nonfree"),
            "{rel} enables nonfree"
        );
    }
    assert!(root.join("helpers/decklink/CMakeLists.txt").is_file());
}
