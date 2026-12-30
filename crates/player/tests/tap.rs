//! The audio tap in real mpv. Levels come from the generated media (`cargo xtask gen-media`) and
//! are compared with its manifest.

mod common;

use anyplay_meters::graph::Monitor;
use anyplay_meters::parse::{LoudnessSource, integrated_reading, window_reading};
use anyplay_player::{Core, Event, Options, TapSession, audio_position};
use common::*;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

struct Rig {
    core: Core,
    tap: Option<TapSession>,
    clock: Instant,
}

impl Rig {
    fn open_with(name: &str, options: Options) -> Rig {
        Self::open_path(&media(name), options)
    }

    fn open_path(path: &std::path::Path, options: Options) -> Rig {
        let core = Core::create(&options).unwrap();
        core.load(path).unwrap();
        core.wait_for(Duration::from_secs(10), |e| match e {
            Event::FileLoaded => Some(()),
            Event::LoadFailed { reason, .. } => panic!("load failed: {reason}"),
            _ => None,
        })
        .expect("loaded");
        let tap = TapSession::start_for_core(&core).unwrap();
        Rig {
            core,
            tap,
            clock: Instant::now(),
        }
    }

    fn open(name: &str) -> Rig {
        Self::open_with(name, Options::null())
    }

    fn tap(&mut self) -> &mut TapSession {
        self.tap.as_mut().expect("the file has audio")
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn play(&self) {
        self.core.set_property("pause", "no").unwrap();
    }

    /// One UI update.
    fn step(&mut self) {
        while self.core.next_event(Duration::ZERO).is_some() {}
        let (now, pts) = (self.now(), audio_position(&self.core));
        if let Some(t) = self.tap.as_mut() {
            t.update(now, pts);
        }
    }

    fn run_for(&mut self, d: Duration) {
        let end = Instant::now() + d;
        while Instant::now() < end {
            self.step();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// Plays until the end of the file, then lets the last frames through.
    fn play_to_end(&mut self) {
        self.core
            .observe("eof-reached", anyplay_player::ObserveFormat::Flag)
            .unwrap();
        self.play();
        let end = Instant::now() + Duration::from_secs(25);
        let mut eof = false;
        while !eof && Instant::now() < end {
            let (now, pts) = (self.now(), audio_position(&self.core));
            if let Some(t) = self.tap.as_mut() {
                t.update(now, pts);
            }
            if let Some(ev) = self.core.next_event(Duration::from_millis(8)) {
                eof = matches!(&ev, Event::Property { name, value } if name == "eof-reached" && value.as_bool() == Some(true));
            }
        }
        assert!(eof, "did not reach the end");
        self.run_for(Duration::from_millis(500));
    }

    fn seek(&mut self, t: f64) {
        self.core
            .command(&["seek", &t.to_string(), "absolute+exact"])
            .unwrap();
        self.tap().seek(t, false);
    }
}

struct Expect {
    silent: bool,
    peak: f64,
    rms: f64,
}

fn expected(name: &str) -> Vec<Expect> {
    let m = manifest();
    m["files"][name]["expected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| Expect {
            silent: e["silent"].as_bool().unwrap(),
            peak: e["peak_dbfs"].as_f64().unwrap_or(f64::NEG_INFINITY),
            rms: e["rms_dbfs"].as_f64().unwrap_or(f64::NEG_INFINITY),
        })
        .collect()
}

/// Plays a few seconds and compares each channel with the manifest.
fn check_levels(name: &str, seconds: u64) {
    check_levels_with(name, seconds, |_| {});
}

/// `setup` runs on the open core before play.
fn check_levels_with(name: &str, seconds: u64, setup: impl FnOnce(&Core)) {
    let want = expected(name);
    let mut r = Rig::open(name);
    setup(&r.core);
    assert_eq!(r.tap().channels() as usize, want.len(), "{name}: channels");
    assert_eq!(r.tap().model().channel_count(), want.len());
    r.play();
    r.run_for(Duration::from_secs(seconds));
    let model = r.tap().model();
    for (i, w) in want.iter().enumerate() {
        let c = model.channel(i).unwrap();
        if w.silent {
            assert!(
                c.highest_db < -90.0,
                "{name} ch{}: expected no signal, peak {}",
                i + 1,
                c.highest_db
            );
            assert!(!c.clip());
            continue;
        }
        assert!(
            (f64::from(c.highest_db) - w.peak).abs() < 0.1,
            "{name} ch{}: peak {} want {}",
            i + 1,
            c.highest_db,
            w.peak
        );
        assert!(
            (f64::from(c.rms_db) - w.rms).abs() < 0.1,
            "{name} ch{}: rms {} want {}",
            i + 1,
            c.rms_db,
            w.rms
        );
    }
    let s = r.tap().stats();
    assert_eq!(s.levels.frames_lost, 0, "datagrams lost");
}

#[test]
#[ignore = "long"]
fn tap_16_mono_levels() {
    let _g = serial();
    check_levels("mono16_one_silent.mxf", 3);
    // Channel 7 is the silent one.
    let want = expected("mono16_one_silent.mxf");
    assert!(want[6].silent && want.iter().filter(|w| w.silent).count() == 1);
}

#[test]
#[ignore = "long"]
fn tap_multichannel_16_levels() {
    let _g = serial();
    check_levels("multichannel_16.mov", 3);
}

#[test]
#[ignore = "long"]
fn tap_32_channels() {
    let _g = serial();
    check_levels("ch32.mov", 3);
    let r = Rig::open("ch32.mov");
    assert_eq!(r.tap.as_ref().unwrap().channels(), 32);
    assert_eq!(r.tap.as_ref().unwrap().channels_not_shown(), 0);
}

#[test]
#[ignore = "long"]
fn tap_loudness_matches_reference() {
    let _g = serial();
    let m = manifest();
    let want = &m["files"]["surround_51.mov"]["reference"][0];
    let (lufs, tp) = (
        want["integrated_lufs"].as_f64().unwrap(),
        want["true_peak_dbtp"].as_f64().unwrap(),
    );
    let mut r = Rig::open("surround_51.mov");
    assert_eq!(r.tap().source(), LoudnessSource::Track(0));
    r.play_to_end();
    let l = r.tap().loudness().expect("loudness");
    assert!(
        (f64::from(l.integrated_lufs) - lufs).abs() < 0.1,
        "integrated {} want {lufs}",
        l.integrated_lufs
    );
    assert!(
        (f64::from(l.true_peak_dbtp) - tp).abs() < 0.1,
        "true peak {} want {tp}",
        l.true_peak_dbtp
    );
}

#[test]
#[ignore = "long"]
fn tap_clip_detected() {
    let _g = serial();
    let mut r = Rig::open("clipped.mov");
    assert_eq!(r.tap().channels(), 1);
    r.play();
    r.run_for(Duration::from_secs(2));
    let c = r.tap().model().channel(0).unwrap();
    assert!(c.clip(), "clip not set, highest {}", c.highest_db);
    // A clean file does not clip.
    let mut r2 = Rig::open("sine_m20_stereo.mov");
    r2.play();
    r2.run_for(Duration::from_secs(2));
    let model = r2.tap().model();
    assert!(!model.channel(0).unwrap().clip() && !model.channel(1).unwrap().clip());
    // RESET clears it.
    r.tap().reset();
    assert!(!r.tap().model().channel(0).unwrap().clip());
}

fn set(v: &[u32]) -> BTreeSet<u32> {
    v.iter().copied().collect()
}

#[test]
#[ignore = "long"]
fn tap_monitor_change_keeps_track_loudness() {
    let _g = serial();
    let mut r = Rig::open("surround_51.mov");
    r.play();
    r.run_for(Duration::from_secs(4));
    let before = r.tap().track_loudness(0).expect("loudness").integrated_lufs;
    assert!(before.is_finite() && before > -30.0, "{before}");

    let mut worst = f32::INFINITY;
    for solo in [&[3u32][..], &[1, 2], &[], &[5]] {
        let monitor = Monitor {
            solo: set(solo),
            ..Monitor::with_pair(1, 2, 6)
        };
        r.tap
            .as_mut()
            .unwrap()
            .set_monitor(&r.core, monitor, audio_position(&r.core).unwrap_or(0.0))
            .unwrap();
        for _ in 0..40 {
            r.step();
            std::thread::sleep(Duration::from_millis(10));
            if let Some(l) = r.tap().track_loudness(0) {
                worst = worst.min(l.integrated_lufs);
            }
        }
    }
    // The integrated value never restarted: no drop to the empty value, and it is still near.
    assert!(
        worst > before - 2.0,
        "integrated fell to {worst} from {before}"
    );
    let after = r.tap().track_loudness(0).unwrap().integrated_lufs;
    assert!((after - before).abs() < 2.0, "{before} -> {after}");
    // Audio goes on and the monitor is as set. On a slow runner the loops above can last past the
    // 10 s file, and keep-open then pauses on the last frame.
    let ended = r.core.property_bool("eof-reached") == Some(true);
    assert!(ended || r.core.property_bool("pause") == Some(false));
    assert_eq!(r.tap().monitor().solo, set(&[5]));
}

#[test]
#[ignore = "long"]
fn tap_pair_loudness_for_unnamed_layout() {
    let _g = serial();
    let mut r = Rig::open("multichannel_16.mov");
    // 16 unnamed channels: the pair has its own loudness stage.
    assert_eq!(r.tap().source(), LoudnessSource::Pair);
    r.play();
    r.run_for(Duration::from_secs(3));
    let l = r.tap().loudness().expect("pair loudness");
    assert!(l.integrated_lufs.is_finite(), "{l:?}");
    // Changing the pair restarts only the pair: the levels keep coming.
    let monitor = Monitor::with_pair(3, 4, 16);
    r.tap
        .as_mut()
        .unwrap()
        .set_monitor(&r.core, monitor, audio_position(&r.core).unwrap_or(0.0))
        .unwrap();
    let before = r.tap().stats().pushed;
    r.run_for(Duration::from_secs(1));
    assert!(r.tap().stats().pushed > before + 20);
}

/// Integrated loudness and true peak from the full ffmpeg `ebur128`, for the first `channels`
/// listed (or the whole file when `pan` is empty). Bounded by `-t`.
fn reference_loudness(name: &str, pan: &str) -> (f64, f64) {
    let af = if pan.is_empty() {
        "ebur128=peak=true".to_string()
    } else {
        format!("{pan},ebur128=peak=true")
    };
    let out = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-hide_banner", "-t", "30", "-i"])
    .arg(media(name))
    .args(["-vn", "-af", &af, "-f", "null", "-"])
    .output()
    .expect("ffmpeg");
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().unwrap();
    let after = |key: &str| -> f64 {
        let line = summary
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("no {key} in {summary}"));
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    };
    (after("I:"), after("Peak:"))
}

fn assert_near(what: &str, got: f32, want: f64) {
    assert!(
        (f64::from(got) - want).abs() < 0.1,
        "{what}: {got} want {want}"
    );
}

/// `ametadata` prints true peak as linear with 3 decimals, so a low peak reads up to 0.0005 high
/// or low. The allowance is that step in dB, on top of the 0.1 of SPEC section 14.
fn assert_true_peak(what: &str, got: f32, want: f64) {
    let step = 20.0 * (1.0 + 0.0005 / 10f64.powf(want / 20.0)).log10();
    assert!(
        (f64::from(got) - want).abs() < 0.1 + step,
        "{what}: {got} want {want} (step {step:.3})"
    );
}

/// The loudness cells measure the monitor pair itself when the track has no standard layout
/// (SPEC 6.2), not the whole 16-channel track, and solo or mute do not move them.
#[test]
#[ignore = "long"]
fn tap_pair_loudness_matches_reference_pair() {
    let _g = serial();
    for (pair, solo) in [((1, 2), &[][..]), ((3, 4), &[]), ((15, 16), &[9u32])] {
        let pan = format!("pan=stereo|c0=c{}|c1=c{}", pair.0 - 1, pair.1 - 1);
        let (lufs, tp) = reference_loudness("multichannel_16.mov", &pan);
        let mut r = Rig::open("multichannel_16.mov");
        let monitor = Monitor {
            solo: set(solo),
            ..Monitor::with_pair(pair.0, pair.1, 16)
        };
        r.tap
            .as_mut()
            .unwrap()
            .set_monitor(&r.core, monitor, audio_position(&r.core).unwrap_or(0.0))
            .unwrap();
        assert_eq!(r.tap().source(), LoudnessSource::Pair);
        r.play_to_end();
        let l = r.tap().loudness().expect("pair loudness");
        assert_near(&format!("integrated {pair:?}"), l.integrated_lufs, lufs);
        assert_true_peak(&format!("true peak {pair:?}"), l.true_peak_dbtp, tp);
    }
}

/// A stereo track still measures as a whole, and the reference is the plain file.
#[test]
#[ignore = "long"]
fn tap_stereo_track_loudness_matches_reference() {
    let _g = serial();
    let (lufs, tp) = reference_loudness("sine_m20_stereo.mov", "");
    let mut r = Rig::open("sine_m20_stereo.mov");
    assert_eq!(r.tap().source(), LoudnessSource::Track(0));
    r.play_to_end();
    let l = r.tap().loudness().expect("loudness");
    assert_near("integrated", l.integrated_lufs, lufs);
    assert_true_peak("true peak", l.true_peak_dbtp, tp);
}

#[test]
#[ignore = "long"]
fn tap_seek_resyncs() {
    let _g = serial();
    let mut r = Rig::open("multichannel_16.mov");
    r.play();
    r.run_for(Duration::from_millis(2500));
    // Forward seek: the queued frames of the old position must not apply.
    r.seek(8.0);
    assert_eq!(r.tap().model().queued(), 0);
    // The old reading goes with the seek, and the new graph prints floors until windows fill.
    assert!(r.tap().loudness().is_none());
    r.run_for(Duration::from_millis(1500));
    if let Some(l) = r.tap().loudness() {
        assert!(window_reading(l.short_term_lufs).is_none(), "{l:?}");
        assert!(integrated_reading(l.integrated_lufs).is_some() || l.integrated_lufs <= -70.0);
    }
    let min = r
        .tap()
        .stats()
        .min_pts_since_seek
        .expect("frames after seek");
    assert!(
        min >= 7.5,
        "a frame from before the seek reached the model: {min}"
    );
    // Backward seek.
    r.seek(1.0);
    r.run_for(Duration::from_millis(1500));
    let min = r
        .tap()
        .stats()
        .min_pts_since_seek
        .expect("frames after seek");
    assert!((0.5..2.5).contains(&min), "after a backward seek: {min}");
    assert!(r.tap().stats().discarded > 0, "stale frames were dropped");
    // The picture of the meters is of the new position.
    let pts = r.tap().displayed_pts().unwrap();
    assert!((0.9..3.5).contains(&pts), "{pts}");
}

/// A file that is loud for 2 s and then quiet, played for 1 s and paused.
fn paused_in_the_loud_part() -> Rig {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("loud_then_quiet.mkv");
    let made = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-y", "-v", "error", "-f", "lavfi", "-i"])
    .arg("aevalsrc='if(lt(t,2),1.4,0.01)*sin(1000*2*PI*t)':s=48000:d=8")
    .args(["-ac", "2", "-c:a", "pcm_f32le"])
    .arg(&path)
    .status()
    .expect("ffmpeg starts");
    assert!(made.success());
    let mut r = Rig::open_path(&path, Options::null());
    r.play();
    r.run_for(Duration::from_millis(1000));
    r.core.set_property("pause", "yes").unwrap();
    r.run_for(Duration::from_millis(100));
    r
}

/// Seeks to `target`, tells the tap `said` as the new position, and updates it as the app does
/// for a stopped file. Gives the bar of channel 1.
fn bar_after_paused_seek(r: &mut Rig, target: f64, said: Option<f64>) -> f32 {
    r.tap().seek_begins();
    r.core
        .command(&["seek", &target.to_string(), "absolute+exact"])
        .unwrap();
    r.core
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, Event::PlaybackRestart).then_some(())
        })
        .expect("the seek ends");
    let to = said.or_else(|| audio_position(&r.core)).unwrap();
    r.tap().seek(to, true);
    if said.is_some() {
        let now = r.now();
        r.tap().update(now, said);
    }
    let end = Instant::now() + Duration::from_millis(700);
    while Instant::now() < end {
        let now = r.now();
        if r.tap().waits_for_place(now) {
            r.step();
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    r.tap().model().channel(0).unwrap().bar_db
}

/// mpv can say that a seek ended before it says where. The app stops the updates of a stopped
/// file soon after, so a bar of the old place would stay.
#[test]
#[ignore = "long"]
fn a_position_that_comes_late_after_a_seek_takes_the_old_bars_away() {
    let _g = serial();
    let mut r = paused_in_the_loud_part();
    let old = audio_position(&r.core);
    let quiet = bar_after_paused_seek(&mut r, 5.0, old);
    assert!((-46.0..-36.0).contains(&quiet), "{quiet} dBFS");
}

/// mpv takes the delay of the sound output off the position, so it is before the first level.
#[test]
#[ignore = "long"]
fn a_seek_in_a_stopped_file_shows_its_first_level() {
    let _g = serial();
    let mut r = paused_in_the_loud_part();
    let quiet = bar_after_paused_seek(&mut r, 5.0, None);
    assert!((-46.0..-36.0).contains(&quiet), "at 5 s: {quiet} dBFS");
    let loud = bar_after_paused_seek(&mut r, 0.5, None);
    assert!(loud > -6.0, "at 0.5 s: {loud} dBFS");
}

/// A MOV with a 7.1 PCM track, 4 dB down from each channel to the next. MOV has the side pair
/// before the back pair, which FFmpeg reads as a custom channel order. With `stereo_first` a
/// stereo track comes before it.
fn mov_with_71(stereo_first: bool) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("surround_71_{stereo_first}.mov"));
    let tones: Vec<String> = (0..8)
        .map(|i| format!("{:.6}*sin(2*PI*1000*t)", level_71(i)))
        .collect();
    let mut cmd = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    );
    cmd.args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("aevalsrc={}:c=7.1:s=48000:d=5", tones.join("|")))
        .args(["-f", "lavfi", "-i", "anullsrc=cl=stereo:r=48000:d=5"]);
    if stereo_first {
        cmd.args(["-map", "1"]);
    }
    let out = cmd
        .args(["-map", "0", "-c:a", "pcm_s24le"])
        .arg(&path)
        .output()
        .expect("ffmpeg");
    assert!(out.status.success(), "{out:?}");
    path
}

