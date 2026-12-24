//! Integrated loudness and true peak for the IN to OUT range (SPEC 6.2).

use anyplay_meters::range::{Gated, RangeLoudness, Span};

const RANGE: Span = Span {
    start: 10.0,
    end: 20.0,
};

/// Plays from `from` to `to` in half-second steps, as the UI frames do.
fn walk(r: &mut RangeLoudness, range: Option<Span>, from: f64, to: f64) {
    let mut t = from;
    while t <= to {
        r.step(range, t);
        t += 0.5;
    }
}

fn raw(integrated: f32, peak: f32) -> Gated {
    Gated {
        integrated_lufs: Some(integrated),
        true_peak_dbtp: Some(peak),
    }
}

#[test]
fn integrated_counts_only_inside_the_range() {
    let mut r = RangeLoudness::default();
    // Before IN nothing counts, so the cells hold no value.
    r.step(Some(RANGE), 5.0);
    r.step(Some(RANGE), 9.95);
    assert_eq!(r.gate(raw(-30.0, -3.0)), Gated::NONE);

    // Play crosses IN: the graph restarts so the audio before IN is not in the value.
    let step = r.step(Some(RANGE), 10.1);
    assert!(step.clear && step.restart_graph);
    assert_eq!(r.gate(raw(-99.0, -99.0)), Gated::NONE);

    // Inside, the values pass through.
    r.step(Some(RANGE), 10.6);
    assert_eq!(r.gate(raw(-23.0, -2.0)), raw(-23.0, -2.0));
    assert_eq!(r.from(), Some(10.0));

    // Past OUT the cells hold the values of the full pass, whatever the graph reports.
    r.step(Some(RANGE), 11.2);
    assert_eq!(r.gate(raw(-22.0, -1.5)), raw(-22.0, -1.5));
    walk(&mut r, Some(RANGE), 11.5, 20.5);
    assert_eq!(r.gate(raw(-10.0, 3.0)), raw(-22.0, -1.5));
}

#[test]
fn integrated_clears_when_a_point_moves() {
    let mut r = RangeLoudness::default();
    walk(&mut r, Some(RANGE), 12.0, 15.0);
    assert_eq!(r.gate(raw(-23.0, -2.0)), raw(-23.0, -2.0));

    // A point moves: clear, and restart the graph because no seek did it.
    let moved = Span {
        start: 10.0,
        end: 30.0,
    };
    let step = r.step(Some(moved), 15.0);
    assert!(step.clear && step.restart_graph);
    assert_eq!(r.gate(raw(-23.0, -2.0)), Gated::NONE);
    assert_eq!(r.from(), Some(15.0));

    // The loop wraps from OUT to IN: clear at each pass. The seek restarted the graph already.
    walk(&mut r, Some(moved), 15.5, 29.5);
    assert_eq!(r.gate(raw(-21.0, -1.0)), raw(-21.0, -1.0));
    let step = r.step(Some(moved), 10.0);
    assert!(step.clear && !step.restart_graph);
    assert_eq!(r.gate(raw(-21.0, -1.0)), Gated::NONE);
    assert_eq!(r.from(), Some(10.0));
}

#[test]
fn without_a_range_everything_counts_from_the_last_seek() {
    let mut r = RangeLoudness::default();
    r.step(None, 0.0);
    r.step(None, 0.5);
    assert_eq!(r.gate(raw(-20.0, -1.0)), raw(-20.0, -1.0));
    assert_eq!(r.from(), Some(0.0));
    r.step(None, 50.0);
    assert_eq!(r.from(), Some(50.0));
    // Removing the range restarts the count at the playhead.
    r.step(Some(RANGE), 12.0);
    let step = r.step(None, 12.1);
    assert!(step.clear && step.restart_graph);
}

#[test]
fn a_short_loop_and_a_short_seek_clear_the_values() {
    let short = Span {
        start: 10.0,
        end: 12.0,
    };
    let mut r = RangeLoudness::default();
    walk(&mut r, Some(short), 10.0, 12.0);
    assert_eq!(r.gate(raw(-23.0, -2.0)), raw(-23.0, -2.0));
    assert!(r.step(Some(short), 10.0).clear, "a 2 s loop wraps");

    let mut r = RangeLoudness::default();
    walk(&mut r, Some(RANGE), 10.0, 12.0);
    assert!(r.step(Some(RANGE), 17.0).clear, "a 5 s seek inside");
    assert_eq!(r.from(), Some(17.0));
}

#[test]
fn a_small_step_back_of_the_clock_is_not_a_seek() {
    let mut r = RangeLoudness::default();
    walk(&mut r, Some(RANGE), 10.0, 12.0);
    assert!(!r.step(Some(RANGE), 11.98).clear);
    assert_eq!(r.gate(raw(-23.0, -2.0)), raw(-23.0, -2.0));
}

#[test]
fn before_in_the_values_of_the_last_pass_do_not_show() {
    let mut r = RangeLoudness::default();
    walk(&mut r, Some(RANGE), 10.0, 15.0);
    assert_eq!(r.gate(raw(-23.0, -2.0)), raw(-23.0, -2.0));
    r.step(Some(RANGE), 5.0);
    assert_eq!(r.gate(raw(-30.0, -3.0)), Gated::NONE);
    // A seek back inside clears, and restarts the graph itself.
    let step = r.step(Some(RANGE), 12.0);
    assert!(step.clear && !step.restart_graph);
}
