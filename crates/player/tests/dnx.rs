//! DNxHD and DNxHR clips from the generated media, played by the real mpv core.

mod common;

use anyplay_player::{Event, FaultTracker, read_video_info};
use common::*;
use std::time::{Duration, Instant};

const DNX_CLIPS: [&str; 3] = ["dnxhd_1080.mov", "dnxhr_hq_uhd.mxf", "dnxhd.avi"];

/// Opens `name`, waits for the first frame, then plays until 1 s of media has passed.
fn play_one_second(name: &str) -> FaultTracker {
    let mut h = sw::Harness::open(name);
    let mut tracker = FaultTracker::default();
    let pump = |h: &mut sw::Harness, tracker: &mut FaultTracker| {
        h.service();
        while let Some(ev) = h.core.next_event(Duration::ZERO) {
            tracker.observe(&ev);
            if let Event::LoadFailed { reason, .. } = &ev {
                panic!("{name}: load failed: {reason}");
            }
        }
    };

    // Without the dnxhd decoder mpv loads the file but never makes a frame.
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        pump(&mut h, &mut tracker);
        if read_video_info(&h.core).is_some() {
            break;
        }
        assert!(Instant::now() < end, "{name}: no first frame in 10 s");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        h.core
            .property_string("current-tracks/video/codec")
            .as_deref(),
        Some("dnxhd"),
        "{name}"
    );

    h.core.set_property("pause", "no").unwrap();
    // UHD frames go through the software renderer here, so allow far more than real time.
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        pump(&mut h, &mut tracker);
        let pos = h.core.property_f64("time-pos").unwrap_or(0.0);
        if pos >= 1.0 {
            break;
        }
        assert!(Instant::now() < end, "{name}: stuck at {pos} s");
        std::thread::sleep(Duration::from_millis(5));
    }
    // A decode error can trail the frame it belongs to.
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        pump(&mut h, &mut tracker);
        std::thread::sleep(Duration::from_millis(10));
    }
    tracker
}

#[test]
#[ignore = "long"]
fn plays_dnx_clips() {
    let _g = serial();
    for name in DNX_CLIPS {
        let tracker = play_one_second(name);
        assert_eq!(tracker, FaultTracker::default(), "{name}");
    }
}
