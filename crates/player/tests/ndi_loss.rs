//! Loss and return of an NDI source, and a helper that crashes or hangs, with the fake helper
//! of `crates/ndi`. No libmpv: nothing reads the stream here, so these run in the fast group on
//! macOS and on Windows. `crates/app/tests/ndi_player.rs` has the picture side.

mod common;

use anyplay_player::ndi::{HelperLimits, NdiInput, Signal, Status};
use common::{handle_count, serial, settled, thread_count};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn fake() -> PathBuf {
    let name = format!("fake_ndi_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name}; run through cargo test --workspace"))
}

fn start(source: &str) -> NdiInput {
    NdiInput::start(&fake(), &format!("LIVE-PC {source}"), true)
}

/// Short limits, so that a hang shows in seconds. The fake answers at once.
fn start_impatient(source: &str) -> NdiInput {
    let limits = HelperLimits {
        ask: Duration::from_millis(500),
        hung: Duration::from_secs(2),
        pause: Duration::from_millis(200),
        // More than the second that the fake works, less than that second and the wait of a hang.
        steady: Duration::from_millis(2500),
    };
    NdiInput::start_with(&fake(), &format!("LIVE-PC {source}"), true, limits)
}

fn until(input: &NdiInput, seconds: u64, what: &str, done: impl Fn(&Status) -> bool) -> Status {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        let s = input.status();
        if done(&s) {
            return s;
        }
        assert!(Instant::now() < end, "{what}: {s:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Dropping the input ends the thread and the helper in a short time.
fn close(input: NdiInput) {
    let started = Instant::now();
    drop(input);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(2), "close took {took:?}");
    assert_eq!(anyplay_jobs::live_children(), 0);
}

const RUNNING: fn(&Status) -> bool = |s| s.signal == Signal::Running;
const LOST: fn(&Status) -> bool = |s| s.signal == Signal::NoSignal;

#[test]
fn an_ndi_source_that_returns_goes_on_in_the_same_input() {
    let _serial = serial();
    let i = start("(Loss)");
    until(&i, 5, "a picture", RUNNING);
    let lost = until(&i, 5, "no signal", LOST);
    let s = until(&i, 5, "pictures again", |s| {
        s.signal == Signal::Running && s.pictures > lost.pictures + 5
    });
    assert!(!s.changed && s.error.is_none(), "{s:?}");
    close(i);
}

#[test]
fn an_ndi_source_that_returns_with_another_size_or_rate_asks_for_a_new_input() {
    let _serial = serial();
    let i = start("(Return)");
    until(&i, 5, "no signal", LOST);
    let s = until(&i, 5, "the change", |s| s.changed);
    assert!(s.error.is_none(), "{s:?}");
    // The helper of the old input is gone before anyone drops the input.
    let end = Instant::now() + Duration::from_secs(5);
    while anyplay_jobs::live_children() > 0 {
        assert!(Instant::now() < end, "the old helper still runs");
        std::thread::sleep(Duration::from_millis(5));
    }
    close(i);
}

#[test]
fn an_ndi_source_that_restarts_under_the_same_name_takes_the_new_timecode() {
    let _serial = serial();
    let i = start("(Restart)");
    let s = until(&i, 8, "pictures of the new run", |s| s.pictures > 40);
    assert!(!s.changed && s.error.is_none(), "{s:?}");
    // The first run starts at 10:00:00 and the second one at midnight.
    let tod = i.timecode_at(39.0 / 25.0).expect("a timecode");
    assert!((0.0..2.0).contains(&tod), "{tod}");
    close(i);
}

#[test]
fn an_ndi_area_that_is_gone_at_once_waits_for_the_next_one() {
    let _serial = serial();
    let i = start("(Swap)");
    let s = until(&i, 5, "a picture", |s| s.pictures > 3 || s.error.is_some());
    assert!(s.error.is_none() && !s.changed, "{s:?}");
    close(i);
}

#[test]
fn ndi_pictures_that_come_too_fast_are_counted_as_skipped() {
    let _serial = serial();
    let i = start("(Overrun)");
    let s = until(&i, 8, "pictures after the burst", |s| s.pictures > 40);
    // 12 at once in 4 slots. A read can come in the middle of them.
    assert!(s.skipped >= 4, "{s:?}");
    assert!(!s.changed && s.error.is_none(), "{s:?}");
    close(i);
}

#[test]
fn an_ndi_helper_that_crashes_once_is_started_again() {
    let _serial = serial();
    let tag = format!("crash-{}", std::process::id());
    let marker = std::env::temp_dir().join(format!("anyplay-fake-ndi-{tag}"));
    let _ = std::fs::remove_file(&marker);
    let i = start(&format!("(Once {tag})"));
    let lost = until(&i, 5, "no signal", LOST);
    assert!(lost.pictures > 0);
    let s = until(&i, 10, "pictures again", |s| {
        s.pictures > lost.pictures + 40 && s.signal == Signal::Running
    });
    assert!(!s.changed && s.error.is_none(), "{s:?}");
    let _ = std::fs::remove_file(&marker);
    close(i);
}

#[test]
fn an_ndi_helper_that_crashes_each_time_ends_with_a_reason() {
    let _serial = serial();
    let i = start_impatient("(Crash)");
    let s = until(&i, 25, "the reason", |s| s.error.is_some());
    let reason = s.error.unwrap();
    assert!(reason.starts_with("The NDI plugin stopped"), "{reason}");
    assert_eq!(s.signal, Signal::NoSignal);
    assert_eq!(anyplay_jobs::live_children(), 0);
    close(i);
}

#[test]
fn an_ndi_helper_that_hangs_is_replaced() {
    let _serial = serial();
    // Side by side, because each one waits for the limit.
    let inputs = ["(Hang)", "(Stuck)", "(Offline hang)"].map(start_impatient);
    let mut lost = [false; 3];
    let end = Instant::now() + Duration::from_secs(20);
    while inputs.iter().any(|i| i.status().helpers < 2) {
        assert!(
            Instant::now() < end,
            "{:?}",
            inputs.each_ref().map(NdiInput::status)
        );
        for (i, lost) in inputs.iter().zip(&mut lost) {
            let s = i.status();
            *lost |= s.helpers == 1 && s.signal == Signal::NoSignal;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(lost, [true; 3], "no signal before the next helper starts");
    inputs.into_iter().for_each(drop);
    assert_eq!(anyplay_jobs::live_children(), 0);
}

#[test]
fn an_ndi_helper_that_hangs_each_time_ends_with_a_reason() {
    let _serial = serial();
    let inputs = ["(Hang)", "(Stuck)", "(Offline hang)"].map(start_impatient);
    for i in &inputs {
        let s = until(i, 30, "the reason", |s| s.error.is_some());
        assert_eq!(s.error.as_deref(), Some("The NDI plugin does not answer."));
        assert_eq!((s.signal, s.helpers), (Signal::NoSignal, 3));
    }
    inputs.into_iter().for_each(drop);
    assert_eq!(anyplay_jobs::live_children(), 0);
}

#[test]
fn an_ndi_helper_that_worked_long_enough_is_always_started_again() {
    let _serial = serial();
    let limits = HelperLimits {
        pause: Duration::from_millis(50),
        steady: Duration::from_millis(300),
        ..HelperLimits::default()
    };
    let i = NdiInput::start_with(&fake(), "LIVE-PC (Crash)", true, limits);
    let s = until(&i, 25, "a helper after three stops", |s| {
        s.helpers > 3 || s.error.is_some()
    });
    assert!(s.error.is_none(), "{s:?}");
    close(i);
}

#[test]
fn an_ndi_source_that_is_away_keeps_its_helper() {
    let _serial = serial();
    let i = start_impatient("(Offline)");
    until(&i, 8, "no signal", LOST);
    // Longer than the time after which a silent helper counts as hung.
    std::thread::sleep(Duration::from_secs(3));
    let s = i.status();
    assert!(s.error.is_none(), "{s:?}");
    assert_eq!((s.signal, i.status().helpers), (Signal::NoSignal, 1));
    close(i);
}

#[test]
fn ndi_inputs_in_a_row_leave_no_thread_and_no_handle() {
    let _serial = serial();
    let turn = |source: &str| {
        let i = start(source);
        until(&i, 5, "a picture", RUNNING);
        if source == "(Loss)" {
            until(&i, 5, "no signal", LOST);
        }
        close(i);
    };
    turn("(Bars)");
    let before = (settled(thread_count), settled(handle_count));
    for _ in 0..2 {
        turn("(Bars)");
        turn("(Loss)");
        turn("(Resize)");
    }
    let after = (settled(thread_count), settled(handle_count));
    // Windows has no thread count here; its handle count has each thread and each mapping.
    if let (Some(a), Some(b)) = (before.0, after.0) {
        assert!(b <= a, "threads: {a} then {b}");
    }
    let (a, b) = (before.1.unwrap(), after.1.unwrap());
    assert!(b < a + 3, "handles: {a} then {b}");
}