/// The peak of channel `i` (from 0) of `mov_with_71`.
fn level_71(i: i32) -> f64 {
    10f64.powf(f64::from(-6 - 4 * i) / 20.0)
}

#[test]
#[ignore = "long"]
fn tap_shows_71_from_a_mov() {
    let _g = serial();
    for (stereo_first, before) in [(false, 0), (true, 2)] {
        let mut r = Rig::open_path(&mov_with_71(stereo_first), Options::null());
        assert_eq!(r.tap().channels() as usize, before + 8);
        // SOLO of the last channel must reach the last channel of the file.
        let mut solo = r.tap().monitor().clone();
        solo.solo.insert(before as u32 + 8);
        let core = &r.core;
        r.tap
            .as_mut()
            .unwrap()
            .set_monitor(core, solo, 0.0)
            .unwrap();
        // After the monitor mix, in the metadata of the filter `level`.
        core.command(&["af", "add", "@level:lavfi=[astats=metadata=1:reset=1]"])
            .unwrap();
        r.play();
        r.run_for(Duration::from_secs(2));
        for i in 0..8 {
            let got = f64::from(r.tap().model().channel(before + i).unwrap().highest_db);
            let want = 20.0 * level_71(i as i32).log10();
            assert!((got - want).abs() < 0.1, "ch {}: {got} not {want}", i + 1);
        }
        let heard: f64 = r
            .core
            .property_string("af-metadata/level/lavfi.astats.1.Peak_level")
            .and_then(|s| s.parse().ok())
            .expect("level of the monitor mix");
        let want = 20.0 * level_71(7).log10();
        assert!((heard - want).abs() < 0.2, "solo: {heard} not {want}");
    }
}

