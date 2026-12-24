//! The NDI helper process through the fake helper: start, version, sources, timecode, close.

mod common;

use anyplay_ndi_client::helper::{HelperError, LiveClock};
use anyplay_ndi_client::protocol::{Bandwidth, Codec, Message, State};
use anyplay_ndi_client::shm::Ring;
use anyplay_probe::Timecode;
use common::{alive, serial, start_fake};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);

#[test]
fn fake_ndi_helper_lists_sources() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    assert!(h.runtime());
    assert_eq!(h.build(), "fake ndi 1.0");
    let names: Vec<String> = h
        .list_sources(WAIT)
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&"EDIT-MAC (Program)".to_owned()));
    let mut none = start_fake(&["--no-sources"], WAIT).unwrap();
    assert!(none.list_sources(WAIT).unwrap().is_empty());
}

#[test]
fn ndi_helper_without_the_runtime_says_so() {
    let _serial = serial();
    let h = start_fake(&["--no-runtime"], WAIT).unwrap();
    assert!(!h.runtime());
}

#[test]
fn ndi_helper_with_another_major_version_is_refused_with_a_reason() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    match start_fake(&["--major", "9"], WAIT) {
        Err(HelperError::Version(reason)) => assert!(reason.contains("protocol 9"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        anyplay_jobs::live_children(),
        before,
        "refused helper still runs"
    );
}

#[test]
fn ndi_helper_that_never_says_hello_times_out_and_is_killed() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let err = start_fake(&["--no-hello"], Duration::from_millis(300)).unwrap_err();
    assert!(matches!(err, HelperError::NoHello), "{err:?}");
    assert_eq!(anyplay_jobs::live_children(), before);
}

#[test]
fn ndi_helper_runs_through_anyplay_jobs_and_close_kills_it() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let h = start_fake(&[], WAIT).unwrap();
    assert_eq!(anyplay_jobs::live_children(), before + 1);
    let pid = h.pid();
    assert!(alive(pid));
    drop(h);
    assert_eq!(anyplay_jobs::live_children(), before);
    assert!(!alive(pid), "helper {pid} outlived close");
}

#[test]
fn ndi_open_reports_the_format_full_and_hx() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    let (_, format) = h
        .open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT)
        .unwrap();
    assert_eq!(
        (format.codec, format.bandwidth),
        (Codec::Full, Bandwidth::Highest)
    );
    assert_eq!(
        (format.width, format.height, format.fps()),
        (1920, 1080, 25.0)
    );
    let mut hx = start_fake(&["--hx"], WAIT).unwrap();
    let (_, format) = hx
        .open("EDIT-MAC (Program)", Bandwidth::Lowest, WAIT)
        .unwrap();
    assert_eq!(
        (format.codec, format.bandwidth),
        (Codec::Hx, Bandwidth::Lowest)
    );
}

#[derive(Default)]
struct Clock(Vec<Timecode>);

impl LiveClock for Clock {
    fn set_source_timecode(&mut self, tc: Timecode) {
        self.0.push(tc);
    }
}

#[test]
fn ndi_timecode_feeds_the_live_clock() {
    let _serial = serial();
    let mut h = start_fake(&["--timecode"], WAIT).unwrap();
    h.open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT)
        .unwrap();
    let mut clock = Clock::default();
    h.pump(&mut clock, WAIT, |c| c.0.len() >= 2);
    // A short wait for the third value, which must not reach the clock.
    h.pump(&mut clock, Duration::from_millis(200), |c| c.0.len() >= 3);
    let frames: Vec<(u32, u32)> = clock.0.iter().map(|t| (t.hours, t.frames)).collect();
    assert_eq!(
        frames,
        [(10, 0), (10, 1)],
        "the no-timecode value is skipped"
    );
}

#[test]
fn ndi_timecode_follows_a_change_of_the_source_rate() {
    let _serial = serial();
    let mut h = start_fake(&["--format-change", "--sources-on-open"], WAIT).unwrap();
    h.open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT)
        .unwrap();
    let mut clock = Clock::default();
    h.pump(&mut clock, WAIT, |c| c.0.len() >= 2);
    let frames: Vec<u32> = clock.0.iter().map(|t| t.frames).collect();
    assert_eq!(frames, [12, 25], "the same half second at 25 and at 50 fps");
    // The fake does not answer this request, so the list can only come from the queue.
    assert_eq!(h.list_sources(WAIT).unwrap().len(), 3);
}

