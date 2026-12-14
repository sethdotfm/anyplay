//! `cargo xtask deps`: build the pinned FFmpeg and libmpv into `target/deps/<platform>`.
//! The version pins live in `deps/versions.toml`; the build itself is `deps/build-macos.sh`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root().join("target"))
}

/// Platform directory name under `target/deps`, or None where no build script exists yet.
fn platform_for(arch: &str, os: &str) -> Option<String> {
    match (os, arch) {
        ("macos", "aarch64" | "arm64") => Some("macos-arm64".into()),
        ("macos", "x86_64") => Some("macos-x86_64".into()),
        _ => None,
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let arch = args
        .first()
        .map(String::as_str)
        .unwrap_or(std::env::consts::ARCH);
    let platform = platform_for(arch, std::env::consts::OS).ok_or_else(|| {
        format!(
            "no deps build for {}-{} yet (Windows is a separate script)",
            std::env::consts::OS,
            arch
        )
    })?;
    let script_arch = platform.trim_start_matches("macos-");
    let script = workspace_root().join("deps/build-macos.sh");
    let status = Command::new("bash")
        .arg(&script)
        .arg(script_arch)
        .status()
        .map_err(|e| format!("cannot start {}: {e}", script.display()))?;
    if !status.success() {
        return Err(format!("{} failed ({status})", script.display()));
    }
    let out = target_dir().join("deps").join(&platform);
    let bytes = dir_size(&out)?;
    let max = max_output_bytes()?;
    println!(
        "{}: {:.1} MB (limit {:.0} MB)",
        out.display(),
        mb(bytes),
        mb(max)
    );
    if bytes > max {
        return Err(format!(
            "output is over the size limit of {:.0} MB",
            mb(max)
        ));
    }
    Ok(())
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}

/// Reads `max_mb` from the `[output]` table of `deps/versions.toml`.
fn max_output_bytes() -> Result<u64, String> {
    let text = std::fs::read_to_string(workspace_root().join("deps/versions.toml"))
        .map_err(|e| format!("cannot read deps/versions.toml: {e}"))?;
    parse_max_mb(&text).map(|m| m * 1_000_000)
}

fn parse_max_mb(toml: &str) -> Result<u64, String> {
    let mut in_output = false;
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_output = line == "[output]";
        } else if in_output && let Some(v) = line.strip_prefix("max_mb") {
            let v = v.trim_start().trim_start_matches('=').trim();
            return v.parse().map_err(|_| format!("bad max_mb value: {v}"));
        }
    }
    Err("no max_mb in the [output] table".into())
}

