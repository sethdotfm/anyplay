//! The common codecs of ticket 091, from the generated media: the header probe names the codec
//! and the container, and a headless session plays 1 s with picture and sound.

use anyplay_app::app::view_model;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session, State};
use anyplay_app::transport::Cmd;
use anyplay_player::Options;
use anyplay_ui::model::FaultKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn media(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media`",
        p.display()
    );
    p
}

/// The codec names and the container name that the header probe gives.
fn probed(name: &str) -> (Vec<String>, Vec<String>, String) {
    let ffprobe = anyplay_probe::locate_ffprobe(None).expect("ffprobe: run `cargo xtask deps`");
    let info = anyplay_probe::probe_header(&ffprobe, &media(name)).unwrap();
    let names = |tracks: Vec<&anyplay_probe::Track>| {
        tracks.iter().filter_map(|t| t.codec_name.clone()).collect()
    };
    (
        names(info.video_tracks().collect()),
        names(info.audio_tracks().collect()),
        info.container.format_name.clone().unwrap_or_default(),
    )
}

/// Opens the file with no window and no sound device, plays 1 s, and checks that no fault came
/// and that every audio channel shows a level. Returns the number of audio channels.
fn play_one_second(name: &str, want_audio: bool) -> usize {
    play_file(name, &media(name), want_audio).0
}

/// As `play_one_second` for any path. Also returns the frame number that the readout shows.
fn play_file(name: &str, path: &Path, want_audio: bool) -> (usize, Option<u64>) {
    let mut s = Session::with_tools(
        Box::new(|| MpvPlayer::headless(&Options::null()).map(|p| Box::new(p) as Box<dyn Player>)),
        std::sync::Arc::new(anyplay_app::measure::RealTools::locate(None)),
        None,
    );
    s.open(path);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(
            !matches!(s.state(), State::Failed { .. }),
            "{name}: {:?}",
            s.state()
        );
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "{name}: no first frame: {:?}",
            s.state()
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(Cmd::Toggle, t0.elapsed().as_secs_f64());
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        s.poll();
        s.tick(t0.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(8));
    }
    let vm = view_model(&mut s, false);
    assert!(
        matches!(s.state(), State::Ready { .. }),
        "{name}: {:?}",
        s.state()
    );
    // The test pictures carry no color tags, which is not a decode fault. Frames a stalled
    // runner drops are an event, not a fault.
    let bad: Vec<_> = vm
        .faults
        .iter()
        .filter(|f| !matches!(f.kind, FaultKind::ColorAssumed))
        .collect();
    assert!(bad.is_empty(), "{name}: {bad:?}");
    let channels = vm.audio.channels.len();
    if want_audio {
        assert!(channels > 0, "{name}: no audio channel");
        for (i, c) in vm.audio.channels.iter().enumerate() {
            assert!(!c.silent, "{name}: channel {} has no signal", i + 1);
        }
    }
    let frame = vm.transport.frame_number;
    s.close();
    s.wait_released(Duration::from_secs(2));
    (channels, frame)
}

fn check(name: &str, video: Option<&str>, audio: Option<&str>, container: &str) {
    let (v, a, c) = probed(name);
    assert_eq!(v.first().map(String::as_str), video, "{name}: video codec");
    assert_eq!(a.first().map(String::as_str), audio, "{name}: audio codec");
    assert!(
        c.split(',').any(|x| x == container),
        "{name}: container {c}"
    );
    play_one_second(name, audio.is_some());
}

#[test]
#[ignore = "long"]
fn vp9_webm_probes_and_plays() {
    check("vp9.webm", Some("vp9"), Some("vorbis"), "webm");
}

#[test]
#[ignore = "long"]
fn vp8_webm_probes_and_plays() {
    check("vp8.webm", Some("vp8"), Some("vorbis"), "webm");
}

#[test]
#[ignore = "long"]
fn av1_ivf_probes_and_plays() {
    check("av1.ivf", Some("av1"), None, "ivf");
}

#[test]
#[ignore = "long"]
fn mpeg2_ts_probes_and_plays() {
    check("mpeg2.ts", Some("mpeg2video"), Some("mp2"), "mpegts");
}

#[test]
#[ignore = "long"]
fn mpeg2_ps_probes_and_plays() {
    check("mpeg2.mpg", Some("mpeg2video"), Some("mp2"), "mpeg");
}

#[test]
#[ignore = "long"]
fn vorbis_ogg_has_audio_and_meters() {
    check("vorbis.ogg", None, Some("vorbis"), "ogg");
}

#[test]
#[ignore = "long"]
fn dts_has_audio_and_meters() {
    check("dts.mka", None, Some("dts"), "matroska");
}

#[test]
#[ignore = "long"]
fn hap_alpha_mov_probes_and_plays() {
    check("hap_alpha.mov", Some("hap"), None, "mov");
}

#[test]
#[ignore = "long"]
fn hap_q_mov_probes_and_plays() {
    check("hap_q.mov", Some("hap"), None, "mov");
}

/// One frame from FATE: `keep-open` holds it, so the session stays Ready for the whole second.
#[test]
#[ignore = "long"]
fn notchlc_mov_probes_and_plays() {
    check("notchlc.mov", Some("notchlc"), None, "mov");
}

/// Every clip of the codec, HAP and NotchLC, still, DNx, ProRes and AVI sets opens and plays 1 s
/// with no CANNOT PLAY THIS FILE. The wide build must decode all of them.
#[test]
#[ignore = "long"]
fn every_sample_plays_without_cannot_play() {
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(media("manifest.json")).unwrap()).unwrap();
    let mut names: Vec<&str> = manifest["files"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, v)| {
            ["codecs", "hap_notchlc", "stills", "dnx", "prores", "avi"]
                .contains(&v["set"].as_str().unwrap_or(""))
        })
        .map(|(k, _)| k.as_str())
        .collect();
    names.sort_unstable();
    assert!(names.len() >= 30, "only {} samples: {names:?}", names.len());
    let mut bad = Vec::new();
    for name in names {
        let r = std::panic::catch_unwind(|| play_one_second(name, false));
        if r.is_err() {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "these samples did not play: {bad:?}");
}

/// A Matroska file with one keyframe. Opening it must not lose the frames after the keyframe:
/// the tap start makes mpv reselect the audio track, and its demuxer then refreshes with a seek.
#[test]
#[ignore = "long"]
fn mkv_with_one_keyframe_plays_every_frame() {
    // The bundled ffmpeg has no lavfi sources and is on PATH on Windows: the clip needs the full build.
    let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG")
        .map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    let dir = std::env::temp_dir().join(format!("anyplay-one-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("one_key.mkv");
    let made = std::process::Command::new(&ffmpeg)
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=30",
        ])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"])
        .args([
            "-t", "3", "-c:v", "libvpx", "-g", "1000", "-c:a", "vorbis", "-strict", "-2", "-ac",
            "2",
        ])
        .arg(&path)
        .status()
        .expect("ffmpeg");
    assert!(made.success(), "ffmpeg could not make the clip");
    let (_, frame) = play_file("one_key.mkv", &path, true);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        frame.is_some_and(|n| n > 20),
        "the frame number did not move past 20: {frame:?}"
    );
}
