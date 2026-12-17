//! The main build never needs the NDI SDK, and AnyPlay never links it (ADR 0013).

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
        let name = entry.file_name();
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

#[test]
fn main_build_needs_no_ndi_sdk() {
    let root = root();
    let mut all = Vec::new();
    files(&root, &mut all);
    for p in &all {
        let name = p.file_name().unwrap().to_string_lossy();
        // The SDK headers (Processing.NDI.*.h) and runtime libraries never sit in the repository.
        assert!(
            !name.starts_with("Processing.NDI") && !name.contains("libndi"),
            "NDI SDK file in the repository: {}",
            p.display()
        );
        let rel = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let body = std::fs::read_to_string(p).unwrap_or_default();
        // No Rust manifest or build script reads the SDK folder or names the SDK library.
        if rel.ends_with("build.rs") || rel.ends_with("Cargo.toml") {
            assert!(
                !body.contains("NDI_SDK_DIR") && !body.contains("Processing.NDI"),
                "{rel} needs the NDI SDK"
            );
        }
        // Only the helper source, its xtask target, the CI job and the docs name the variable.
        if body.contains("NDI_SDK_DIR") {
            let allowed = rel.starts_with("helpers/ndi/")
                || rel == "xtask/src/ndi.rs"
                || rel == "xtask/src/main.rs"
                || rel == ".github/workflows/ndi-helper.yml"
                || rel.starts_with("docs/")
                || rel == "crates/ndi/tests/no_sdk.rs";
            assert!(allowed, "{rel} names NDI_SDK_DIR");
        }
    }
    // The helper job only builds with the SDK, and the release upload stays off.
    let job = std::fs::read_to_string(root.join(".github/workflows/ndi-helper.yml")).unwrap();
    assert!(job.contains("NDI_SDK_DIR"));
    assert!(
        job.contains("if: ${{ false &&"),
        "the release upload must stay disabled"
    );
}
