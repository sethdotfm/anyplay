mod common;

use anyplay_decklink_client::helper::{Helper, HelperError, LiveClock};
use anyplay_decklink_client::protocol::*;
use anyplay_probe::Timecode;
use common::*;
use std::time::Duration;

#[test]
fn fake_helper_lists_devices() {
    let _serial = serial();
    let mut h = start_fake(&[], Duration::from_secs(5)).unwrap();
    assert!(h.driver());
    assert_eq!(h.build(), "fake 1.0");
    assert_eq!(h.version().major, PROTOCOL_VERSION.major);
    let devices = h.list_devices(Duration::from_secs(5)).unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Fake DeckLink");
    assert_eq!(devices[0].audio_channels, 16);
    assert_eq!(devices[0].modes.len(), 4);
}

#[test]
fn helper_with_another_major_version_is_refused_with_a_reason() {
    let _serial = serial();
    let err = start_fake(&["--major", "2"], Duration::from_secs(5)).unwrap_err();
    match err {
        HelperError::Version(reason) => assert!(reason.contains('2'), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn helper_that_never_says_hello_times_out_and_is_killed() {
    let _serial = serial();
    let err = start_fake(&["--no-hello"], Duration::from_millis(300)).unwrap_err();
    assert!(matches!(err, HelperError::NoHello), "{err:?}");
    assert_eq!(anyplay_jobs::live_children(), 0);
}

#[test]
fn missing_program_is_a_plain_error() {
    let _serial = serial();
    let err = Helper::start(
        std::path::Path::new("/no/such/anyplay-decklink"),
        &[],
        Duration::from_secs(1),
    )
    .unwrap_err();
    assert!(matches!(err, HelperError::Spawn(_)), "{err:?}");
}

#[test]
fn helper_runs_through_anyplay_jobs_and_close_kills_it() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let h = start_fake(&[], Duration::from_secs(5)).unwrap();
    assert_eq!(anyplay_jobs::live_children(), before + 1);
    let pid = h.pid();
    assert!(alive(pid));
    drop(h);
    assert_eq!(anyplay_jobs::live_children(), before);
    assert!(!alive(pid), "helper {pid} outlived close");
}

#[test]
fn a_helper_that_dies_is_reported_not_hung_on() {
    let _serial = serial();
    let mut h = start_fake(&[], Duration::from_secs(5)).unwrap();
    h.send(&Message::Bye).unwrap();
    let err = h.list_devices(Duration::from_secs(2)).unwrap_err();
    assert!(
        matches!(err, HelperError::Closed | HelperError::Io(_)),
        "{err:?}"
    );
}

#[test]
fn every_helper_error_is_a_sentence_for_the_operator() {
    let io = || std::io::Error::other("access denied");
    let texts = [
        HelperError::Spawn(io()),
        HelperError::NoHello,
        HelperError::Closed,
        HelperError::Timeout,
        HelperError::Io(io()),
    ]
    .map(|e| e.to_string());
    for t in &texts {
        assert!(t.starts_with("The plugin "), "{t:?}");
    }
    assert!(texts[0].contains("access denied") && texts[4].contains("access denied"));
    assert_eq!(
        HelperError::Version("a reason".into()).to_string(),
        "a reason"
    );
    assert_eq!(
        HelperError::Helper("a reason".into()).to_string(),
        "a reason"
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
fn rp188_timecode_feeds_the_live_clock() {
    let _serial = serial();
    let mut h = start_fake(&["--timecode"], Duration::from_secs(5)).unwrap();
    h.send(&Message::OpenInput {
        device: "fake0".into(),
        mode: "HD1080p2997".into(),
        audio_channels: 8,
    })
    .unwrap();
    h.send(&Message::Start).unwrap();
    let mut clock = Clock::default();
    h.pump(&mut clock, Duration::from_secs(2), |c: &Clock| {
        c.0.len() >= 3
    });
    let sent = [0, 1, 2].map(|frames| Timecode {
        hours: 1,
        minutes: 2,
        seconds: 3,
        frames,
        drop_frame: true,
    });
    assert_eq!(clock.0, sent);
}

#[test]
fn helper_without_the_driver_says_so() {
    let _serial = serial();
    let h = start_fake(&["--no-driver"], Duration::from_secs(5)).unwrap();
    assert!(!h.driver());
}

#[test]
fn a_helper_error_ends_the_wait_with_its_reason() {
    let _serial = serial();
    let mut h = start_fake(&["--error"], Duration::from_secs(5)).unwrap();
    match h.list_devices(Duration::from_secs(5)).unwrap_err() {
        HelperError::Helper(reason) => assert_eq!(reason, "Desktop Video is not installed."),
        other => panic!("{other:?}"),
    }
}

#[test]
fn damaged_and_unknown_lines_do_not_end_the_wait() {
    let _serial = serial();
    let mut h = start_fake(&["--noise"], Duration::from_secs(5)).unwrap();
    assert_eq!(h.list_devices(Duration::from_secs(5)).unwrap().len(), 1);
}

#[test]
fn an_answer_that_arrives_during_the_pump_is_kept() {
    let _serial = serial();
    let mut h = start_fake(
        &["--devices-on-start", "--timecode"],
        Duration::from_secs(5),
    )
    .unwrap();
    h.send(&Message::Start).unwrap();
    let mut clock = Clock::default();
    h.pump(&mut clock, Duration::from_secs(5), |c: &Clock| {
        !c.0.is_empty()
    });
    assert_eq!(clock.0.len(), 1, "the pump stops when it is done");
    // The fake does not answer this request, so the list can only come from the queue.
    assert_eq!(h.list_devices(Duration::from_secs(5)).unwrap().len(), 1);
}

#[test]
fn a_timecode_during_another_wait_reaches_the_pump() {
    let _serial = serial();
    let mut h = start_fake(&["--timecode-before-devices"], Duration::from_secs(5)).unwrap();
    h.list_devices(Duration::from_secs(5)).unwrap();
    let mut clock = Clock::default();
    h.pump(&mut clock, Duration::from_secs(2), |c: &Clock| {
        !c.0.is_empty()
    });
    assert_eq!(clock.0.len(), 1, "the timecode is lost");
    assert_eq!(clock.0[0].frames, 4);
}

#[test]
fn the_helper_gets_a_hello_and_its_last_log_line_is_kept() {
    let _serial = serial();
    let h = start_fake(&[], Duration::from_secs(5)).unwrap();
    let want = format!("hello from Some(\"anyplay {}\")", env!("CARGO_PKG_VERSION"));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while h.last_log() != want && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(h.last_log(), want);
}

#[test]
fn a_log_line_that_is_not_utf8_does_not_end_the_log() {
    let _serial = serial();
    let h = start_fake(&["--ansi-log"], Duration::from_secs(5)).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while h.last_log() != "last" && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(h.last_log(), "last");
}
