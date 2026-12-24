//! Transport against real mpv and the generated media. Frames come from the software renderer
//! and the number burned into the picture, so no window is needed.

mod common;
mod rig;

use anyplay_player::transport::BackwardMode;
use anyplay_player::{Core, Event, Options, ScrubMode, Shuttle, Transport};
use common::*;
use rig::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "long"]
fn seek_is_frame_exact() {
    let _g = serial();
    for file in ["h264_709.mp4", "prores422hq.mov"] {
        let mut r = Rig::open(file);
        assert_eq!(r.t.frame_duration(), Some(0.04), "{file}");
        // The time of frame 100, then times inside frames: the frame that holds the time shows.
        for (time, frame) in [
            (4.0, 100),
            (0.0, 0),
            (1.48, 37),
            (1.499, 37),
            (1.52, 38),
            (4.959, 123),
            (4.96, 124),
            (100.0, 124),
        ] {
            assert_eq!(r.seek_and_settle(time), frame, "{file} seek {time}");
            assert_eq!(
                r.frame_estimate(),
                Some(i64::from(frame)),
                "{file} seek {time}"
            );
        }
    }
}

#[test]
#[ignore = "long"]
fn frame_step_forward_and_back() {
    let _g = serial();
    for file in ["h264_709.mp4", "prores422hq.mov"] {
        let mut r = Rig::open(file);
        assert_eq!(r.seek_and_settle(4.0), 100);
        let now = r.now();
        r.t.step_forward(&r.h.core, now).unwrap();
        r.run_for(Duration::from_millis(200));
        assert_eq!(r.h.settled_frame(), 101, "{file} +1");
        r.t.step_back(&r.h.core, now).unwrap();
        r.run_for(Duration::from_millis(200));
        assert_eq!(r.h.settled_frame(), 100, "{file} -1");
        r.t.step_back(&r.h.core, now).unwrap();
        r.run_for(Duration::from_millis(200));
        assert_eq!(r.h.settled_frame(), 99, "{file} -2");
        assert_eq!(r.h.core.property_bool("pause"), Some(true));
    }
}

#[test]
#[ignore = "long"]
fn go_to_end_shows_last_frame() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    let now = r.now();
    r.t.go_to_end(&r.h.core, now).unwrap();
    r.run_for(Duration::from_millis(400));
    assert_eq!(r.h.settled_frame(), 124);
    // Stopped on the last frame, and the file is still open.
    assert_eq!(r.h.core.property_bool("pause"), Some(true));
    assert!(r.h.core.property_string("path").is_some());
    assert_eq!(r.h.core.property_bool("idle-active"), Some(false));
    assert_eq!(r.t.shuttle(), Shuttle::Stopped);
    // Nothing closes it later.
    r.run_for(Duration::from_millis(600));
    assert!(r.h.core.property_string("path").is_some());
    assert_eq!(r.h.settled_frame(), 124);

    let now = r.now();
    r.t.go_to_start(&r.h.core, now).unwrap();
    r.run_for(Duration::from_millis(300));
    assert_eq!(r.h.settled_frame(), 0);
}

#[test]
#[ignore = "long"]
fn forward_play_to_the_end_stops_on_the_last_frame() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    let now = r.now();
    r.t.seek(&r.h.core, 4.2, now).unwrap();
    r.run_for(Duration::from_millis(250));
    for _ in 0..4 {
        let now = r.now();
        r.t.press_l(&r.h.core, now).unwrap();
    }
    assert_eq!(r.t.shuttle(), Shuttle::Forward(8));
    r.run_for(Duration::from_millis(1500));
    assert_eq!(r.t.shuttle(), Shuttle::Stopped, "eof ends the shuttle");
    assert_eq!(r.h.core.property_f64("speed"), Some(1.0));
    assert_eq!(r.h.core.property_bool("mute"), Some(false));
    assert_eq!(r.h.settled_frame(), 124);
}

#[test]
#[ignore = "long"]
fn shuttle_forward_speeds() {
    let _g = serial();
    let mut r = Rig::open("multichannel_16.mov");
    let mut seen = Vec::new();
    for _ in 0..5 {
        let now = r.now();
        r.t.press_l(&r.h.core, now).unwrap();
        seen.push((
            r.h.core.property_f64("speed").unwrap(),
            r.h.core.property_bool("mute").unwrap(),
            r.t.audio_on(),
            r.h.core.property_bool("pause").unwrap(),
        ));
    }
    let want = [
        (1.0, false, true),
        (2.0, false, true),
        (4.0, true, false),
        (8.0, true, false),
        (8.0, true, false),
    ];
    for (got, w) in seen.iter().zip(want) {
        assert_eq!((got.0, got.1, got.2), w);
        assert!(!got.3, "playing");
    }
}

