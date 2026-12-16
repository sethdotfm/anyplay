//! Still images from the `stills` gen-media set, drawn by the real mpv core into a software
//! target. A still opens paused on its one frame and stays there.

mod common;

use anyplay_player::{Event, SwFormat};
use common::*;
use std::time::{Duration, Instant};

/// Renders until the target holds a picture: a test pattern has more than one pixel value.
fn draws_a_frame(h: &mut sw::Harness, name: &str) {
    let mut buf = vec![0u8; h.w * h.h * 4];
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        while let Some(ev) = h.core.next_event(Duration::ZERO) {
            if let Event::LoadFailed { reason, .. } = ev {
                panic!("{name}: load failed: {reason}");
            }
        }
        if h.rc.update() {
            h.rc.render_sw(&mut buf, h.w, h.h, h.w * 4, SwFormat::Rgb0)
                .unwrap();
            let first = &buf[..4];
            if buf.chunks(4).any(|px| px != first) {
                return;
            }
        }
        assert!(Instant::now() < end, "{name}: no picture in 10 s");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn opens_and_draws(name: &str, codec: &str) {
    let _g = serial();
    let mut h = sw::Harness::open(name);
    assert_eq!((h.w, h.h), (320, 180), "{name}");
    assert_eq!(
        h.core
            .property_string("current-tracks/video/codec")
            .as_deref(),
        Some(codec),
        "{name}"
    );
    draws_a_frame(&mut h, name);
    // A still is paused on open and stays so. It has no audio track.
    assert_eq!(
        h.core.property_string("pause").as_deref(),
        Some("yes"),
        "{name}"
    );
    assert_eq!(
        h.core.property_string("current-tracks/audio/id"),
        None,
        "{name}"
    );
}

#[test]
#[ignore = "long"]
fn png_opens_and_draws_a_frame() {
    opens_and_draws("still.png", "png");
    opens_and_draws("still.jpg", "mjpeg");
    opens_and_draws("still.tif", "tiff");
}

#[test]
#[ignore = "long"]
fn apng_opens_and_draws_a_frame() {
    opens_and_draws("anim.apng", "apng");
}

#[test]
#[ignore = "long"]
fn still_close_frees_everything() {
    let _g = serial();
    // The first core starts one-time system threads that stay for good.
    drop(sw::Harness::open("still.png"));
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    for name in ["still.png", "still.jpg", "still.tif", "anim.apng"] {
        for _ in 0..10 {
            let mut h = sw::Harness::open(name);
            draws_a_frame(&mut h, name);
        }
    }
    assert_eq!(settled(thread_count), threads, "thread count");
    assert_eq!(settled(handle_count), handles, "handle count");
}