/// Sum of regular file sizes. Version symlinks are skipped so they count once.
fn dir_size(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if meta.is_dir() {
            total += dir_size(&entry.path())?;
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

/// Library paths listed by `otool -L`, without the header line and the version suffixes.
#[cfg(test)]
fn parse_otool_deps(otool: &str) -> Vec<String> {
    otool
        .lines()
        .skip(1)
        .filter_map(|l| l.trim().split(" (").next())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every name in `ffprobe -formats -codecs -filters -devices` output. Format lists such as
/// `mov,mp4,m4a` split on commas, so each name is one entry.
#[cfg(test)]
fn listed_names(ffprobe: &str) -> std::collections::BTreeSet<String> {
    ffprobe
        .split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn max_mb_is_read_from_the_output_table() {
        let toml = "[ffmpeg]\nmax_mb = 1\n[output]\n# note\nmax_mb = 45\n";
        assert_eq!(parse_max_mb(toml), Ok(45));
        assert!(parse_max_mb("[ffmpeg]\nmax_mb = 1\n").is_err());
        assert!(parse_max_mb("[output]\nmax_mb = lots\n").is_err());
    }

    #[test]
    fn otool_output_gives_one_path_per_library() {
        let out = "bin/ffprobe:\n\t@rpath/libavcodec.62.dylib (compatibility version 62.0.0, current version 62.1.100)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1351.0.0)\n";
        assert_eq!(
            parse_otool_deps(out),
            vec!["@rpath/libavcodec.62.dylib", "/usr/lib/libSystem.B.dylib"]
        );
    }

    #[test]
    #[cfg(test)]
    fn listed_names_splits_format_lists_and_decoder_lists() {
        let out =
            " D  mov,mp4,m4a,3gp,3g2,mj2 QuickTime / MOV\n DEV.LS mp2 MP2 (decoders: mp2float )\n";
        let names = listed_names(out);
        for want in ["mov", "mp4", "mj2", "mp2", "mp2float"] {
            assert!(names.contains(want), "missing {want}");
        }
    }

    #[test]
    fn platform_names_cover_only_macos_for_now() {
        assert_eq!(
            platform_for("aarch64", "macos").as_deref(),
            Some("macos-arm64")
        );
        assert_eq!(
            platform_for("x86_64", "macos").as_deref(),
            Some("macos-x86_64")
        );
        assert_eq!(platform_for("x86_64", "windows"), None);
    }

    #[test]
    fn dir_size_counts_files_once_and_skips_symlinks() {
        let dir = std::env::temp_dir().join(format!("anyplay-dirsize-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("sub/b"), [0u8; 5]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("a"), dir.join("link")).unwrap();
        assert_eq!(dir_size(&dir), Ok(15));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Tests below need the output of `cargo xtask deps`. Run them with
    /// `cargo test -p xtask -- --ignored deps_macos`.
    #[cfg(target_os = "macos")]
    mod macos_output {
        use super::*;

        fn out_dir() -> PathBuf {
            let p = target_dir().join("deps/macos-arm64");
            assert!(
                p.is_dir(),
                "run `cargo xtask deps` first: {} is missing",
                p.display()
            );
            p
        }

        fn real_files(dir: &Path) -> Vec<PathBuf> {
            let mut files = Vec::new();
            for sub in ["bin", "lib"] {
                for entry in std::fs::read_dir(dir.join(sub)).unwrap() {
                    let path = entry.unwrap().path();
                    if !std::fs::symlink_metadata(&path)
                        .unwrap()
                        .file_type()
                        .is_symlink()
                    {
                        files.push(path);
                    }
                }
            }
            files
        }

        fn lib(dir: &Path, stem: &str) -> PathBuf {
            let found: Vec<_> = real_files(dir)
                .into_iter()
                .filter(|p| {
                    let n = p.file_name().unwrap().to_string_lossy();
                    n.starts_with(stem) && n.ends_with(".dylib")
                })
                .collect();
            assert_eq!(
                found.len(),
                1,
                "expected one real {stem}*.dylib, got {found:?}"
            );
            found.into_iter().next().unwrap()
        }

        fn run_tool(program: &Path, args: &[&str]) -> String {
            let out = Command::new(program).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "{} {args:?}: {}",
                program.display(),
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        }

        fn otool_l(file: &Path) -> Vec<String> {
            parse_otool_deps(&run_tool(
                Path::new("otool"),
                &["-L", file.to_str().unwrap()],
            ))
        }

        const FFMPEG_LIBS: [&str; 6] = [
            "libavcodec",
            "libavformat",
            "libavutil",
            "libavfilter",
            "libswscale",
            "libswresample",
        ];

        #[test]
        #[ignore = "long"]
        fn deps_macos_layout() {
            let dir = out_dir();
            let mpv = lib(&dir, "libmpv");
            let consumers = [mpv, dir.join("bin/ffprobe"), dir.join("bin/ffmpeg")];
            let mut seen: Vec<Vec<String>> = Vec::new();
            for consumer in &consumers {
                assert!(consumer.is_file(), "{} is missing", consumer.display());
                let deps = otool_l(consumer);
                let ff: Vec<String> = deps
                    .iter()
                    .filter(|d| {
                        FFMPEG_LIBS
                            .iter()
                            .any(|l| d.starts_with(&format!("@rpath/{l}.")))
                    })
                    .cloned()
                    .collect();
                for want in FFMPEG_LIBS {
                    assert!(
                        ff.iter().any(|d| d.starts_with(&format!("@rpath/{want}."))),
                        "{} does not link {want} by @rpath: {deps:?}",
                        consumer.display()
                    );
                }
                seen.push(ff);
            }
            // Each @rpath name must resolve to a file in lib/ (the version symlink counts).
            for dep in seen.iter().flatten() {
                let name = dep.trim_start_matches("@rpath/");
                assert!(
                    dir.join("lib").join(name).exists(),
                    "{dep} has no file in lib/"
                );
            }
            // ffprobe and ffmpeg link the same set as each other.
            assert_eq!(seen[1], seen[2]);
            for file in real_files(&dir) {
                for d in otool_l(&file) {
                    // Own libraries by @rpath, everything else from the OS. A path under
                    // Homebrew or the build tree would break on another machine.
                    let own = d.starts_with("@rpath/");
                    let system = d.starts_with("/usr/lib/") || d.starts_with("/System/");
                    assert!(own || system, "{} links {d}", file.display());
                }
            }
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_no_second_ffmpeg() {
            let dir = out_dir();
            let exporters: Vec<_> = real_files(&dir)
                .into_iter()
                .filter(|f| {
                    let nm = run_tool(Path::new("nm"), &["-gU", f.to_str().unwrap()]);
                    nm.lines().any(|l| l.ends_with(" T _avcodec_version"))
                })
                .collect();
            assert_eq!(
                exporters.len(),
                1,
                "files exporting avcodec_version: {exporters:?}"
            );
            assert!(
                exporters[0]
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("libavcodec")
            );
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_formats() {
            let ffprobe = out_dir().join("bin/ffprobe");
            // ffprobe prints only the first of several list options, so ask once for each.
            let list = |opt: &str| listed_names(&run_tool(&ffprobe, &["-hide_banner", opt]));
            let (formats, codecs, decoders, filters, devices) = (
                list("-formats"),
                list("-codecs"),
                list("-decoders"),
                list("-filters"),
                list("-devices"),
            );
            // SPEC section 2. MP4 is part of the mov demuxer and MKV is matroska. `-codecs`
            // lists every codec FFmpeg knows, so decoders and demuxers are checked too.
            let want = |set: &BTreeSet<String>, names: &[&str]| -> Vec<String> {
                names
                    .iter()
                    .filter(|n| !set.contains(**n))
                    .map(|n| n.to_string())
                    .collect()
            };
            let mut missing = Vec::new();
            missing.extend(want(&formats, &["mov", "mp4", "matroska", "mxf", "avi"]));
            missing.extend(want(
                &codecs,
                &[
                    "h264",
                    "hevc",
                    "prores",
                    "mp2",
                    "mp3",
                    "aac",
                    "ac3",
                    "eac3",
                    "alac",
                    "flac",
                    "opus",
                    "mjpeg",
                    "rawvideo",
                    "pcm_s16le",
                    "pcm_s24le",
                    "pcm_s32le",
                    "pcm_f32le",
                ],
            ));
            missing.extend(want(
                &decoders,
                &[
                    "h264",
                    "hevc",
                    "prores",
                    "mjpeg",
                    "rawvideo",
                    "aac",
                    "ac3",
                    "eac3",
                    "mp2float",
                    "mp3float",
                    "alac",
                    "flac",
                    "opus",
                    "pcm_s16le",
                    "pcm_s16be",
                    "pcm_s24le",
                    "pcm_s24be",
                    "pcm_s32le",
                    "pcm_s32be",
                    "pcm_f32le",
                    "pcm_f32be",
                    "pcm_f64le",
                ],
            ));
            missing.extend(want(
                &filters,
                &[
                    "amerge",
                    "astats",
                    "ebur128",
                    "ametadata",
                    "pan",
                    "aresample",
                    "aformat",
                    "asplit",
                    "asetnsamples",
                    "anullsink",
                    "channelmap",
                ],
            ));
            missing.extend(want(&devices, &["avfoundation"]));
            assert!(
                missing.is_empty(),
                "missing from ffprobe output: {missing:?}"
            );
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_protocols() {
            // The tap writes ametadata to udp://127.0.0.1; the scan uses files and `-progress pipe:1`.
            // Nothing else is built in: v1 has no network streams.
            let ffprobe = out_dir().join("bin/ffprobe");
            let text = run_tool(&ffprobe, &["-hide_banner", "-protocols"]);
            let input: BTreeSet<String> = text
                .lines()
                .skip_while(|l| !l.starts_with("Input:"))
                .skip(1)
                .take_while(|l| !l.starts_with("Output:"))
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let want: BTreeSet<String> = ["file", "pipe", "udp"].map(String::from).into();
            assert_eq!(input, want);
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_size() {
            let bytes = dir_size(&out_dir()).unwrap();
            let max = max_output_bytes().unwrap();
            println!("macos-arm64 output: {:.1} MB", mb(bytes));
            assert!(bytes < max, "{:.1} MB is over {:.0} MB", mb(bytes), mb(max));
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_runs_and_targets_macos_13() {
            let dir = out_dir();
            for tool in ["ffprobe", "ffmpeg"] {
                let v = run_tool(&dir.join("bin").join(tool), &["-version"]);
                assert!(v.contains("9.1"), "{tool}: {v}");
            }
            for file in real_files(&dir) {
                let l = run_tool(Path::new("otool"), &["-l", file.to_str().unwrap()]);
                let minos = l
                    .lines()
                    .find(|l| l.trim_start().starts_with("minos"))
                    .map(str::trim);
                assert_eq!(minos, Some("minos 13.0"), "{}", file.display());
            }
        }
    }
}
