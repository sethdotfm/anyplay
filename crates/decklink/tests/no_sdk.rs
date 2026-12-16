//! The main build never needs the Blackmagic SDK, and AnyPlay never links it (ADR 0013).

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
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

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn main_build_needs_no_decklink_sdk() {
    let root = root();
    let mut all = Vec::new();
    files(&root, &mut all);
    let ext = |p: &Path, e: &str| p.extension().is_some_and(|x| x == e);

    // The helper folder holds no SDK header or dispatch file.
    for p in &all {
        let name = p.file_name().unwrap().to_string_lossy();
        assert!(
            !name.starts_with("DeckLinkAPI"),
            "SDK file in the repository: {}",
            p.display()
        );
    }

    // No Rust build script or manifest reads the SDK folder or names the SDK library.
    // The xtask target and its tests are the one place that names the variable.
    for p in &all {
        let rel = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let build_file = rel.ends_with("build.rs") || rel.ends_with("Cargo.toml");
        let body = text(p);
        if build_file {
            assert!(
                !body.contains("DECKLINK_SDK_DIR") && !body.contains("DeckLinkAPI"),
                "{rel} reads the SDK"
            );
        }
        if ext(p, "rs") && rel.starts_with("crates/") && !rel.contains("crates/decklink/tests/") {
            assert!(
                !body.contains("DeckLinkAPI") && !body.contains("DECKLINK_SDK_DIR"),
                "{rel} names the SDK"
            );
        }
    }

    // The helper is not a member of the Cargo workspace, so it is never linked into AnyPlay.
    let manifest = text(&root.join("Cargo.toml"));
    assert!(
        !manifest.contains("helpers"),
        "helpers/ is in the workspace"
    );

    // FFmpeg stays GPL-clean.
    for p in all
        .iter()
        .filter(|p| p.strip_prefix(&root).unwrap().starts_with("deps"))
    {
        assert!(
            !text(p).contains("--enable-nonfree"),
            "{} enables nonfree",
            p.display()
        );
    }
    assert!(root.join("helpers/decklink/CMakeLists.txt").is_file());
}
