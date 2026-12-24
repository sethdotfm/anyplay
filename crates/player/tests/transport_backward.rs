//! Backward play rates for `cargo xtask bench`. A binary of their own, so the heavy UHD decodes
//! here never run in the same process just before the timed scrub of `transport.rs`.

mod common;
mod rig;

use anyplay_player::transport::BackwardMode;
use common::*;
use rig::*;
use std::time::{Duration, Instant};

/// A 1x backward play of `secs` in each mode, reported for the bench. Returns the rate of the
/// mode the app runs, in pictures a second, and where its playhead stopped, in seconds.
fn backward_rate(label: &str, file: &str, gop_s: f64, from: f64, secs: f64) -> (f64, f64) {
    let mut app = (0.0, from);
    for mode in [BackwardMode::Auto, BackwardMode::Seeks, BackwardMode::Mpv] {
        let mut r = Rig::open(file);
        r.keep_pictures(24);
        r.t.set_gop(Some(gop_s));
        r.t.set_backward_mode(mode);
        let (draws, reversed) = r.rewind(from, 1, secs);
        let kept = r.ring.as_ref().is_some_and(|k| !k.screen.is_empty());
        let used = match (reversed, kept) {
            (true, _) => "Mpv",
            (_, true) => "Ring",
            _ => "Seeks",
        };
        let rate = draws.0.len() as f64 / secs;
        report(&format!(
            "backward rate {label} {mode:?} 1x: {} pictures in {secs} s ({rate:.1}/s), worst gap {:.0} ms, ran as {used}",
            draws.0.len(),
            draws.worst_gap_ms()
        ));
        if mode == BackwardMode::Auto {
            let at = r.h.core.property_f64("time-pos").expect("time-pos");
            app = (rate, at);
        }
    }
    app
}

/// Bench: the budget (the file rate) is gated by `cargo xtask bench`. Here only a stuck chase fails.
#[test]
#[ignore = "long"]
fn backward_play_rate_all_intra() {
    let _g = serial();
    let (rate, at) = backward_rate("all-intra UHD", "prores_uhd.mov", 1.0 / 24.0, 1.9, 1.5);
    assert!(rate >= 1.0, "all-intra UHD backward: {rate:.1} pictures/s");
    // A chase that hangs still shows its first frame or two.
    assert!(at < 1.8, "all-intra UHD backward: from 1.9 s to {at:.3} s");
}

/// Bench: 24 pictures a second on HD is gated by `cargo xtask bench`; UHD is recorded.
#[test]
#[ignore = "long"]
fn backward_play_rate_long_gop() {
    let _g = serial();
    for (label, file, size) in [
        ("long GOP HD", "scrub_hd_gop250.mp4", "1920x1080"),
        ("long GOP UHD", "scrub_uhd_gop250.mp4", "3840x2160"),
    ] {
        long_gop(file, size, 20);
        // From 15 s back to 13 s: a keyframe at 10 s, so each exact seek decodes up to 5 s.
        let (rate, _) = backward_rate(label, file, 10.0, 15.0, 2.0);
        assert!(rate > 0.0, "{label} backward: no picture in 2 s");
    }
}