#[test]
#[ignore = "long"]
fn shuttle_backward_moves_back() {
    let _g = serial();
    let mut r = Rig::open("gop_30.mp4");
    r.seek_and_settle(5.0);
    r.run_for(Duration::from_millis(200));
    let start = r.h.core.property_f64("time-pos").unwrap();
    assert!((start - 5.0).abs() < 0.1, "start {start}");

    let now = r.now();
    r.t.press_j(&r.h.core, now).unwrap();
    assert_eq!(r.t.shuttle(), Shuttle::Backward(1));
    r.run_for(Duration::from_millis(1000));
    let pos = r.h.core.property_f64("time-pos").unwrap();
    assert!(
        (3.7..=4.3).contains(&pos),
        "after 1 s backward from 5 s: {pos}"
    );
    assert_eq!(r.h.core.property_bool("mute"), Some(true), "audio off");
    assert!(!r.t.audio_on());
    // It paused itself: the picture moves by seeks, not by playing.
    assert_eq!(r.h.core.property_bool("pause"), Some(true));
    // The seeks were coalesced: far fewer than one per 8 ms tick.
    assert!(r.t.seeks_sent() < 40, "seeks {}", r.t.seeks_sent());

    // Faster backward reaches the start and stops there.
    let now = r.now();
    r.t.press_j(&r.h.core, now).unwrap();
    r.t.press_j(&r.h.core, now).unwrap();
    r.t.press_j(&r.h.core, now).unwrap();
    assert_eq!(r.t.shuttle(), Shuttle::Backward(8));
    r.run_for(Duration::from_millis(1000));
    assert_eq!(r.t.shuttle(), Shuttle::Stopped);
    r.run_for(Duration::from_millis(300));
    assert_eq!(r.frame_estimate(), Some(0));
}

#[test]
#[ignore = "long"]
fn stop_cancels_shuttle() {
    let _g = serial();
    let mut r = Rig::open("multichannel_16.mov");
    for presses in 1..=4 {
        for forward in [true, false] {
            for _ in 0..presses {
                let now = r.now();
                if forward {
                    r.t.press_l(&r.h.core, now).unwrap();
                } else {
                    r.t.press_j(&r.h.core, now).unwrap();
                }
            }
            r.run_for(Duration::from_millis(60));
            let now = r.now();
            r.t.stop(&r.h.core, now).unwrap();
            assert_eq!(r.t.shuttle(), Shuttle::Stopped);
            assert_eq!(r.h.core.property_f64("speed"), Some(1.0));
            assert_eq!(r.h.core.property_bool("pause"), Some(true));
            assert_eq!(r.h.core.property_bool("mute"), Some(false));
            // Stopped means the playhead stays put.
            // The audio device drains a little after the pause.
            r.run_for(Duration::from_millis(250));
            let a = r.h.core.property_f64("time-pos").unwrap();
            r.run_for(Duration::from_millis(150));
            let b = r.h.core.property_f64("time-pos").unwrap();
            assert!(
                (a - b).abs() < 0.001,
                "playhead moved after stop: {a} -> {b}"
            );
        }
    }
}

#[test]
#[ignore = "long"]
fn scrub_follows_pointer() {
    let _g = serial();
    let mut r = Rig::open("gop_30.mp4");
    let sent_before = r.t.seeks_sent();
    // 100 requests in 100 ms across the file, ending at 7.0 s (frame 175).
    let start = Instant::now();
    for i in 0..100 {
        let target = if i == 99 { 7.0 } else { f64::from(i) * 0.09 };
        let now = r.now();
        r.t.seek(&r.h.core, target, now).unwrap();
        r.pump();
        let due = start + Duration::from_millis(i as u64 + 1);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
    r.run_for(Duration::from_millis(800));
    let sent = r.t.seeks_sent() - sent_before;
    assert!(sent <= 8, "{sent} seeks for 100 requests");
    assert_eq!(r.frame_estimate(), Some(175));
}

#[test]
#[ignore = "long"]
fn play_toggle_plays_and_stops_with_audio() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    core.load(&media("multichannel_16.mov")).unwrap();
    core.wait_for(Duration::from_secs(10), |e| {
        matches!(e, Event::FileLoaded).then_some(())
    })
    .unwrap();
    let mut t = Transport::new();
    t.file_loaded(&core);
    t.toggle(&core, 0.0).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(core.property_bool("pause"), Some(false));
    assert!(core.property_f64("time-pos").unwrap() > 0.2);
    t.toggle(&core, 0.5).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    let a = core.property_f64("time-pos").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(core.property_f64("time-pos"), Some(a));
}