/// A transport stream of two tones of 5 s that start at these times.
fn stream_with_a_jump(offsets: [&str; 2]) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("timestamp_jump_{}_{}.ts", offsets[0], offsets[1]));
    let mut stream = Vec::new();
    for offset in offsets {
        let out = std::process::Command::new(
            std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
        )
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
        .arg("sine=frequency=1000:sample_rate=48000:duration=5")
        .args(["-ac", "2", "-c:a", "mp2", "-output_ts_offset", offset])
        .args(["-f", "mpegts", "pipe:1"])
        .output()
        .expect("ffmpeg");
        assert!(out.status.success(), "{out:?}");
        stream.extend(out.stdout);
    }
    std::fs::write(&path, stream).unwrap();
    path
}

/// A transport stream with two stereo tones. The table names both, but the first has no sound data,
/// so nothing tells its channel count.
fn stream_with_an_unknown_track() -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("unknown_track.ts");
    let out = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
    .arg("sine=frequency=1000:sample_rate=48000:duration=5")
    .args(["-map", "0", "-map", "0", "-ac", "2", "-c:a", "mp2"])
    .args(["-streamid", "0:256", "-streamid", "1:257"])
    .args(["-f", "mpegts", "pipe:1"])
    .output()
    .expect("ffmpeg");
    assert!(out.status.success(), "{out:?}");
    let mut stream = out.stdout;
    for p in stream.as_chunks_mut::<188>().0 {
        if u16::from_be_bytes([p[1] & 0x1f, p[2]]) == 256 {
            // No start flag and no payload that a parser can read.
            p[1] &= !0x40;
            p[4..].fill(0);
            p[3] = 0x10 | (p[3] & 0x0f);
        }
    }
    std::fs::write(&path, stream).unwrap();
    path
}

