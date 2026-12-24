//! AVI clips of the `avi` gen-media set: each one shows its picture, and the pinned FFmpeg
//! decodes each one. A missing decoder plays the PCM track over a blank picture.

mod common;

use anyplay_player::{SwFormat, read_video_info};
use common::*;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Name, ffprobe codec_name and fourcc (`None`: fourcc 0) of each clip.
const AVI_SET: &[(&str, &str, Option<&str>)] = &[
    ("avi_mjpeg.avi", "mjpeg", Some("MJPG")),
    ("avi_dv.avi", "dvvideo", Some("dvsd")),
    ("avi_xvid.avi", "mpeg4", Some("XVID")),
    ("avi_div3.avi", "msmpeg4v3", Some("DIV3")),
    ("avi_bgr24.avi", "rawvideo", None),
    ("avi_uyvy.avi", "rawvideo", Some("UYVY")),
    ("avi_h264.avi", "h264", Some("H264")),
    ("avi_dnxhd.avi", "dnxhd", Some("AVdn")),
];

struct Clip {
    name: &'static str,
    codec: &'static str,
    tag: Option<&'static str>,
    width: u32,
    height: u32,
}

/// The manifest's AVI set must match the table, so a new clip cannot go untested.
fn avi_set() -> Vec<Clip> {
    let m = manifest();
    let files = m["files"].as_object().unwrap();
    let mut listed: Vec<&str> = files
        .iter()
        .filter(|(_, v)| v["set"] == "avi")
        .map(|(k, _)| k.as_str())
        .collect();
    listed.sort_unstable();
    let mut want: Vec<&str> = AVI_SET.iter().map(|c| c.0).collect();
    want.sort_unstable();
    assert_eq!(listed, want, "the avi set in manifest.json");
    AVI_SET
        .iter()
        .map(|&(name, codec, tag)| {
            let v = &files[name]["video"];
            let size = |k: &str| {
                v[k].as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or_else(|| panic!("{name}: no {k} in the manifest"))
            };
            Clip {
                name,
                codec,
                tag,
                width: size("width"),
                height: size("height"),
            }
        })
        .collect()
}

/// The bin directory of the pinned build. `ANYPLAY_DEPS_BIN` names one built by hand.
fn pinned_bin() -> PathBuf {
    if let Some(dir) = std::env::var_os("ANYPLAY_DEPS_BIN") {
        return dir.into();
    }
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x86_64",
        ("windows", "x86_64") => "windows-x64",
        ("linux", "x86_64") => "linux-x64",
        other => panic!("no pinned FFmpeg for {other:?}: set ANYPLAY_DEPS_BIN"),
    };
    root().join("target/deps").join(platform).join("bin")
}

fn pinned(tool: &str) -> PathBuf {
    let p = pinned_bin().join(format!("{tool}{}", std::env::consts::EXE_SUFFIX));
    assert!(
        p.is_file(),
        "{} is missing: run `cargo xtask deps`",
        p.display()
    );
    p
}

/// Exit status, stdout and stderr.
fn run(tool: &Path, args: &[&OsStr]) -> (bool, String, String) {
    let out = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", tool.display()));
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        String::from_utf8_lossy(&out.stderr).trim().to_string(),
    )
}

#[test]
#[ignore = "long"]
fn pinned_ffmpeg_decodes_avi_set() {
    let (ffprobe, ffmpeg) = (pinned("ffprobe"), pinned("ffmpeg"));
    let mut bad = Vec::new();
    for clip in avi_set() {
        let file = media(clip.name);
        let f = file.as_os_str();
        let (ok, out, err) = run(
            &ffprobe,
            &[
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,codec_tag_string",
                "-of",
                "csv=p=0",
                "-i",
            ]
            .map(OsStr::new)
            .into_iter()
            .chain([f])
            .collect::<Vec<_>>(),
        );
        let want = format!("{},{}", clip.codec, clip.tag.unwrap_or("[0][0][0][0]"));
        if !ok || out != want {
            bad.push(format!(
                "{}: ffprobe gave {out:?}, want {want:?}. {err}",
                clip.name
            ));
        }
        // One frame of each stream: a missing decoder fails, and nothing runs unbounded.
        for (map, frames) in [("0:v:0", "-frames:v"), ("0:a:0", "-frames:a")] {
            let args: Vec<&OsStr> = ["-nostdin", "-v", "error", "-xerror", "-i"]
                .map(OsStr::new)
                .into_iter()
                .chain([f])
                .chain(["-map", map, frames, "1", "-f", "null", "-"].map(OsStr::new))
                .collect();
            let (ok, _, err) = run(&ffmpeg, &args);
            if !ok || !err.is_empty() {
                bad.push(format!("{} {map}: ffmpeg failed. {err}", clip.name));
            }
        }
    }
    assert!(bad.is_empty(), "the pinned FFmpeg:\n{}", bad.join("\n"));
}

/// The rendered picture has detail: testsrc2 has colour bars, a blank picture is one colour.
fn has_picture(rgb0: &[u8]) -> bool {
    let greens = rgb0.as_chunks::<4>().0.iter().map(|p| p[1]);
    let (lo, hi) = greens.fold((u8::MAX, 0), |(lo, hi), g| (lo.min(g), hi.max(g)));
    hi.saturating_sub(lo) > 64
}

#[test]
fn blank_picture_is_not_a_picture() {
    assert!(!has_picture(&[0, 0, 0, 0].repeat(64)));
    assert!(!has_picture(&[30, 30, 30, 0].repeat(64)));
    let mut bars = [0, 16, 0, 0].repeat(32);
    bars.extend([0, 235, 0, 0].repeat(32));
    assert!(has_picture(&bars));
}

#[test]
#[ignore = "long"]
fn avi_clips_show_video() {
    let _g = serial();
    let mut bad = Vec::new();
    for clip in avi_set() {
        let mut h = sw::Harness::open(clip.name);
        let end = Instant::now() + Duration::from_secs(5);
        let report = loop {
            h.service();
            while h.core.next_event(Duration::ZERO).is_some() {}
            if let Some(r) = read_video_info(&h.core) {
                break Some(r);
            }
            if Instant::now() >= end {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let Some(r) = report else {
            bad.push(format!("{}: no first video frame in 5 s", clip.name));
            continue;
        };
        if r.width == 0 || r.height == 0 || (r.width, r.height) != (clip.width, clip.height) {
            bad.push(format!(
                "{}: frame size {}x{}, want {}x{}",
                clip.name, r.width, r.height, clip.width, clip.height
            ));
            continue;
        }
        let (w, h_px) = (r.width as usize, r.height as usize);
        let mut buf = vec![0u8; w * h_px * 4];
        h.rc.update();
        h.rc.render_sw(&mut buf, w, h_px, w * 4, SwFormat::Rgb0)
            .unwrap();
        if !has_picture(&buf) {
            bad.push(format!("{}: the rendered frame is blank", clip.name));
        }
    }
    assert!(bad.is_empty(), "AVI clips:\n{}", bad.join("\n"));
}
