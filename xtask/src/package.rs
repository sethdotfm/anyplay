//! `cargo xtask package`: the macOS `.app` or the Windows zip, plus what both share: the
//! version, the size gate, the license files and `SOURCES.txt`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// ADR 0005: the unzipped package should stay under the target and must stay under the limit.
pub const TARGET_BYTES: u64 = 60_000_000;
pub const LIMIT_BYTES: u64 = 80_000_000;

/// License and notice files that sit in the package next to the program, as (source, name).
/// `OFL*.txt` are the font licenses: the fonts are compiled in, the licenses still ship.
/// `MIT-AnyPlay.txt` covers AnyPlay's own source; the package as a whole is GPL 3.
pub const NOTICE_FILES: &[(&str, &str)] = &[
    ("LICENSE", "MIT-AnyPlay.txt"),
    ("packaging/licenses/GPL-3.0.txt", "GPL-3.0.txt"),
    ("packaging/licenses/LGPL-2.1.txt", "LGPL-2.1.txt"),
    ("packaging/licenses/LGPL-3.0.txt", "LGPL-3.0.txt"),
    (
        "packaging/licenses/THIRD-PARTY-NOTICES.txt",
        "THIRD-PARTY-NOTICES.txt",
    ),
    ("assets/fonts/OFL.txt", "OFL.txt"),
    ("assets/fonts/OFL-Mono.txt", "OFL-Mono.txt"),
    ("assets/fonts/OFL-Unifont.txt", "OFL-Unifont.txt"),
];

pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

pub fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root().join("target"))
}

pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}

pub fn run(args: &[String]) -> Result<(), String> {
    match std::env::consts::OS {
        "macos" => crate::package_macos::run(args),
        "windows" => crate::package_windows::run(args),
        os => Err(format!("no package for {os}")),
    }
}

/// The extensions of `packaging/open-with.txt`, which Info.plist and the MSI register as an
/// Open With handler and never as the default (ADR 0014).
pub fn open_with_extensions() -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(workspace_root().join("packaging/open-with.txt"))
        .map_err(|e| format!("cannot read packaging/open-with.txt: {e}"))?;
    let exts = parse_open_with(&text);
    if exts.is_empty() {
        return Err("packaging/open-with.txt lists no extension".into());
    }
    Ok(exts)
}

/// One extension per line, lower case and without the dot; `#` starts a comment line.
pub fn parse_open_with(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_ascii_lowercase)
        .collect()
}

/// `[workspace.package] version` of the root Cargo.toml.
pub fn version() -> Result<String, String> {
    let text = std::fs::read_to_string(workspace_root().join("Cargo.toml"))
        .map_err(|e| format!("cannot read Cargo.toml: {e}"))?;
    parse_version(&text)
}

fn parse_version(cargo_toml: &str) -> Result<String, String> {
    let table: toml::Table = cargo_toml.parse().map_err(|e| format!("Cargo.toml: {e}"))?;
    table
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "no [workspace.package] version in Cargo.toml".into())
}

/// Bytes of the regular files under `dir`. Symlinks count as nothing, like `du` on the content.
pub fn dir_size(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            total += dir_size(&entry.path())?;
        } else if kind.is_file() {
            total += entry.metadata().map_err(|e| e.to_string())?.len();
        }
    }
    Ok(total)
}

/// The size line for the log and the job summary, or the error that fails the build.
pub fn size_verdict(what: &str, bytes: u64) -> Result<String, String> {
    let line = format!(
        "{what}: {:.1} MB (target {:.0} MB, limit {:.0} MB)",
        mb(bytes),
        mb(TARGET_BYTES),
        mb(LIMIT_BYTES)
    );
    if bytes > LIMIT_BYTES {
        Err(format!("{line}: over the limit"))
    } else if bytes > TARGET_BYTES {
        Ok(format!("{line}: over the target"))
    } else {
        Ok(line)
    }
}

/// Appends to the GitHub job summary when CI provides one.
pub fn summary(markdown: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
    {
        let _ = writeln!(f, "{markdown}");
    }
}

pub fn run_checked(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("cannot start {:?}: {e}", cmd.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{:?} failed ({status})", cmd.get_program()))
    }
}

