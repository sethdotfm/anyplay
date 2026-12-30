use anyplay_jobs::CancelToken;
use anyplay_probe::{
    ColorField, HEADER_TIMEOUT, ProbeError, ToolSearch, TrackKind, has_two_tag_places,
    probe_header, probe_header_with, read_tag_sources,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
}

/// The full ffprobe for tests: `ANYPLAY_REF_FFPROBE`, else the first one on `PATH`.
/// The bundled build is for the app. These tests must work before it exists.
fn ffprobe() -> PathBuf {
    if let Some(p) = std::env::var_os("ANYPLAY_REF_FFPROBE") {
        return p.into();
    }
    ToolSearch {
        path_var: std::env::var_os("PATH"),
        ..ToolSearch::default()
    }
    .locate()
    .expect("install FFmpeg or set ANYPLAY_REF_FFPROBE")
}

fn ffmpeg() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), Into::into)
}

/// Runs `cargo xtask gen-media` once per test process. It does nothing when the set is current.
fn media_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args(["xtask", "gen-media"])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(status.success(), "cargo xtask gen-media failed");
        root().join("target/test-media")
    })
}

fn manifest() -> Value {
    let text = std::fs::read_to_string(media_dir().join("manifest.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anyplay-probe-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(unix)]
mod common;

#[cfg(unix)]
mod fake {
    use std::path::{Path, PathBuf};

    pub fn tool(dir: &Path, name: &str, body: &str) -> PathBuf {
        super::common::script(dir.join(name), body)
    }

    /// Writes its pid to `pid_file`, then sleeps far past any timeout.
    pub fn sleeper(dir: &Path, pid_file: &Path) -> PathBuf {
        tool(
            dir,
            "slow_ffprobe",
            &format!("echo $$ > '{}'\nexec sleep 60", pid_file.display()),
        )
    }

    pub fn failing(dir: &Path) -> PathBuf {
        tool(
            dir,
            "failing_ffprobe",
            "echo 'first line' >&2\necho 'boom' >&2\nexit 3",
        )
    }

    pub fn garbage(dir: &Path) -> PathBuf {
        tool(dir, "garbage_ffprobe", "echo 'not json at all'")
    }

    pub fn alive(pid: u32) -> bool {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }
}

#[cfg(windows)]
mod fake {
    use std::path::{Path, PathBuf};

    pub fn tool(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(format!("{name}.cmd"));
        std::fs::write(&p, format!("@echo off\r\n{body}\r\n")).unwrap();
        p
    }

    pub fn sleeper(dir: &Path, _pid_file: &Path) -> PathBuf {
        tool(dir, "slow_ffprobe", "ping -n 60 127.0.0.1 >nul")
    }

    pub fn failing(dir: &Path) -> PathBuf {
        tool(
            dir,
            "failing_ffprobe",
            "echo first line 1>&2\r\necho boom 1>&2\r\nexit /b 3",
        )
    }

    pub fn garbage(dir: &Path) -> PathBuf {
        tool(dir, "garbage_ffprobe", "echo not json at all")
    }
}

fn spec_audio_channels(entry: &Value) -> Vec<usize> {
    let tracks = entry["spec"]["track"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    (0..tracks.len())
        .map(|t| {
            entry["expected"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["track"].as_u64() == Some(t as u64))
                .count()
        })
        .collect()
}

#[test]
#[ignore = "long"]
fn header_probe_all_media() {
    let manifest = manifest();
    let tool = ffprobe();
    let mut probed = 0;
    for (name, entry) in manifest["files"].as_object().unwrap() {
        let path = media_dir().join(name);
        if entry["spec"]["content"].is_string() {
            continue; // not_media.txt
        }
        let info = probe_header(&tool, &path).unwrap_or_else(|e| panic!("{name}: {e}"));
        probed += 1;
        let audio: Vec<u32> = info
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio)
            .map(|t| t.audio().unwrap().channels)
            .collect();
        let want: Vec<u32> = spec_audio_channels(entry)
            .iter()
            .map(|c| *c as u32)
            .collect();
        assert_eq!(audio, want, "{name}: channels for each audio track");
        // Audio-set entries made before the picture measurement have no `video` info.
        let has_picture = entry["spec"]["video"].as_bool().unwrap_or(true);
        if has_picture {
            let video: Vec<_> = info
                .tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Video)
                .collect();
            assert_eq!(video.len(), 1, "{name}: video tracks");
            if !entry["video"].is_null() {
                assert_eq!(
                    video[0].codec_name.as_deref(),
                    entry["video"]["codec"].as_str(),
                    "{name}: codec"
                );
                let v = video[0].video().unwrap();
                assert_eq!(
                    u64::from(v.width.unwrap()),
                    entry["video"]["width"].as_u64().unwrap(),
                    "{name}"
                );
            }
        } else {
            assert!(
                info.tracks.iter().all(|t| t.kind != TrackKind::Video),
                "{name}"
            );
        }
        assert!(!info.raw_json.is_empty());
    }
    assert!(probed >= 20, "only {probed} files probed");
}

#[test]
#[ignore = "long"]
fn header_probe_under_300ms() {
    let manifest = manifest();
    let tool = ffprobe();
    let first = media_dir().join("h264_709.mp4");
    probe_header(&tool, &first).unwrap(); // warms the disk cache and the process start
    for (name, entry) in manifest["files"].as_object().unwrap() {
        if entry["spec"]["content"].is_string() {
            continue;
        }
        let t = Instant::now();
        probe_header(&tool, &media_dir().join(name)).unwrap();
        let took = t.elapsed();
        assert!(took < Duration::from_millis(300), "{name} took {took:?}");
    }
}

#[test]
fn header_probe_timeout_kills_child() {
    let dir = scratch("timeout");
    let pid_file = dir.join("pid");
    let tool = fake::sleeper(&dir, &pid_file);
    let file = dir.join("input.bin");
    std::fs::write(&file, b"x").unwrap();

    let t = Instant::now();
    let err = probe_header_with(
        &tool,
        &file,
        Duration::from_millis(1500),
        &CancelToken::new(),
    )
    .unwrap_err();
    let took = t.elapsed();
    assert_eq!(err, ProbeError::Timeout(Duration::from_millis(1500)));
    assert!(took >= Duration::from_millis(1500), "{took:?}");
    assert!(
        took < Duration::from_secs(3),
        "the call did not wait for the sleeper: {took:?}"
    );

    #[cfg(unix)]
    {
        let pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(!fake::alive(pid), "the sleeping child is still running");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn header_timeout_is_five_seconds() {
    assert_eq!(HEADER_TIMEOUT, Duration::from_secs(5));
}

#[test]
fn header_probe_cancel_ends_the_child() {
    let dir = scratch("cancel");
    let tool = fake::sleeper(&dir, &dir.join("pid"));
    let file = dir.join("input.bin");
    std::fs::write(&file, b"x").unwrap();
    let cancel = CancelToken::new();
    let c = cancel.clone();
    let t = Instant::now();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        c.cancel();
    });
    let err = probe_header_with(&tool, &file, Duration::from_secs(30), &cancel).unwrap_err();
    h.join().unwrap();
    assert_eq!(err, ProbeError::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(3));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "long"]
fn header_probe_not_media() {
    let tool = ffprobe();
    let dir = media_dir();
    let t = Instant::now();
    let text = probe_header(&tool, &dir.join("not_media.txt"));
    assert!(
        matches!(text, Err(ProbeError::Failed { code: Some(c), .. }) if c != 0),
        "{text:?}"
    );
    // Either outcome is fine for a cut file. It must return.
    match probe_header(&tool, &dir.join("truncated.mp4")) {
        Ok(info) => assert!(info.tracks.iter().any(|t| t.kind == TrackKind::Video)),
        Err(e) => assert!(
            matches!(e, ProbeError::Failed { .. } | ProbeError::Parse(_)),
            "{e}"
        ),
    }
    assert!(t.elapsed() < HEADER_TIMEOUT);
}

#[test]
fn header_probe_missing_file_needs_no_process() {
    let missing = std::env::temp_dir().join("anyplay-no-such-file.mov");
    let err = probe_header(Path::new("/no/such/ffprobe"), &missing).unwrap_err();
    assert_eq!(err, ProbeError::FileNotFound(missing));
}

#[test]
fn header_probe_reports_a_tool_that_cannot_start() {
    let dir = scratch("nostart");
    let file = dir.join("a.bin");
    std::fs::write(&file, b"x").unwrap();
    let err = probe_header(&dir.join("no_such_ffprobe"), &file).unwrap_err();
    assert!(matches!(err, ProbeError::Spawn(_)), "{err:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn header_probe_failed_tool_gives_exit_code_and_last_stderr_line() {
    let dir = scratch("failing");
    let tool = fake::failing(&dir);
    let file = dir.join("a.bin");
    std::fs::write(&file, b"x").unwrap();
    let err = probe_header(&tool, &file).unwrap_err();
    assert_eq!(
        err,
        ProbeError::Failed {
            code: Some(3),
            stderr: Some("boom".into())
        }
    );
    assert!(err.to_string().contains("boom"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn header_probe_garbage_output_is_a_parse_error() {
    let dir = scratch("garbage");
    let tool = fake::garbage(&dir);
    let file = dir.join("a.bin");
    std::fs::write(&file, b"x").unwrap();
    let err = probe_header(&tool, &file).unwrap_err();
    assert!(matches!(err, ProbeError::Parse(_)), "{err:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "long"]
fn header_probe_path_with_spaces_and_non_ascii() {
    let dir = scratch("names")
        .join("dir with spaces")
        .join("映像 ünï -dash");
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "clip with spaces.mp4",
        "caf\u{e9} \u{6620}\u{50cf} \u{1f3ac}.mp4",
        "-leading dash.mp4",
    ] {
        let copy = dir.join(name);
        std::fs::copy(media_dir().join("h264_709.mp4"), &copy).unwrap();
        let info = probe_header(&ffprobe(), &copy).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(info.video_tracks().count(), 1, "{name}");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}

/// A MOV whose index is first and whose media data is 2 GB of zeros. The file is sparse where
/// the file system allows it. A probe that read the media data would be far over 300 ms.
fn make_large_mov(dir: &Path) -> PathBuf {
    let small = dir.join("small.mov");
    let status = Command::new(ffmpeg())
        .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=160x90:rate=25:duration=1")
        .args(["-c:v", "mpeg4", "-movflags", "+faststart"])
        .arg(&small)
        .status()
        .unwrap();
    assert!(status.success());
    let mut bytes = std::fs::read(&small).unwrap();
    let mut at = 0usize;
    let mdat = loop {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if &bytes[at + 4..at + 8] == b"mdat" {
            break at;
        }
        at += size;
    };
    const TOTAL: u64 = 2 * 1024 * 1024 * 1024;
    bytes[mdat..mdat + 4].copy_from_slice(&((TOTAL - mdat as u64) as u32).to_be_bytes());
    let big = dir.join("large.mov");
    std::fs::write(&big, &bytes).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&big)
        .unwrap()
        .set_len(TOTAL)
        .unwrap();
    big
}

#[test]
#[ignore = "long"]
fn header_probe_large_file() {
    let dir = scratch("large");
    let big = make_large_mov(&dir);
    assert_eq!(
        std::fs::metadata(&big).unwrap().len(),
        2 * 1024 * 1024 * 1024
    );
    let tool = ffprobe();
    probe_header(&tool, &media_dir().join("h264_709.mp4")).unwrap(); // warm start
    let t = Instant::now();
    let info = probe_header(&tool, &big).unwrap();
    let took = t.elapsed();
    assert!(
        took < Duration::from_millis(300),
        "2 GB probe took {took:?}"
    );
    assert_eq!(info.container.size_bytes, Some(2 * 1024 * 1024 * 1024));
    assert_eq!(info.video_tracks().count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn locate_tools() {
    let root = scratch("locate");
    let exe = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let make = |dir: &Path| {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(exe);
        std::fs::write(&p, b"").unwrap();
        p
    };
    let setting = make(&root.join("setting"));
    let env = make(&root.join("env"));
    let pkg_dir = root.join("pkg");
    let pkg = make(&pkg_dir);
    let deps_dir = root.join("deps/platform");
    let deps = make(&deps_dir.join("bin"));
    let path_dir = root.join("path");
    let on_path = make(&path_dir);
    let path_var = std::env::join_paths([root.join("empty"), path_dir]).unwrap();

    let search = ToolSearch {
        setting: Some(setting.clone()),
        env: Some(env.clone().into_os_string()),
        exe_dir: Some(pkg_dir.clone()),
        deps_dir: Some(deps_dir.clone()),
        path_var: Some(path_var),
    };
    assert_eq!(search.locate().unwrap(), setting, "setting wins");
    let mut s = ToolSearch {
        setting: None,
        ..search.clone()
    };
    assert_eq!(s.locate().unwrap(), env, "then the environment");
    s.env = None;
    assert_eq!(
        s.locate().unwrap(),
        pkg,
        "then next to the executable (package)"
    );
    s.exe_dir = None;
    assert_eq!(s.locate().unwrap(), deps, "then target/deps (dev build)");
    s.deps_dir = Some(root.join("nothing"));
    assert_eq!(s.locate().unwrap(), on_path, "then PATH");

    // The platform folder itself also counts, for a flat layout.
    let flat = root.join("flat");
    let flat_tool = make(&flat);
    s.deps_dir = Some(flat);
    assert_eq!(s.locate().unwrap(), flat_tool);

    s.deps_dir = None;
    s.path_var = None;
    s.exe_dir = Some(root.join("empty"));
    match s.locate().unwrap_err() {
        ProbeError::ToolNotFound { tried } => assert_eq!(
            tried,
            [
                root.join("empty").join("runtime").join(exe),
                root.join("empty").join(exe)
            ]
        ),
        e => panic!("{e:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// The Windows package keeps the tools in `runtime\` beside the exe, with their DLLs.
#[test]
fn tool_lookup_prefers_runtime_dir() {
    let root = scratch("locate-runtime");
    let exe = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let make = |dir: &Path| {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(exe);
        std::fs::write(&p, b"").unwrap();
        p
    };
    let pkg = root.join("AnyPlay");
    let in_runtime = make(&pkg.join("runtime"));
    let beside = make(&pkg);
    let path_dir = root.join("path");
    let on_path = make(&path_dir);
    let mut s = ToolSearch {
        exe_dir: Some(pkg.clone()),
        deps_dir: Some(root.join("deps")),
        path_var: Some(std::env::join_paths([path_dir]).unwrap()),
        ..ToolSearch::default()
    };
    assert_eq!(s.locate().unwrap(), in_runtime, "runtime first");
    std::fs::remove_file(&in_runtime).unwrap();
    assert_eq!(s.locate().unwrap(), beside, "then next to the exe");
    std::fs::remove_file(&beside).unwrap();
    assert_eq!(s.locate().unwrap(), on_path, "then PATH, for development");
    // A folder named like the tool is not the tool.
    std::fs::create_dir_all(pkg.join("runtime").join(exe)).unwrap();
    assert_eq!(s.locate().unwrap(), on_path);
    s.path_var = None;
    assert!(matches!(
        s.locate().unwrap_err(),
        ProbeError::ToolNotFound { .. }
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn locate_tools_explicit_path_that_is_missing_is_an_error() {
    let root = scratch("locate-missing");
    let gone = root.join("gone");
    let s = ToolSearch {
        setting: Some(gone.clone()),
        ..ToolSearch::default()
    };
    assert_eq!(
        s.locate().unwrap_err(),
        ProbeError::ToolMissing(gone.clone())
    );
    let s = ToolSearch {
        env: Some(gone.clone().into_os_string()),
        ..ToolSearch::default()
    };
    assert_eq!(s.locate().unwrap_err(), ProbeError::ToolMissing(gone));
    let _ = std::fs::remove_dir_all(&root);
}

/// H.264 whose bitstream says BT.709 full and whose container says BT.2020 PQ limited.
fn make_conflict(dir: &Path, name: &str, frames: &str) -> Option<PathBuf> {
    let out = dir.join(name);
    let r = Command::new(ffmpeg())
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=320x180:r=25")
        .args([
            "-frames:v",
            frames,
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
        ])
        .args([
            // The tags of the frames go to the container. The options -color_trc and
            // -color_primaries do not, in FFmpeg 9.
            "-vf",
            "format=yuv420p,setparams=color_primaries=bt2020:color_trc=smpte2084:\
             colorspace=bt2020nc:range=tv",
            "-bsf:v",
            "h264_metadata=colour_primaries=1:transfer_characteristics=1:\
             matrix_coefficients=1:video_full_range_flag=1",
            "-movflags",
            "+write_colr",
        ])
        .arg(&out)
        .output()
        .unwrap();
    // A build of FFmpeg without x264 cannot make the file.
    if !r.status.success() {
        eprintln!("skipped: {}", String::from_utf8_lossy(&r.stderr));
        return None;
    }
    Some(out)
}

#[test]
#[ignore = "long"]
fn tag_sources_keep_the_container_and_the_bitstream_apart() {
    let dir = scratch("tag-sources");
    for name in ["conflict.mp4", "conflict.mkv"] {
        let Some(file) = make_conflict(&dir, name, "50") else {
            return;
        };
        let before = std::fs::read(&file).unwrap();
        let info = probe_header(&ffprobe(), &file).unwrap();
        assert!(has_two_tag_places(&info), "{name}");
        let s = read_tag_sources(&ffprobe(), &file, HEADER_TIMEOUT, &CancelToken::new())
            .unwrap()
            .unwrap();
        let c = s.conflict(ColorField::Matrix).unwrap();
        assert_eq!(c.container, "BT.2020 NC", "{name}");
        assert_eq!(c.bitstream, "BT.709", "{name}");
        assert!(s.conflict(ColorField::Primaries).is_some(), "{name}");
        assert!(s.conflict(ColorField::Transfer).is_some(), "{name}");
        let c = s.conflict(ColorField::Range).unwrap();
        assert_eq!(
            (&*c.container, &*c.bitstream),
            ("LIMITED", "FULL"),
            "{name}"
        );
        assert!(std::fs::read(&file).unwrap() == before, "{name} changed");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[cfg(unix)]
fn tag_sources_cancel_ends_the_child() {
    let dir = scratch("tags-cancel");
    let pid_file = dir.join("pid");
    let tool = fake::sleeper(&dir, &pid_file);
    let media = dir.join("media.mp4");
    std::fs::write(&media, b"x").unwrap();
    let cancel = CancelToken::new();
    let (stop, seen) = (cancel.clone(), pid_file.clone());
    let t = std::thread::spawn(move || {
        while std::fs::read_to_string(&seen).map_or(true, |s| s.trim().is_empty()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.cancel();
    });
    let r = read_tag_sources(&tool, &media, HEADER_TIMEOUT, &cancel);
    t.join().unwrap();
    assert_eq!(r, Err(ProbeError::Cancelled));
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    assert!(!fake::alive(pid.trim().parse().unwrap()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn locate_tools_in_this_checkout_finds_the_one_on_path_or_the_bundled_one() {
    // Smoke test that from_process builds a search from the real environment.
    let s = ToolSearch::from_process(None);
    assert!(s.path_var.is_some());
    if let Some(d) = &s.deps_dir {
        assert!(
            ["macos-arm64", "windows-x64", "linux-x64"]
                .iter()
                .any(|p| d.ends_with(p)),
            "{d:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_long_tag_does_not_cost_the_header() {
    let dir = scratch("long-tag");
    // Song words or an edit history in a tag give one line of JSON over 64 KiB.
    let tag = "x".repeat(70_000);
    std::fs::write(
        dir.join("out.json"),
        format!(r#"{{"streams":[],"format":{{"format_name":"mov","tags":{{"title":"{tag}"}}}}}}"#),
    )
    .unwrap();
    let tool = fake::tool(
        &dir,
        "long_ffprobe",
        &format!("cat '{}'", dir.join("out.json").display()),
    );
    let file = dir.join("a.mov");
    std::fs::write(&file, b"x").unwrap();
    let got = probe_header(&tool, &file);
    assert!(got.is_ok(), "{:?}", got.err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_fake_tool_runs_while_other_tests_start_programs() {
    let dir = scratch("busy");
    std::thread::scope(|s| {
        for t in 0..8 {
            let dir = &dir;
            s.spawn(move || {
                for i in 0..25 {
                    let tool = fake::tool(dir, &format!("tool-{t}-{i}"), "exit 0");
                    let ran = std::process::Command::new(&tool).status();
                    assert!(ran.is_ok(), "{ran:?}");
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}
