use std::path::PathBuf;

// libmpv's install name is @rpath/libmpv.2.dylib, and rpath does not pass through a dependent
// crate, so each binary adds its own for dev runs. The .app layout (packaging) sets its own.
fn main() {
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    // main.rs reads it with option_env!: the packaged Windows exe requires runtime\.
    println!("cargo:rerun-if-env-changed=ANYPLAY_PACKAGED");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "macos" {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let platform = if arch == "aarch64" {
        "macos-arm64"
    } else {
        "macos-x86_64"
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("MPV_LIB_DIR") {
        candidates.push(dir.into());
    }
    candidates.push(target_dir.join("deps").join(platform).join("lib"));
    candidates.push("/opt/homebrew/opt/mpv/lib".into());
    // Same search order as the player crate, so both pick the same library.
    if let Some(dir) = candidates.iter().find(|d| d.join("libmpv.dylib").exists()) {
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    }
}
