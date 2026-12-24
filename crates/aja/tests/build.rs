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

/// Rust refuses a library with another number, so a change on one side alone hides every card.
#[test]
fn the_shim_and_the_crate_agree_on_the_abi() {
    let number = |text: &str, before: &str| -> u32 {
        let at = text.find(before).unwrap_or_else(|| panic!("no {before:?}"));
        let rest = &text[at + before.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().unwrap()
    };
    let header = read("crates/aja/shim/anyplay_aja.h");
    let rust = read("crates/aja/src/ntv2.rs");
    assert_eq!(
        number(&header, "#define AP_AJA_ABI "),
        number(&rust, "const ABI: u32 = ")
    );
    // The text fields are fixed arrays on both sides of the boundary.
    for (field, c, r) in [
        ("serial", "char serial[", "serial: [c_char; "),
        ("name", "char name[", "name: [c_char; "),
        ("id", "char id[", "id: [c_char; "),
    ] {
        assert_eq!(number(&header, c), number(&rust, r), "{field}");
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let read = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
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
        let rel = p
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // Lossy, so one byte that is not UTF-8 cannot hide the rest of a file.
        let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let body = String::from_utf8_lossy(&bytes);
        // Only the shim includes the SDK, and no other package links it or the shim library.
        let ours = rel == "crates/aja/shim/anyplay_aja.cpp" || rel == "crates/aja/tests/build.rs";
        assert!(
            ours || rel.ends_with(".md") || !body.contains("ntv2card.h"),
            "{rel} includes the SDK"
        );
        if rel.ends_with("build.rs") && !rel.starts_with("crates/aja/") {
            assert!(
                !body.contains("ajantv2") && !body.contains("anyplay_aja"),
                "{rel} links the AJA library"
            );
        }
    }
    // The crate builds the SDK nowhere and never links it: the library loads at run time, so
    // no build and no program start needs it.
    let manifest: toml::Table = read("crates/aja/Cargo.toml").parse().unwrap();
    assert!(
        !manifest.contains_key("build-dependencies") && !manifest.contains_key("target"),
        "the crate has a build tool in its manifest"
    );
    for tool in ["cc", "cmake"] {
        for table in ["dependencies", "dev-dependencies"] {
            assert!(
                manifest[table].get(tool).is_none(),
                "{tool} in the manifest"
            );
        }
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