#[test]
#[ignore = "long"]
fn tap_leaves_out_a_track_with_no_channel_count() {
    let _g = serial();
    let mut r = Rig::open_path(&stream_with_an_unknown_track(), Options::null());
    let counts: Vec<u32> = r.core.tracks().iter().map(|t| t.channels).collect();
    assert_eq!(counts, [0, 2]);
    // The good track keeps its number in the file.
    let aids: Vec<u32> = anyplay_player::audio_tracks(&r.core)
        .iter()
        .map(|t| t.aid)
        .collect();
    assert_eq!(aids, [2]);
    assert_eq!(r.tap().channels(), 2);
    r.play();
    r.run_for(Duration::from_secs(2));
    let peak = r.tap().model().channel(0).unwrap().highest_db;
    assert!(peak > -30.0, "peak {peak}");
}

#[test]
#[ignore = "long"]
fn tap_recovers_from_a_jump_in_the_timestamps() {
    let _g = serial();
    let mut r = Rig::open_path(&stream_with_a_jump(["0", "8"]), Options::null());
    r.play();
    let end = Instant::now() + Duration::from_secs(20);
    let mut before = None;
    // Past the jump, the meters and the loudness follow the sound again.
    loop {
        r.run_for(Duration::from_millis(50));
        let at = audio_position(&r.core).unwrap_or(0.0);
        let shown = r.tap().displayed_pts().unwrap_or(0.0);
        if at < 6.0 {
            before = r.tap().loudness();
        }
        if at > 11.0 && (at - shown).abs() < 0.3 {
            break;
        }
        assert!(
            Instant::now() < end,
            "sound at {at}, meters at {shown}, {:?}",
            r.tap().stats()
        );
    }
    assert!(before.is_some(), "loudness before the jump");
    let peak = r.tap().model().channel(0).unwrap().bar_db;
    assert!(peak > -30.0, "peak {peak}");
}