pub fn run_output(cmd: &mut Command) -> Result<String, String> {
    let out = cmd
        .output()
        .map_err(|e| format!("cannot start {:?}: {e}", cmd.get_program()))?;
    if !out.status.success() {
        return Err(format!(
            "{:?} failed ({}): {}",
            cmd.get_program(),
            out.status,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The release build of a package. A wrong `Cargo.lock` stops it.
pub const BUILD_ARGS: [&str; 5] = ["build", "--release", "--locked", "-p", "anyplay"];

/// Copies the notice files and writes `SOURCES.txt` into `dest`.
pub fn write_notices(dest: &Path, platform: &str) -> Result<(), String> {
    let root = workspace_root();
    for (src, name) in NOTICE_FILES {
        std::fs::copy(root.join(src), dest.join(name))
            .map_err(|e| format!("cannot copy {src}: {e}"))?;
    }
    let versions = std::fs::read_to_string(root.join("deps/versions.toml"))
        .map_err(|e| format!("cannot read deps/versions.toml: {e}"))?;
    let text = sources_text(&versions, &version()?, platform, &source_revision())?;
    std::fs::write(dest.join("SOURCES.txt"), text).map_err(|e| e.to_string())
}

/// The commit that the package was built from: CI's `GITHUB_SHA`, else `git rev-parse`.
fn source_revision() -> String {
    std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            run_output(
                Command::new("git")
                    .args(["rev-parse", "HEAD"])
                    .current_dir(workspace_root()),
            )
            .ok()
            .map(|s| s.trim().to_string())
        })
        .unwrap_or_else(|| "unknown".into())
}

/// Where to get the source of everything in the package (GPL: source for the binaries).
///
/// It names what the package holds: macOS has a zlib of its own, and only macOS gets the AJA library.
pub fn sources_text(
    versions_toml: &str,
    version: &str,
    platform: &str,
    revision: &str,
) -> Result<String, String> {
    let t: toml::Table = versions_toml
        .parse()
        .map_err(|e| format!("deps/versions.toml: {e}"))?;
    let repo = t
        .get("prebuilt")
        .and_then(|p| p.get("base_url"))
        .and_then(|v| v.as_str())
        .and_then(|u| u.strip_suffix("/releases/download"))
        .ok_or("no [prebuilt] base_url in deps/versions.toml")?;
    let mut out = format!(
        "AnyPlay {version} for {platform}\n\n\
         AnyPlay source, with the build scripts for the libraries (deps/), the patches\n\
         (deps/patches/) and the packaging code (xtask/):\n  {repo}\n  revision {revision}\n\n\
         Build it with `cargo xtask deps` and `cargo xtask package`.\n\n\
         Libraries in this package, built from these unmodified upstream sources\n\
         (mpv has the patch in deps/patches/):\n"
    );
    for (key, label) in [
        ("ffmpeg", "FFmpeg"),
        ("mpv", "mpv"),
        ("libraw", "LibRaw"),
        ("libheif", "libheif"),
        ("libplacebo", "libplacebo"),
        ("libass", "libass"),
        ("lcms2", "Little CMS"),
        ("freetype", "FreeType"),
        ("harfbuzz", "HarfBuzz"),
        ("fribidi", "FriBidi"),
        ("dav1d", "dav1d"),
        ("zlib", "zlib"),
        ("ajantv2", "libajantv2 (AJA NTV2 SDK)"),
        ("srt", "SRT"),
        ("mbedtls", "Mbed TLS"),
    ] {
        let in_package = match key {
            "zlib" => platform.starts_with("windows"),
            "ajantv2" => platform.starts_with("macos"),
            _ => true,
        };
        let Some(c) = t.get(key).filter(|_| in_package) else {
            continue;
        };
        let version = c.get("version").and_then(|v| v.as_str()).unwrap_or("?");
        let place = c
            .get("url")
            .or_else(|| c.get("git"))
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        out.push_str(&format!("  {label} {version}\n    {place}\n"));
    }
    Ok(out)
}

/// Records a skipped test for the job summary of `cargo xtask test-long`, which names the file
/// in `ANYPLAY_SKIP_FILE`. A skip with no runner to read it still prints.
#[cfg(test)]
pub fn report_skip(test: &str, reason: &str) {
    use std::io::Write;
    eprintln!("skipped {test}: {reason}");
    if let Some(path) = std::env::var_os("ANYPLAY_SKIP_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        // One write: tests run in parallel and append to the same file.
        let _ = f.write_all(format!("{test}: {reason}\n").as_bytes());
    }
}

/// The app prints this and exits 1 when the machine gives it no GL context (a CI runner).
#[cfg(all(test, target_os = "macos"))]
pub fn no_window(stderr: &str) -> bool {
    stderr.contains("cannot open the window")
}

/// Runs `cmd` and kills it after `limit`, so a hung window can never stall a test run.
#[cfg(test)]
pub fn run_bounded(
    cmd: &mut Command,
    limit: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {:?}: {e}", cmd.get_program()))?;
    // Drain on threads: a full pipe would block the child before the deadline.
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{:?} still running after {limit:?}",
                cmd.get_program()
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    Ok(std::process::Output {
        status,
        stdout: t_out.join().unwrap_or_default(),
        stderr: t_err.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn run_bounded_kills_a_command_that_outlives_the_limit() {
        let started = std::time::Instant::now();
        let err = run_bounded(
            Command::new("sleep").arg("30"),
            std::time::Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(err.contains("still running"), "{err}");
        assert!(started.elapsed().as_secs() < 5);
    }

    #[cfg(unix)]
    #[test]
    fn run_bounded_returns_output_and_status() {
        let out = run_bounded(
            Command::new("sh").args(["-c", "echo hi; exit 3"]),
            std::time::Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hi");
        assert_eq!(out.status.code(), Some(3));
    }

    #[test]
    fn size_verdict_passes_under_target_and_names_the_numbers() {
        let line = size_verdict("pkg", 22_400_000).unwrap();
        assert_eq!(line, "pkg: 22.4 MB (target 60 MB, limit 80 MB)");
    }

    #[test]
    fn size_verdict_warns_between_target_and_limit() {
        let line = size_verdict("pkg", 70_000_000).unwrap();
        assert!(line.ends_with("over the target"), "{line}");
        assert!(size_verdict("pkg", LIMIT_BYTES).is_ok());
    }

    #[test]
    fn ci_size_gate_fails_above_the_limit_and_prints_the_size() {
        let err = size_verdict("pkg", LIMIT_BYTES + 1).unwrap_err();
        assert!(err.contains("80.0 MB (target 60 MB, limit 80 MB)"), "{err}");
        assert!(err.contains("over the limit"), "{err}");
    }

    #[test]
    fn dir_size_counts_files_in_subfolders_and_ignores_links() {
        let dir = std::env::temp_dir().join(format!("anyplay-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("x"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("a/b/y"), [0u8; 5]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("x"), dir.join("a/link")).unwrap();
        assert_eq!(dir_size(&dir).unwrap(), 15);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn version_comes_from_the_workspace_package() {
        let v =
            parse_version("[workspace]\nmembers = []\n[workspace.package]\nversion = \"1.2.3\"\n");
        assert_eq!(v.unwrap(), "1.2.3");
        assert!(parse_version("[workspace]\nmembers = []\n").is_err());
        assert!(!version().unwrap().is_empty());
    }

    #[test]
    fn every_notice_file_exists() {
        for (src, _) in NOTICE_FILES {
            assert!(workspace_root().join(src).is_file(), "{src} is missing");
        }
    }

    /// The source is MIT, the package is GPL 3 while libmpv has -Dgpl=true. Each place that
    /// states a license must agree with that.
    #[test]
    fn license_texts_agree_with_the_package() {
        let read = |p: &str| {
            std::fs::read_to_string(workspace_root().join(p))
                .unwrap_or_else(|e| panic!("{p}: {e}"))
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert!(read("LICENSE").starts_with("MIT License Copyright (c) "));
        assert!(read("Cargo.toml").contains("license = \"MIT\""));
        assert!(
            NOTICE_FILES.contains(&("LICENSE", "MIT-AnyPlay.txt")),
            "the MIT text must ship in the package"
        );
        assert!(read("deps/versions.toml").contains("\"-Dgpl=true\""));
        for text in ["README.md", "packaging/licenses/THIRD-PARTY-NOTICES.txt"] {
            let t = read(text);
            assert!(t.contains("MIT License"), "{text}");
            assert!(
                t.contains("GNU General Public License, version 3"),
                "{text}"
            );
            assert!(t.contains("-Dgpl=true"), "{text}");
        }
    }

    /// A license that is in the repository but not in the package is the one that nobody misses.
    #[test]
    fn every_license_file_of_the_repository_ships() {
        for dir in ["packaging/licenses", "assets/fonts"] {
            for entry in std::fs::read_dir(workspace_root().join(dir)).unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                if name.ends_with(".txt") {
                    let src = format!("{dir}/{name}");
                    assert!(
                        NOTICE_FILES.contains(&(src.as_str(), name.as_str())),
                        "{src} does not ship"
                    );
                }
            }
        }
    }

    /// (table, version, place) of each library that the deps scripts download and build.
    fn components() -> Vec<(String, String, String)> {
        let text = std::fs::read_to_string(workspace_root().join("deps/versions.toml")).unwrap();
        let t: toml::Table = text.parse().unwrap();
        t.iter()
            .filter_map(|(key, c)| {
                let place = c.get("url").or_else(|| c.get("git"))?;
                let text = |v: &toml::Value| v.as_str().unwrap().to_string();
                Some((key.clone(), text(&c["version"]), text(place)))
            })
            .collect()
    }

    #[test]
    fn sources_text_follows_the_list_of_built_libraries() {
        let versions =
            std::fs::read_to_string(workspace_root().join("deps/versions.toml")).unwrap();
        let components = components();
        assert!(components.len() > 10, "{components:?}");
        for (platform, script) in [
            ("macos-arm64", "deps/build-macos.sh"),
            ("windows-x64", "deps/build-windows.sh"),
        ] {
            let text = sources_text(&versions, "0.1.0", platform, "abc123").unwrap();
            let script = std::fs::read_to_string(workspace_root().join(script)).unwrap();
            for (key, version, place) in &components {
                let built = script
                    .lines()
                    .any(|l| l.starts_with(&format!("stamped {key} ")));
                assert_eq!(
                    text.contains(&format!(" {version}\n    {place}\n")),
                    built,
                    "{key} {version} on {platform}:\n{text}"
                );
            }
        }
    }

    #[test]
    fn every_library_in_sources_has_a_notice() {
        let root = workspace_root();
        let versions = std::fs::read_to_string(root.join("deps/versions.toml")).unwrap();
        let notices =
            std::fs::read_to_string(root.join("packaging/licenses/THIRD-PARTY-NOTICES.txt"))
                .unwrap();
        let mut text = sources_text(&versions, "0.1.0", "macos-arm64", "abc123").unwrap();
        text += &sources_text(&versions, "0.1.0", "windows-x64", "abc123").unwrap();
        // `  <name> <version>` above each place.
        let names: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("  ") && !l.starts_with("    "))
            .filter(|l| !l.contains("https://") && !l.contains("revision"))
            .filter_map(|l| l.trim().rsplit_once(' ').map(|(name, _)| name))
            .collect();
        assert!(names.len() > 10, "{names:?}");
        for name in names {
            assert!(
                notices.lines().any(|l| l.starts_with(name)),
                "{name} has no entry in THIRD-PARTY-NOTICES.txt"
            );
        }
    }

    #[test]
    fn every_font_in_the_program_has_a_notice() {
        let root = workspace_root();
        let notices =
            std::fs::read_to_string(root.join("packaging/licenses/THIRD-PARTY-NOTICES.txt"))
                .unwrap();
        for entry in std::fs::read_dir(root.join("assets/fonts")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.starts_with("OFL") {
                assert!(notices.contains(&name), "{name} is not named");
            }
        }
        assert!(notices.contains("Unifont"));
    }

    #[test]
    fn sources_text_names_every_component_and_the_repository() {
        let versions =
            std::fs::read_to_string(workspace_root().join("deps/versions.toml")).unwrap();
        let text = sources_text(&versions, "0.1.0", "macos-arm64", "abc123").unwrap();
        for name in [
            "FFmpeg 9.1",
            "mpv 0.42.0",
            "libplacebo 7.387.0",
            "libass 0.17.5",
            "Little CMS 2.20",
            "FreeType",
            "HarfBuzz",
            "FriBidi",
            "dav1d 1.5.5",
            "libajantv2 (AJA NTV2 SDK) 18.0.0",
            "https://github.com/aja-video/libajantv2.git",
            "https://github.com/meyerproinc/anyplay\n",
            "revision abc123",
            "ffmpeg-9.1.tar.xz",
        ] {
            assert!(text.contains(name), "missing {name}:\n{text}");
        }
    }

    #[test]
    fn a_package_build_keeps_to_the_lock_file() {
        assert!(BUILD_ARGS.contains(&"--locked"));
        for file in ["package_macos.rs", "package_windows.rs"] {
            let code =
                std::fs::read_to_string(workspace_root().join("xtask/src").join(file)).unwrap();
            assert!(code.contains(".args(BUILD_ARGS)"), "{file}");
        }
    }

    #[test]
    fn sources_text_rejects_a_file_without_a_repository() {
        assert!(sources_text("[ffmpeg]\nversion = \"1\"\n", "1", "p", "r").is_err());
    }
}
