use std::path::PathBuf;

// Tells the crate where `cargo xtask deps` puts the `anyplay_aja` library (libajantv2 and the C
// shim), for dev runs. The crate loads it at run time and never links it, so no binary needs it
// to start and the fast group never needs the AJA SDK. `AJA_LIB_DIR` names another folder.
fn main() {
    for var in ["CARGO_TARGET_DIR", "AJA_LIB_DIR"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    let dir = match std::env::var_os("AJA_LIB_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
            let target_dir = std::env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| manifest.join("../../target"));
            let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
            let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
            let platform = match (os.as_str(), arch.as_str()) {
                ("macos", "aarch64") => "macos-arm64",
                ("macos", _) => "macos-x86_64",
                ("windows", _) => "windows-x64",
                _ => "linux",
            };
            target_dir.join("deps").join(platform).join("lib")
        }
    };
    println!("cargo:rustc-env=ANYPLAY_AJA_DEV_DIR={}", dir.display());
}