#[test]
#[ignore = "long"]
fn tap_audio_off_shows_no_level() {
    let _g = serial();
    let mut r = Rig::open("multichannel_16.mov");
    r.play();
    r.run_for(Duration::from_secs(1));
    let pts = audio_position(&r.core).unwrap_or(0.0);
    r.tap().set_audio_on(false, pts);
    let pushed = r.tap().stats().pushed;
    r.run_for(Duration::from_millis(800));
    assert_eq!(
        r.tap().stats().pushed,
        pushed,
        "frames reached the model with audio off"
    );
    let pts = audio_position(&r.core).unwrap_or(0.0);
    r.tap().set_audio_on(true, pts);
    r.run_for(Duration::from_millis(800));
    assert!(r.tap().stats().pushed > pushed);
}

#[test]
#[ignore = "long"]
fn tap_no_audio_file() {
    let _g = serial();
    // h264_709.mp4 has picture only.
    let core = Core::create(&Options::null()).unwrap();
    core.load(&media("h264_709.mp4")).unwrap();
    core.wait_for(Duration::from_secs(10), |e| {
        matches!(e, Event::FileLoaded).then_some(())
    })
    .unwrap();
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    let tap = TapSession::start_for_core(&core).unwrap();
    assert!(tap.is_none(), "no audio means no tap");
    assert_eq!(settled(thread_count), threads, "a reader thread started");
    assert_eq!(settled(handle_count), handles, "a socket was opened");
    // Nothing was set in mpv.
    assert_eq!(core.property_string("lavfi-complex").as_deref(), Some(""));
    core.destroy().unwrap();
}