#[test]
fn a_format_change_during_another_wait_reaches_the_pump() {
    let _serial = serial();
    let mut h = start_fake(&["--change-before-sources"], WAIT).unwrap();
    h.open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT)
        .unwrap();
    assert_eq!(h.list_sources(WAIT).unwrap().len(), 3);
    let mut clock = Clock::default();
    h.pump(&mut clock, WAIT, |c| !c.0.is_empty());
    assert_eq!(h.format().unwrap().fps(), 50.0);
    assert_eq!(clock.0[0].frames, 25);
    // The answer of the next open is newer than what waited before it.
    let list = h.list_sources(WAIT);
    assert!(list.is_ok(), "{list:?}");
    let (_, format) = h
        .open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT)
        .unwrap();
    h.pump(&mut Clock::default(), Duration::from_millis(50), |_| false);
    assert_eq!(h.format(), Some(format));
}

#[test]
fn an_ndi_helper_error_ends_the_wait_with_its_reason() {
    let _serial = serial();
    let mut h = start_fake(&["--error"], WAIT).unwrap();
    match h.open("STUDIO-PC (Camera 1)", Bandwidth::Highest, WAIT) {
        Err(HelperError::Helper(reason)) => assert_eq!(reason, "The NDI source did not open."),
        other => panic!("{other:?}"),
    }
}

#[test]
fn damaged_and_unknown_ndi_lines_do_not_end_the_wait() {
    let _serial = serial();
    let mut h = start_fake(&["--noise"], WAIT).unwrap();
    assert_eq!(h.list_sources(WAIT).unwrap().len(), 3);
}

#[test]
fn ndi_status_does_not_grow_the_queue_and_is_kept() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    h.request_open("LIVE-PC (Offline)", Bandwidth::Highest)
        .unwrap();
    let message = h.next_message(WAIT).unwrap().unwrap();
    assert!(matches!(message, Message::Status { .. }), "{message:?}");
    assert_eq!(h.state(), State::NoSignal);
    assert_eq!(h.next_message(Duration::from_millis(50)).unwrap(), None);
}

#[test]
fn an_ndi_source_that_is_not_there_says_so() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    match h.open(
        "LIVE-PC (Offline)",
        Bandwidth::Highest,
        Duration::from_secs(1),
    ) {
        Err(HelperError::Helper(reason)) => {
            assert_eq!(reason, "The NDI source is not on the network.")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn ndi_pictures_arrive_and_a_format_change_names_new_memory() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    let (shm, format) = h
        .open("LIVE-PC (Resize)", Bandwidth::Highest, WAIT)
        .unwrap();
    let mut ring = Ring::open(&shm).unwrap();
    assert_eq!(
        ring.picture_bytes(),
        (format.width * format.height * 4) as usize
    );
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    let mut next = None;
    let mut slots = 0;
    let deadline = std::time::Instant::now() + WAIT;
    while next.is_none() && std::time::Instant::now() < deadline {
        h.next_message(Duration::from_millis(100)).unwrap();
        while let Some(slot) = ring.read(&mut picture, &mut audio) {
            assert_eq!((picture[0], picture[2], slot.samples), (10, 200, 1920));
            slots += 1;
        }
        next = h.take_shm();
    }
    assert!(slots > 10, "{slots}");
    let ring = Ring::open(&next.expect("a format with new memory")).unwrap();
    assert_eq!(ring.picture_bytes(), 96 * 54 * 4);
}

#[test]
fn close_leaves_no_ndi_helper_and_no_shared_memory() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let mut h = start_fake(&[], WAIT).unwrap();
    let (shm, _) = h.open("LIVE-PC (Bars)", Bandwidth::Highest, WAIT).unwrap();
    drop(h);
    assert_eq!(anyplay_jobs::live_children(), before);
    assert!(Ring::open(&shm).is_err(), "the helper exited by itself");
}
