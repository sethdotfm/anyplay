//! Backward play rates for `cargo xtask bench`. A binary of their own, so the heavy UHD decodes
//! here never run in the same process just before the timed scrub of `transport.rs`.

mod common;
mod rig;

use anyplay_player::transport::BackwardMode;
use common::*;
use rig::*;

/// A 1x backward play of `secs` as the app does it and in each mode alone, reported for the
/// bench. Returns the rate of the app's, in pictures a second, and where its playhead stopped,
/// in seconds.
fn backward_rate(label: &str, file: &str, gop_s: f64, from: f64, secs: f64) -> (f64, f64) {
    let mut auto = (0.0, from);
    for mode in [BackwardMode::Auto, BackwardMode::Seeks, BackwardMode::Mpv] {
        let mut r = Rig::open(file);
        r.t.set_gop(Some(gop_s));
        r.t.set_backward_mode(mode);
        let (draws, reversed) = r.rewind(from, 1, secs);
        let used = match mode {
            BackwardMode::Auto if r.ring.used => "Seeks, then the picture ring",
            BackwardMode::Auto | BackwardMode::Seeks => "Seeks",
            BackwardMode::Mpv if reversed => "Mpv",
            BackwardMode::Mpv => "Seeks (GOP over the reversal cap)",
        };
        let rate = draws.0.len() as f64 / secs;
        report(&format!(
            "backward rate {label} {mode:?} 1x: {} pictures in {secs} s ({rate:.1}/s), worst gap {:.0} ms, ran as {used}",
            draws.0.len(),
            draws.worst_gap_ms()
        ));
        if mode == BackwardMode::Auto {
            let at = r.t.position(r.h.core.property_f64("time-pos"));
            let at = at.expect("a position");
            auto = (rate, at);
        }
    }
    auto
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