#[test]
#[ignore = "long"]
fn tap_close_frees_threads_and_sockets() {
    let _g = serial();
    let cycle = || {
        let mut r = Rig::open("mono16_one_silent.mxf");
        r.play();
        r.run_for(Duration::from_millis(300));
        let Rig { core, tap, .. } = r;
        drop(tap);
        core.destroy().unwrap();
    };
    // Warm up so process-wide helper threads (audio device, resolver) exist before the baseline.
    for _ in 0..3 {
        cycle();
    }
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    for _ in 0..10 {
        cycle();
    }
    // A leak adds at least one thread or descriptor per cycle, so 10 cycles show a rise of 10 or
    // more. Slack covers one helper thread that a busy runner starts late or ends late.
    const SLACK: usize = 2;
    let (t, h) = (settled(thread_count), settled(handle_count));
    if let (Some(t), Some(base)) = (t, threads) {
        assert!(
            t <= base + SLACK,
            "threads after 10 open and close cycles: {t} > {base} + {SLACK}"
        );
    }
    if let (Some(h), Some(base)) = (h, handles) {
        assert!(
            h <= base + SLACK,
            "handles after 10 open and close cycles: {h} > {base} + {SLACK}"
        );
    }
}

#[test]
#[ignore = "long"]
fn tap_queue_holds_the_lead() {
    let _g = serial();
    let mut r = Rig::open("mono16_one_silent.mxf");
    r.play();
    let mut max_queued = 0;
    let mut max_lead = 0.0f64;
    let mut samples = 0;
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end {
        // A UI that updates every 100 ms, the slowest that the app does while playing.
        r.step();
        max_queued = max_queued.max(r.tap().queued());
        if let (Some(a), Some(t)) = (audio_position(&r.core), r.tap().displayed_pts()) {
            max_lead = max_lead.max(a - t);
            samples += 1;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let s = r.tap().stats();
    // The graph runs ahead by about 0.6 s with a null output: about 30 frames, far below the
    // model's cap of 2048 and the reader's 1024.
    assert!(max_queued < 200, "queued {max_queued}");
    assert_eq!(s.levels.dropped, 0);
    assert!(max_lead < 0.3, "{max_lead}");
    // Without frames there is no lead and no queue to hold.
    assert!(s.pushed > 0 && samples > 0, "{samples} samples, {s:?}");
}

/// With a real audio device. It is muted, so the room stays quiet, and the device still runs.
#[test]
#[ignore = "long"]
#[cfg(target_os = "macos")]
fn tap_alignment_under_50ms() {
    let _g = serial();
    let mut r = Rig::open_with("multichannel_16.mov", Options::default());
    r.core.set_property("mute", "yes").unwrap();
    r.play();
    r.run_for(Duration::from_millis(1000));
    if audio_position(&r.core).is_none()
        || r.core
            .property_string("current-ao")
            .is_none_or(|a| a == "null")
    {
        skip("tap_alignment_under_50ms", "no audio device");
        return;
    }
    let mut worst = 0.0f64;
    let mut samples = 0;
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        // A UI that repaints at 60 Hz. One read of the position feeds the tap and the error, so a
        // stall of this thread between two reads (a loaded VM) is not counted as meter delay.
        while r.core.next_event(Duration::ZERO).is_some() {}
        let (now, a) = (r.now(), audio_position(&r.core));
        if let Some(t) = r.tap.as_mut() {
            t.update(now, a);
        }
        if let (Some(a), Some(d)) = (a, r.tap().displayed_pts()) {
            let err = a - d;
            assert!(err > -0.001, "a frame ahead of the sound: {err}");
            worst = worst.max(err);
            samples += 1;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    // A property read can wait on the mpv core thread, so a busy runner makes fewer than the 300
    // samples of an idle machine. Enough samples still cover many tap frames.
    eprintln!(
        "alignment: worst {:.1} ms over {samples} samples",
        worst * 1e3
    );
    if let Some(path) = std::env::var_os("ANYPLAY_METRICS_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        use std::io::Write;
        let line = format!(
            "tap alignment: worst {:.1} ms over {samples} samples\n",
            worst * 1e3
        );
        let _ = f.write_all(line.as_bytes());
    }
    assert!(samples >= 40, "only {samples} samples in 5 s");
    assert!(
        worst < 0.05,
        "displayed frame trails the sound by {worst} s"
    );
}

#[test]
#[ignore = "long"]
fn tap_restart_loudness_counts_from_reset() {
    let _g = serial();
    let mut r = Rig::open("surround_51.mov");
    r.play();
    r.run_for(Duration::from_secs(2));
    assert!(r.tap().loudness().is_some());
    let pts = audio_position(&r.core).unwrap_or(0.0);
    r.tap().restart_loudness(pts);
    let l = r.tap().loudness().expect("momentary goes on");
    assert!(
        integrated_reading(l.integrated_lufs).is_none() && l.true_peak_dbtp.is_infinite(),
        "old value survived the restart: {l:?}"
    );
    assert!(window_reading(l.momentary_lufs).is_some(), "{l:?}");
    r.run_for(Duration::from_secs(2));
    let l = r.tap().loudness().expect("counts again");
    assert!((f64::from(l.integrated_lufs) + 12.7).abs() < 0.5, "{l:?}");
}

#[test]
fn integrated_labels_differ() {
    assert!(anyplay_player::integrated_label(true).contains("open"));
    assert!(anyplay_player::integrated_label(false).contains("seek"));
}

/// ADR 0012: the LUT is a picture option, so the tap sees the same audio.
#[test]
#[ignore = "long"]
fn lut_does_not_change_the_meters() {
    let _g = serial();
    let path = std::env::temp_dir().join(format!("anyplay-meter-lut-{}.cube", std::process::id()));
    let mut cube = String::from("LUT_3D_SIZE 2\n");
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                cube += &format!("{} {} {}\n", 1 - r, 1 - g, 1 - b);
            }
        }
    }
    std::fs::write(&path, cube).unwrap();
    check_levels_with("multichannel_16.mov", 3, |core| {
        anyplay_player::lut::apply(core, Some(&path)).unwrap();
    });
    let _ = std::fs::remove_file(&path);
}

