//! Live mode shows every time from one clock: the sidebar, the CLIP time and the loudness start.

mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::{alarm_sidebar, loudness};
use anyplay_ui::testing;
use common::*;

/// 14:32:05 as seconds of the day.
const T: f64 = 14.0 * 3600.0 + 32.0 * 60.0 + 5.0;

fn live_with(occurrences: Vec<Occurrence>) -> ViewModel {
    let mut vm = testing::live();
    // A time since open that is far from the time of day, as in the operator's screenshot.
    vm.transport.position = 12.0;
    vm.transport.timecode = "00:00:12:29".into();
    vm.transport.frame_rate = Some(30.0);
    vm.occurrences = occurrences;
    vm
}

fn occurrence(kind: EventKind, start: f64, end: Option<f64>) -> Occurrence {
    Occurrence {
        kind,
        channels: vec![1],
        count: 1,
        first_start: start,
        first_end: end,
        peak_db: None,
        frames: None,
    }
}

#[test]
fn sidebar_from_and_to_use_the_live_clock() {
    let vm = live_with(vec![
        occurrence(EventKind::Clip, T, Some(T + 4.0)),
        occurrence(EventKind::TruePeak, T + 8.0, None),
    ]);
    let clip = alarm_sidebar::occurrence_entry(&vm, &vm.occurrences[0]);
    assert_eq!(clip.time.as_deref(), Some("14:32:05"));
    assert_eq!(clip.to.as_deref(), Some("TO 14:32:09"));
    // A time that was made from the position of the same run is on the same clock.
    let peak = alarm_sidebar::occurrence_entry(&vm, &vm.occurrences[1]);
    assert_eq!(peak.time.as_deref(), Some("FROM 14:32:13"));
    // No entry reads as time since open.
    for e in [&clip, &peak] {
        assert!(!e.time.as_deref().unwrap().contains("00:00:"), "{e:?}");
    }
}

#[test]
fn sidebar_fault_time_uses_the_live_clock() {
    let mut vm = live_with(vec![]);
    vm.faults = vec![Fault::at(FaultKind::TruePeak, T)];
    let entries = alarm_sidebar::entries(&vm);
    assert_eq!(entries[0].time.as_deref(), Some("14:32:05"));
}

#[test]
fn the_clock_wraps_at_midnight() {
    let vm = live_with(vec![occurrence(EventKind::Clip, 86_400.0 + 61.0, None)]);
    let e = alarm_sidebar::occurrence_entry(&vm, &vm.occurrences[0]);
    assert_eq!(e.time.as_deref(), Some("FROM 00:01:01"));
}

#[test]
fn loudness_from_uses_the_live_clock() {
    let mut vm = live_with(vec![]);
    vm.loudness.counted_from = Some(T);
    let mut h = harness(vm, [1440.0, 900.0], |r| r.loudness, loudness::show);
    h.run();
    let all = texts(&h);
    assert!(
        all.contains(&"INTEGRATED  \u{2009}  FROM 14:32:05".to_string()),
        "{all:?}"
    );
}
