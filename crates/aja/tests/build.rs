//! The AJA SDK is pinned, built only by the deps scripts, and never needed by the main build.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn ajantv2_is_pinned_with_a_commit() {
    let versions: toml::Table = read("deps/versions.toml").parse().unwrap();
    let aja = versions["ajantv2"]
        .as_table()
        .expect("[ajantv2] in versions.toml");
    let git = aja["git"].as_str().unwrap();
    assert_eq!(
        git, "https://github.com/aja-video/libajantv2.git",
        "upstream only"
    );
    let tag = aja["tag"].as_str().unwrap();
    assert!(tag.starts_with("ntv2_"), "{tag}");
    let commit = aja["commit"].as_str().unwrap();
    assert!(
        commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "a full commit pins the source: {commit}"
    );
    let cmake: Vec<&str> = aja["cmake"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for off in ["DEMOS", "TOOLS", "TESTS", "DRIVER", "PLUGIN_LOAD"] {
        let flag = format!("-DAJANTV2_DISABLE_{off}=ON");
        assert!(cmake.contains(&flag.as_str()), "missing {flag}");
    }
    assert!(
        cmake.contains(&"-DAJANTV2_BUILD_OPENSOURCE=ON"),
        "MIT build only"
    );
    // macOS only. Windows needs an MSVC step (later): the SDK's headers do not build with mingw.
    let script = read("deps/build-macos.sh");
    assert!(script.contains("stamped ajantv2 build_ajantv2"));
    assert!(
        script.contains("anyplay_aja.cpp"),
        "the deps build makes the shim"
    );
    let notices = read("packaging/licenses/THIRD-PARTY-NOTICES.txt");
    assert!(notices.contains("libajantv2"), "the MIT notice ships");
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
fn main_build_needs_no_ajantv2() {
    let mut all = Vec::new();
    files(&root(), &mut all);
    // No SDK source is committed: the deps scripts clone it.
    for p in &all {
        let name = p.file_name().unwrap().to_string_lossy();
        let sdk = ["ntv2card.h", "ntv2devicescanner.h", "ajatypes.h"].contains(&name.as_ref())
            || name.starts_with("libajantv2");
        assert!(!sdk, "SDK file in the repository: {}", p.display());
    }
    // The crate builds the SDK nowhere and never links it: the library loads at run time, so
    // no build and no program start needs it.
    let manifest = read("crates/aja/Cargo.toml");
    for tool in ["cc", "cmake"] {
        assert!(
            !manifest.contains(&format!("\n{tool} =")),
            "{tool} in the manifest"
        );
    }
    let build = read("crates/aja/build.rs");
    assert!(
        !build.contains("panic!"),
        "a missing library is not an error"
    );
    assert!(
        !build.contains("rustc-link-lib"),
        "the crate links no AJA library"
    );
}
