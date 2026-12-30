use std::path::PathBuf;

// Finds libmpv and links it. With none found, the crate still builds without the
// `anyplay_mpv` cfg, and `Core::create` returns `Error::Unavailable`: that keeps the fast
// group compiling on a fresh checkout and on Windows CI before the deps are built.
// `ANYPLAY_REQUIRE_MPV=1` turns "not found" into a build error, for the long group, so a
// missing library can never look like a pass.
fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    println!("cargo:rerun-if-env-changed=ANYPLAY_REQUIRE_MPV");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(anyplay_mpv)");
    println!("cargo:rustc-check-cfg=cfg(anyplay_srt)");
    println!("cargo:rerun-if-env-changed=SRT_LIB_DIR");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("MPV_LIB_DIR") {
        candidates.push(dir.into());
    }
    let (platform, files): (&str, &[&str]) = match os.as_str() {
        "macos" => (
            if arch == "aarch64" {
                "macos-arm64"
            } else {
                "macos-x86_64"
            },
            &["libmpv.dylib"],
        ),
        "windows" => ("windows-x64", &["mpv.lib"]),
        "linux" if arch == "x86_64" => ("linux-x64", &["libmpv.so"]),
        _ => ("", &["libmpv.so"]),
    };
    if !platform.is_empty() {
        candidates.push(target_dir.join("deps").join(platform).join("lib"));
    }
    if os == "macos" {
        // Dev fallback until `cargo xtask deps` has run.
        candidates.push("/opt/homebrew/opt/mpv/lib".into());
    }
    for dir in &candidates {
        // Watch the directory so the first deps build switches the path.
        println!("cargo:rerun-if-changed={}", dir.display());
    }

    // Forces the stub build, to check the no-libmpv path on a machine that has libmpv.
    println!("cargo:rerun-if-env-changed=ANYPLAY_NO_MPV");
    let found = if std::env::var_os("ANYPLAY_NO_MPV").is_some() {
        None
    } else {
        candidates
            .iter()
            .find(|d| files.iter().any(|f| d.join(f).exists()))
    };
    link_srt(&os, &candidates);
    match found {
        Some(dir) => {
            let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib=dylib=mpv");
            println!("cargo:rustc-cfg=anyplay_mpv");
            if os == "macos" || os == "linux" {
                // The dylib install name is @rpath/libmpv.2.dylib. rpath applies to this
                // package's tests, examples and binaries only; a binary that links the crate adds its own.
                println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
            }
        }
        None => {
            if std::env::var("ANYPLAY_REQUIRE_MPV").is_ok_and(|v| !v.is_empty() && v != "0") {
                panic!("libmpv not found (set MPV_LIB_DIR or run `cargo xtask deps`)");
            }
        }
    }
}

// libsrt sits next to libmpv in the deps output. `SRT_LIB_DIR` points elsewhere (a system
// libsrt for local runs). Without it the SRT receiver is a stub, as libmpv's absence is.
fn link_srt(os: &str, mpv_dirs: &[PathBuf]) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("SRT_LIB_DIR") {
        dirs.push(d.into());
    }
    dirs.extend(mpv_dirs.iter().cloned());
    // (file, link name). Debian names its GnuTLS build libsrt-gnutls.
    let files: &[(&str, &str)] = match os {
        "macos" => &[("libsrt.dylib", "srt")],
        "windows" => &[("srt.lib", "srt")],
        _ => &[("libsrt.so", "srt"), ("libsrt-gnutls.so", "srt-gnutls")],
    };
    if std::env::var_os("ANYPLAY_NO_MPV").is_some() {
        return;
    }
    for dir in &dirs {
        for (file, name) in files {
            if dir.join(file).exists() {
                let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
                println!("cargo:rustc-link-search=native={}", dir.display());
                println!("cargo:rustc-link-lib=dylib={name}");
                println!("cargo:rustc-cfg=anyplay_srt");
                return;
            }
        }
    }
}