/// The ring's pictures are the file's: each one equals an exact seek to its time, in reverse file
/// order with no frame left out.
#[test]
#[ignore = "long"]
fn ring_pictures_match_exact_seeks() {
    let _g = serial();
    let file = long_gop("scrub_hd_gop250.mp4", "1920x1080", 20);
    let mut r = Rig::open(&file);
    r.keep_pictures(16);
    r.t.set_gop(Some(10.0));
    r.seek_and_settle(10.5);
    r.run_for(Duration::from_secs(1));
    let now = r.now();
    r.t.press_j(&r.h.core, now).unwrap();
    assert!(r.t.ring_play());
    // Down across the keyframe at 10 s.
    let mut seen: Vec<(f64, Vec<u8>)> = Vec::new();
    let end = Instant::now() + Duration::from_secs(20);
    while r.t.ring_position().is_some_and(|p| p > 9.6) && Instant::now() < end {
        if r.pump_drew() {
            let at = r.t.ring_position().unwrap();
            seen.push((at, r.ring.as_ref().unwrap().screen.clone()));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let now = r.now();
    r.t.stop(&r.h.core, now).unwrap();
    r.run_for(Duration::from_secs(1));
    let frames: Vec<i64> = seen.iter().map(|s| (s.0 * 25.0).round() as i64).collect();
    assert!(frames.len() > 15, "{frames:?}");
    let want: Vec<i64> = (0..frames.len() as i64).map(|i| frames[0] - i).collect();
    assert_eq!(frames, want);
    let landed = *frames.last().unwrap();
    assert_eq!(
        r.frame_estimate(),
        Some(landed),
        "stop lands on the frame shown"
    );
    let mut refs = std::collections::BTreeMap::new();
    for f in frames[frames.len() - 1] - 2..=frames[0] + 2 {
        refs.insert(f, exact_picture(&mut r, f as f64 / 25.0));
    }
    // Each wrong one with the frames that its picture does match.
    let wrong: Vec<(i64, Vec<i64>)> = seen
        .iter()
        .zip(&frames)
        .filter(|((_, p), f)| refs[f] != *p)
        .map(|((_, p), &f)| {
            let is = refs.iter().filter(|(_, q)| *q == p).map(|(&g, _)| g);
            (f, is.collect())
        })
        .collect();
    assert!(wrong.is_empty(), "frames with another picture: {wrong:?}");
}

/// The picture of an exact seek to `at`, taken only once mpv has finished the seek: a long GOP
/// outlasts any fixed wait.
fn exact_picture(r: &mut Rig, at: f64) -> Vec<u8> {
    let now = r.now();
    r.t.seek(&r.h.core, at, now).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let mut calm = Instant::now();
    while calm.elapsed() < Duration::from_millis(100) {
        assert!(Instant::now() < end, "the seek to {at} did not finish");
        let drew = r.pump_drew();
        let there =
            r.h.core
                .property_f64("time-pos")
                .is_some_and(|p| (p - at).abs() < 0.02);
        let busy = r.h.core.property_string("seeking").as_deref() != Some("no");
        if drew || r.t.seeking() || busy || !there {
            calm = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    r.h.pixels().to_vec()
}

/// An all-intra file runs on mpv's reverse play at 1x and on seeks above it, and a stop stays on
/// the picture that an exact seek gives.
#[test]
#[ignore = "long"]
fn all_intra_reverse_stops_on_the_exact_frame() {
    let _g = serial();
    for speed in [1u32, 2, 4] {
        let mut r = Rig::open("prores_uhd.mov");
        r.keep_pictures(24);
        r.seek_and_settle(1.9);
        r.run_for(Duration::from_millis(500));
        let now = r.now();
        for _ in 0..speed.ilog2() + 1 {
            r.t.press_j(&r.h.core, now).unwrap();
        }
        let mpv = r.t.mpv_reverse();
        let mut pictures = 0;
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < 1.0 / f64::from(speed) {
            pictures += u32::from(r.pump_drew());
            std::thread::sleep(Duration::from_millis(4));
        }
        let now = r.now();
        r.t.stop(&r.h.core, now).unwrap();
        r.run_for(Duration::from_secs(1));
        let at = r.h.core.property_f64("time-pos").unwrap();
        let stopped = r.h.pixels().to_vec();
        r.seek_and_settle(0.0);
        r.seek_and_settle(at);
        let exact = r.h.pixels() == stopped.as_slice();
        println!("{speed}x: mpv={mpv} pictures={pictures} stopped at {at:.3} exact={exact}");
        assert_eq!(mpv, speed == 1, "{speed}x");
        // Only the stop is the point here: a slow runner shows few pictures above 1x.
        assert!(pictures > 0 && exact, "{speed}x");
    }
}