impl Rig {
    /// The play position sampled every 8 ms for `d`.
    fn positions_for(&mut self, d: Duration) -> Vec<f64> {
        let end = Instant::now() + d;
        let mut out = Vec::new();
        while Instant::now() < end {
            self.pump();
            out.extend(self.h.core.property_f64("time-pos"));
            std::thread::sleep(Duration::from_millis(8));
        }
        out
    }
}

#[test]
#[ignore = "long"]
fn play_loops_from_out_to_in() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    r.t.set_loop(&r.h.core, Some((1.0, 2.0))).unwrap();
    // From before IN, a play starts at IN, then wraps at OUT: 3.5 s of play is three passes.
    let now = r.now();
    r.t.play(&r.h.core, now).unwrap();
    let seen = r.positions_for(Duration::from_millis(3500));
    // The seek to IN lands within a few samples. Before that the old position shows.
    let landed = seen
        .iter()
        .position(|p| *p >= 0.99)
        .expect("never reached IN");
    assert!(landed < 40, "the seek to IN took {landed} samples");
    assert!(seen[landed..].iter().all(|p| *p >= 0.99), "{seen:?}");
    let max = seen.iter().copied().fold(0.0, f64::max);
    assert!(max < 2.15, "never plays past OUT: {max}");
    let wraps = seen.windows(2).filter(|w| w[1] < w[0] - 0.5).count();
    assert!(wraps >= 2, "{wraps} wraps in {seen:?}");
    assert_eq!(r.t.shuttle(), Shuttle::Forward(1));

    // With the loop off the same play runs through OUT.
    let now = r.now();
    r.t.stop(&r.h.core, now).unwrap();
    r.t.set_loop(&r.h.core, None).unwrap();
    r.seek_and_settle(1.0);
    let now = r.now();
    r.t.play(&r.h.core, now).unwrap();
    let seen = r.positions_for(Duration::from_millis(1600));
    let max = seen.iter().copied().fold(0.0, f64::max);
    assert!(max > 2.3, "plays through OUT: {max}");
    assert!(seen.windows(2).all(|w| w[1] >= w[0] - 0.05), "no wrap");
}

#[test]
#[ignore = "long"]
fn loop_with_no_range_loops_the_whole_file() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    let d = r.h.core.property_f64("duration").expect("duration");
    r.t.set_loop(&r.h.core, Some((0.0, d))).unwrap();
    r.seek_and_settle((d - 1.0).max(0.0));
    let now = r.now();
    r.t.play(&r.h.core, now).unwrap();
    let seen = r.positions_for(Duration::from_millis(2500));
    let wraps = seen.windows(2).filter(|w| w[1] < w[0] - 0.5).count();
    assert!(wraps >= 1, "no wrap at the end of the file: {seen:?}");
}

/// Budget of SPEC 11: the slowest step of a 4K scrub, in ms.
const SCRUB_4K_STEP_MS: f64 = 200.0;

