use std::path::{Path, PathBuf};
use std::process::Command;

// Finds LibRaw and libheif. With one missing, the crate builds without its cfg and that kind
// says "not available" (as anyplay-player does without libmpv). `ANYPLAY_REQUIRE_PHOTO=1` turns
// "not found" into a build error, for the long group.
fn main() {
    for v in [
        "CARGO_TARGET_DIR",
        "LIBRAW_DIR",
        "LIBHEIF_DIR",
        "ANYPLAY_REQUIRE_PHOTO",
        "ANYPLAY_NO_PHOTO_LIBS",
    ] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=shim/libraw_shim.c");
    println!("cargo:rustc-check-cfg=cfg(anyplay_libraw)");
    println!("cargo:rustc-check-cfg=cfg(anyplay_libheif)");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let platform = match os.as_str() {
        "macos" if arch == "aarch64" => "macos-arm64",
        "macos" => "macos-x86_64",
        "windows" => "windows-x64",
        "linux" if arch == "x86_64" => "linux-x64",
        _ => "",
    };
    let deps = (!platform.is_empty()).then(|| target_dir.join("deps").join(platform));
    if let Some(d) = &deps {
        println!("cargo:rerun-if-changed={}", d.join("lib").display());
    }
    let off = std::env::var_os("ANYPLAY_NO_PHOTO_LIBS").is_some();
    let require = std::env::var("ANYPLAY_REQUIRE_PHOTO").is_ok_and(|v| !v.is_empty() && v != "0");

    let raw = (!off)
        .then(|| {
            find(
                "LIBRAW_DIR",
                deps.as_deref(),
                "libraw/libraw.h",
                "raw_r",
                "libraw_r",
                &os,
            )
        })
        .flatten();
    match raw {
        Some(lib) => {
            cc::Build::new()
                .file("shim/libraw_shim.c")
                .includes(&lib.include)
                .warnings(false)
                .compile("anyplay_libraw_shim");
            link(&lib, &os);
            println!("cargo:rustc-cfg=anyplay_libraw");
        }
        None if require => panic!("LibRaw not found (set LIBRAW_DIR or run `cargo xtask deps`)"),
        None => {}
    }
    let heif = (!off)
        .then(|| {
            find(
                "LIBHEIF_DIR",
                deps.as_deref(),
                "libheif/heif.h",
                "heif",
                "libheif",
                &os,
            )
        })
        .flatten();
    match heif {
        Some(lib) => {
            link(&lib, &os);
            println!("cargo:rustc-cfg=anyplay_libheif");
        }
        None if require => panic!("libheif not found (set LIBHEIF_DIR or run `cargo xtask deps`)"),
        None => {}
    }
}

struct Lib {
    include: Vec<PathBuf>,
    lib_dirs: Vec<PathBuf>,
    name: String,
}

/// `env` or the deps folder (a prefix with include/ and lib/), else pkg-config.
fn find(
    env: &str,
    deps: Option<&Path>,
    header: &str,
    name: &str,
    pc: &str,
    os: &str,
) -> Option<Lib> {
    let prefixes = std::env::var_os(env)
        .map(PathBuf::from)
        .into_iter()
        .chain(deps.map(Path::to_path_buf));
    for prefix in prefixes {
        let lib_file = match os {
            "windows" => format!("{name}.lib"),
            "macos" => format!("lib{name}.dylib"),
            _ => format!("lib{name}.so"),
        };
        if prefix.join("include").join(header).exists()
            && prefix.join("lib").join(&lib_file).exists()
        {
            return Some(Lib {
                include: vec![prefix.join("include")],
                lib_dirs: vec![prefix.join("lib")],
                name: name.to_owned(),
            });
        }
    }
    // A developer machine with the system packages (Linux, Homebrew).
    let out = Command::new("pkg-config")
        .args(["--cflags-only-I", "--libs-only-L", pc])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lib = Lib {
        include: Vec::new(),
        lib_dirs: Vec::new(),
        name: name.to_owned(),
    };
    for t in text.split_whitespace() {
        if let Some(d) = t.strip_prefix("-I") {
            // pkg-config can give .../include/libraw; the headers are included as <libraw/...>.
            let d = PathBuf::from(d);
            lib.include.extend(d.parent().map(Path::to_path_buf));
            lib.include.push(d);
        } else if let Some(d) = t.strip_prefix("-L") {
            lib.lib_dirs.push(d.into());
        }
    }
    if lib.include.is_empty() {
        lib.include.push("/usr/include".into());
    }
    lib.include
        .iter()
        .any(|i| i.join(header).exists())
        .then_some(lib)
}

fn link(lib: &Lib, os: &str) {
    for d in &lib.lib_dirs {
        println!("cargo:rustc-link-search=native={}", d.display());
        if os == "macos" || os == "linux" {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", d.display());
        }
    }
    println!("cargo:rustc-link-lib=dylib={}", lib.name);
}
