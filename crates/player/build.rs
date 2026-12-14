use std::path::PathBuf;

// Link search path only. The player has no FFI yet, so no `rustc-link-lib` is emitted;
// the FFI ticket adds `-lmpv` and an rpath. With no deps build and no Homebrew libmpv,
// nothing is emitted and the workspace still builds (Windows CI, fresh checkout).
fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    println!("cargo:rerun-if-changed=build.rs");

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
    if os == "macos" {
        let platform = if arch == "aarch64" {
            "macos-arm64"
        } else {
            "macos-x86_64"
        };
        candidates.push(target_dir.join("deps").join(platform).join("lib"));
        // Dev fallback until `cargo xtask deps` has run.
        candidates.push("/opt/homebrew/opt/mpv/lib".into());
    }
    for dir in &candidates {
        // Watch the directory so the first deps build switches the path.
        println!("cargo:rerun-if-changed={}", dir.display());
    }
    if let Some(dir) = candidates.iter().find(|d| d.is_dir()) {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
}
