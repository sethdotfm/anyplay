//! The NDI helper process through the fake helper: start, version, sources, timecode, close.

mod common;

use anyplay_ndi_client::helper::{HelperError, LiveClock};
use anyplay_ndi_client::protocol::{Bandwidth, Codec};
use anyplay_probe::Timecode;
use common::{alive, serial, start_fake};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);

#[test]
fn fake_ndi_helper_lists_sources() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    assert!(h.runtime());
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