#[test]
#[ignore = "long"]
fn scrub_4k_worst_step_within_budget() {
    let _g = serial();
    let mut r = Rig::open("prores_uhd.mov");
    let d = r.h.core.property_f64("duration").expect("duration");
    let mut worst = 0.0f64;
    for i in 0..200 {
        let target = d * (i as f64 + 0.5) / 200.0;
        let start = Instant::now();
        let now = r.now();
        r.t.scrub(&r.h.core, target, now).unwrap();
        // A step ends when mpv reports the new frame. A step that never ends counts in full.
        let mut done = false;
        while !done && start.elapsed() < Duration::from_secs(2) {
            r.h.service();
            while let Some(ev) = r.h.core.next_event(Duration::ZERO) {
                done |= matches!(ev, Event::PlaybackRestart);
                let now = r.now();
                r.t.on_event(&r.h.core, &ev, now).unwrap();
            }
            let now = r.now();
            r.t.tick(&r.h.core, now).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        worst = worst.max(start.elapsed().as_secs_f64() * 1000.0);
    }
    report(&format!(
        "scrub 4k step: worst {worst:.1} ms over 200 steps"
    ));
    assert!(
        worst <= SCRUB_4K_STEP_MS,
        "worst step {worst:.1} ms, budget {SCRUB_4K_STEP_MS} ms"
    );
}

/// Seconds of a measured drag. Long enough to count, short enough for CI.
const DRAG_SECS: f64 = 2.0;

#[test]
#[ignore = "long"]
fn scrub_updates_the_picture_during_the_drag() {
    let _g = serial();
    // Pictures a second, worst gap in ms, release in ms (`None`: an exact seek over 250 UHD frames
    // has no budget, the figure is only reported). Loose enough for a loaded CI runner: the cut
    // of a seek in flight, which these cases showed as no picture at all, fails every one.
    for (file, size, min_rate, max_gap, max_release) in [
        (
            "scrub_hd_gop250.mp4",
            "1920x1080",
            3.0,
            1500.0,
            Some(2500.0),
        ),
        ("scrub_uhd_gop250.mp4", "3840x2160", 0.75, 2500.0, None),
    ] {
        long_gop(file, size, 20);
        for mode in [ScrubMode::Speed, ScrubMode::Quality] {
            let mut r = Rig::open(file);
            r.t.set_scrub_mode(mode);
            let (draws, landed) = r.drag(DRAG_SECS);
            let rate = draws.0.len() as f64 / DRAG_SECS;
            report(&format!(
                "scrub drag {file} {mode:?}: {} pictures in {DRAG_SECS} s ({rate:.1}/s), worst gap {:.0} ms, release to exact picture {landed:.0} ms",
                draws.0.len(),
                draws.worst_gap_ms()
            ));
            assert!(rate >= min_rate, "{file} {mode:?}: {rate:.1} pictures/s");
            assert!(
                draws.worst_gap_ms() <= max_gap,
                "{file} {mode:?}: worst gap {:.0} ms",
                draws.worst_gap_ms()
            );
            if let Some(max) = max_release {
                assert!(landed <= max, "{file} {mode:?}: release {landed:.0} ms");
            }
        }
    }
}

/// `ANYPLAY_BACKWARD_MODE=mpv` measures mpv's reverse play in place of the seek chain.
fn backward_mode_from_env() -> BackwardMode {
    match std::env::var("ANYPLAY_BACKWARD_MODE").as_deref() {
        Ok("mpv") => BackwardMode::Mpv,
        Ok("seeks") => BackwardMode::Seeks,
        _ => BackwardMode::Auto,
    }
}

#[test]
#[ignore = "long"]
fn backward_play_frame_interval_is_even() {
    let _g = serial();
    let mut r = Rig::open("gop_30.mp4");
    // As in the app, so a short GOP that trips the ring is judged here.
    r.keep_pictures(24);
    r.t.set_gop(Some(1.2));
    r.t.set_backward_mode(backward_mode_from_env());
    for speed in [1u32, 2, 4] {
        let (draws, _) = r.rewind(9.0, speed, 2.0);
        let rate = draws.0.len() as f64 / 2.0;
        report(&format!(
            "backward play {speed}x: {} pictures in 2 s ({rate:.1}/s), worst gap {:.0} ms, spread {:.2}",
            draws.0.len(),
            draws.worst_gap_ms(),
            draws.gap_spread()
        ));
        assert!(
            rate >= MIN_BACK_PICTURES_PER_S,
            "{speed}x backward: {rate:.1} pictures/s"
        );
        // New pictures alone do not show that the play goes backward.
        let at = r.h.core.property_f64("time-pos").expect("time-pos");
        assert!(at < 8.5, "{speed}x backward: from 9 s to {at:.3} s only");
        assert!(
            draws.worst_gap_ms() <= MAX_BACK_GAP_MS,
            "{speed}x backward: worst gap {:.0} ms",
            draws.worst_gap_ms()
        );
        assert!(
            draws.gap_spread() <= MAX_BACK_SPREAD,
            "{speed}x backward: spread {:.2}",
            draws.gap_spread()
        );
    }
}

// Budgets of SPEC 11 for the backward play of a 30-frame GOP.
const MIN_BACK_PICTURES_PER_S: f64 = 10.0;
const MAX_BACK_GAP_MS: f64 = 500.0;
const MAX_BACK_SPREAD: f64 = 1.2;

/// At 25 fps with the first frame at 0.02 s, 2.045 s is inside the frame that starts at 2.02 s.
#[test]
#[ignore = "long"]
fn a_click_shows_the_frame_under_it_off_the_grid() {
    let _g = serial();
    let file = std::env::temp_dir().join(format!("anyplay-off-grid-{}.mp4", std::process::id()));
    let made = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
    .arg("testsrc2=size=640x360:rate=25:duration=4")
    .args(["-f", "lavfi", "-i", "anullsrc=r=48000:d=4"])
    .args(["-vf", "settb=1/1000,setpts=PTS+0.02/TB"])
    .args(["-enc_time_base", "1/1000", "-fps_mode", "passthrough"])
    .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
    .arg(&file)
    .status()
    .expect("ffmpeg");
    assert!(made.success());
    let mut r = Rig::open(file.to_str().unwrap());
    r.t.set_first_frame(0.02);
    let mut picture = |click: Option<f64>, raw: &str| {
        // Away first, so the picture of the seek before cannot stand in for this one.
        for click in [Some(3.0), click] {
            match click {
                Some(at) => {
                    let now = r.now();
                    r.t.seek(&r.h.core, at, now).unwrap();
                    let end = Instant::now() + Duration::from_secs(10);
                    while r.t.seeking() && Instant::now() < end {
                        r.pump();
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
                None => {
                    r.h.core.command(&["seek", raw, "absolute+exact"]).unwrap();
                    let end = Instant::now() + Duration::from_secs(10);
                    while Instant::now() < end {
                        r.h.service();
                        match r.h.core.next_event(Duration::from_millis(5)) {
                            Some(Event::PlaybackRestart) => break,
                            _ => continue,
                        }
                    }
                }
            }
            r.h.settled_frame();
        }
        r.h.pixels().to_vec()
    };
    let (this, next) = (picture(None, "2.015"), picture(None, "2.055"));
    assert!(this != next, "two frames that differ");
    for (click, want, other) in [(2.045, &this, &next), (2.065, &next, &this)] {
        let shown = picture(Some(click), "");
        assert!(shown != **other, "a click at {click} s shows the neighbor");
        assert!(shown == **want, "a click at {click} s shows another frame");
    }
    drop(r);
    let _ = std::fs::remove_file(&file);
}

/// Matroska keeps times in whole ms, so the time of a picture can be before the start of its
/// frame on the grid of the rate.
#[test]
#[ignore = "long"]
fn a_seek_to_the_time_of_a_picture_in_an_mkv_shows_it_again() {
    let _g = serial();
    let file = std::env::temp_dir().join(format!("anyplay-ms-times-{}.mkv", std::process::id()));
    let made = std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
    .arg("testsrc2=size=320x180:rate=30000/1001:duration=3")
    .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
    .arg(&file)
    .status()
    .expect("ffmpeg");
    assert!(made.success());
    let mut r = Rig::open(file.to_str().unwrap());
    let mut land = |t: f64| {
        let now = r.now();
        r.t.seek(&r.h.core, t, now).unwrap();
        r.run_for(Duration::from_millis(150));
        // On a busy machine the seek can outlast any fixed wait.
        let end = Instant::now() + Duration::from_secs(10);
        while r.t.seeking() && Instant::now() < end {
            r.run_for(Duration::from_millis(20));
        }
        assert!(!r.t.seeking(), "the seek to {t} s did not land in 10 s");
        r.h.settled_frame();
        r.h.core.property_f64("time-pos").unwrap()
    };
    let mut wrong = Vec::new();
    for n in (1..40).map(f64::from) {
        let shown = land((n + 0.5) * 1001.0 / 30000.0);
        // Away first, so the picture that stays cannot stand in for a seek.
        land(2.5);
        let again = land(shown);
        if again != shown {
            wrong.push((shown, again));
        }
    }
    assert!(wrong.is_empty(), "(shown, after the seek): {wrong:?}");
    drop(r);
    let _ = std::fs::remove_file(&file);
}
