//! `cargo xtask decklink-helper`: builds `helpers/decklink` against the Blackmagic SDK and writes
//! the release asset and its SHA-256 file into `target/decklink`. Without `DECKLINK_SDK_DIR` it
//! does nothing and succeeds, so the main build and CI never need the SDK (ADR 0013).

use anyplay_decklink_client::install::{Release, platform_asset, sha256_hex};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Skip(&'static str),
    Build { sdk: PathBuf, release: Release },
}

/// What to do for this environment. Pure, so a test can run it with any variables.
pub fn plan(sdk_dir: Option<String>, os: &str, arch: &str) -> Plan {
    let Some(sdk) = sdk_dir.filter(|s| !s.is_empty()) else {
        return Plan::Skip("DECKLINK_SDK_DIR is not set. The helper is not built.");
    };
    let Some(platform) = platform_asset(os, arch) else {
        return Plan::Skip("There is no DeckLink helper for this platform.");
    };
    Plan::Build {
        sdk: PathBuf::from(sdk),
        release: Release::new(helper_version(), platform),
    }
}

fn helper_version() -> &'static str {
    anyplay_decklink_client::install::HELPER_VERSION
}

/// The line of the published checksum file: the hash, two spaces, the asset name.
pub fn checksum_line(bytes: &[u8], asset: &str) -> String {
    format!("{}  {asset}\n", sha256_hex(bytes))
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace root")
        .to_path_buf()
}

fn command(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or(format!("{program} failed"))
}

pub fn run(_args: &[String]) -> Result<(), String> {
    let (sdk, release) = match plan(
        std::env::var("DECKLINK_SDK_DIR").ok(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    ) {
        Plan::Skip(reason) => {
            println!("{reason}");
            return Ok(());
        }
        Plan::Build { sdk, release } => (sdk, release),
    };
    if !sdk.is_dir() {
        return Err(format!(
            "DECKLINK_SDK_DIR is not a folder: {}",
            sdk.display()
        ));
    }
    let root = root();
    let build = crate::package::target_dir().join("decklink-helper");
    let source = root.join("helpers/decklink");
    let (source, build_s, sdk_arg) = (
        source.to_string_lossy().into_owned(),
        build.to_string_lossy().into_owned(),
        format!("-DDECKLINK_SDK_DIR={}", sdk.display()),
    );
    command(
        "cmake",
        &[
            "-S",
            &source,
            "-B",
            &build_s,
            &sdk_arg,
            "-DCMAKE_BUILD_TYPE=Release",
        ],
    )?;
    command("cmake", &["--build", &build_s, "--config", "Release"])?;
    let exe = if cfg!(windows) {
        "anyplay-decklink.exe"
    } else {
        "anyplay-decklink"
    };
    let built = [build.join(exe), build.join("Release").join(exe)]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or("cmake built no anyplay-decklink")?;
    let out = crate::package::target_dir().join("decklink");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let asset = release.asset_name();
    let bytes = std::fs::read(&built).map_err(|e| e.to_string())?;
    std::fs::write(out.join(&asset), &bytes).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join(format!("{asset}.sha256")),
        checksum_line(&bytes, &asset),
    )
    .map_err(|e| e.to_string())?;
    println!("{}", out.join(&asset).display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decklink_target_skips_without_the_sdk_dir() {
        for none in [None, Some(String::new())] {
            assert!(
                matches!(plan(none, "macos", "aarch64"), Plan::Skip(r) if r.contains("DECKLINK_SDK_DIR"))
            );
        }
        // Skipping is a success: `run` returns Ok and builds nothing.
        assert!(matches!(
            plan(Some("/sdk".into()), "linux", "x86_64"),
            Plan::Skip(_)
        ));
    }

    #[test]
    fn decklink_target_names_the_asset_like_the_client() {
        let Plan::Build { sdk, release } = plan(Some("/sdk".into()), "windows", "x86_64") else {
            panic!("a build plan");
        };
        assert_eq!(sdk, PathBuf::from("/sdk"));
        assert_eq!(release.asset_name(), "anyplay-decklink-windows-x64.exe");
        let Plan::Build { release, .. } = plan(Some("/sdk".into()), "macos", "aarch64") else {
            panic!("a build plan");
        };
        assert_eq!(release.asset_name(), "anyplay-decklink-macos-aarch64");
    }

    #[test]
    fn checksum_file_has_the_line_the_client_reads() {
        let line = checksum_line(b"abc", "anyplay-decklink-macos-aarch64");
        // The SHA-256 of "abc".
        assert_eq!(
            line,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  anyplay-decklink-macos-aarch64\n"
        );
    }

    #[test]
    fn run_without_the_sdk_dir_succeeds_and_writes_nothing() {
        if std::env::var_os("DECKLINK_SDK_DIR").is_some() {
            crate::package::report_skip(
                "run_without_the_sdk_dir_succeeds_and_writes_nothing",
                "DECKLINK_SDK_DIR is set",
            );
            return;
        }
        let outputs = || {
            ["decklink", "decklink-helper"].map(|d| crate::package::target_dir().join(d).exists())
        };
        let before = outputs();
        assert!(run(&[]).is_ok());
        assert_eq!(outputs(), before);
    }
}
