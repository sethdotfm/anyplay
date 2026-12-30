use std::path::{Path, PathBuf};

#[path = "src/build_stamp.rs"]
mod build_stamp;

// libmpv's install name is @rpath/libmpv.2.dylib (libmpv.so.2 on Linux), and rpath does not pass
// through a dependent crate, so each binary adds its own for dev runs. The .app layout (packaging) sets its own.
fn main() {
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    stamp();
    // main.rs reads it with option_env!: the packaged Windows exe requires runtime\.
    println!("cargo:rerun-if-env-changed=ANYPLAY_PACKAGED");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "macos" && os != "linux" {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let platform = match (os.as_str(), arch.as_str()) {
        ("linux", _) => "linux-x64",
        (_, "aarch64") => "macos-arm64",
        _ => "macos-x86_64",
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("MPV_LIB_DIR") {
        candidates.push(dir.into());
    }
    candidates.push(target_dir.join("deps").join(platform).join("lib"));
    let file = if os == "linux" {
        // The loader finds a system libmpv without the rpath, so the first deps build must run
        // this again.
        for dir in &candidates {
            println!("cargo:rerun-if-changed={}", dir.display());
        }
        "libmpv.so"
    } else {
        candidates.push("/opt/homebrew/opt/mpv/lib".into());
        "libmpv.dylib"
    };
    // Same search order as the player crate, so both pick the same library.
    if let Some(dir) = candidates.iter().find(|d| d.join(file).exists()) {
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    }
}

/// Sets ANYPLAY_COMMIT (only with git) and ANYPLAY_BUILD_DATE for the version hover.
fn stamp() {
    println!("cargo:rerun-if-changed=src/build_stamp.rs");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../..");
    rerun_on_new_commit(&root.join(".git"));
    if let Some(commit) = build_stamp::commit_in(&root) {
        println!("cargo:rustc-env=ANYPLAY_COMMIT={commit}");
    }
    // SOURCE_DATE_EPOCH keeps a reproducible build reproducible.
    let seconds = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        });
    println!(
        "cargo:rustc-env=ANYPLAY_BUILD_DATE={}",
        build_stamp::date(seconds)
    );
}

/// Watches HEAD and the branch it names. Only paths that exist: cargo reruns every build for a missing one.
fn rerun_on_new_commit(git: &Path) {
    let head = git.join("HEAD");
    let Ok(text) = std::fs::read_to_string(&head) else {
        return;
    };
    println!("cargo:rerun-if-changed={}", head.display());
    for path in text
        .strip_prefix("ref: ")
        .map(|r| git.join(r.trim()))
        .into_iter()
        .chain([git.join("packed-refs")])
        .filter(|p| p.exists())
    {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}