/// mpv applies `volume` after the tap's `lavfi-complex`, so the fader never moves a meter.
#[test]
#[ignore = "long"]
fn tap_levels_ignore_the_volume() {
    let _g = serial();
    check_levels_with("sine_m20_stereo.mov", 3, |core| {
        core.set_property("volume", "10").unwrap();
    });
}

/// A sender that starts again: the second part has the times of the first one again.
#[test]
#[ignore = "long"]
fn tap_recovers_when_the_timestamps_go_back() {
    let _g = serial();
    let mut r = Rig::open_path(&stream_with_a_jump(["20", "0"]), Options::null());
    r.play();
    let end = Instant::now() + Duration::from_secs(16);
    loop {
        r.run_for(Duration::from_millis(50));
        let at = audio_position(&r.core).unwrap_or(0.0);
        let shown = r.tap().displayed_pts().unwrap_or(0.0);
        if at < -16.0 && (at - shown).abs() < 0.3 {
            break;
        }
        assert!(
            Instant::now() < end,
            "sound at {at}, meters at {shown}, {:?}",
            r.tap().stats()
        );
    }
    let peak = r.tap().model().channel(0).unwrap().bar_db;
    assert!(peak > -30.0, "peak {peak}");
    // The loudness counts on: a value that stands still would survive a new start.
    let at = audio_position(&r.core).unwrap();
    r.tap().restart_loudness(at);
    r.run_for(Duration::from_millis(1000));
    let shown = r.tap().loudness().unwrap();
    assert!(shown.integrated_lufs.is_finite(), "{shown:?}");
}
