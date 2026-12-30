//! A helper that crashes or hangs, with the fake helper: nothing of it stays. These run on
//! Windows too, where CI is the only proof of the helper start and of the shared memory reader.

mod common;

use anyplay_ndi_client::helper::{Helper, HelperError};
use anyplay_ndi_client::protocol::{Bandwidth, Message, Shm};
use anyplay_ndi_client::shm::Ring;
use common::{alive, fake_path, serial, start_fake};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);

/// Opens `source` and maps its memory, with at least one picture read.
fn open(source: &str) -> (Helper, Ring, Shm) {
    let mut h = start_fake(&[], WAIT).unwrap();
    let name = format!("LIVE-PC {source}");
    let (shm, _) = h.open(&name, Bandwidth::Highest, WAIT).unwrap();
    let mut ring = Ring::open(&shm).unwrap();
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    let end = Instant::now() + WAIT;
    while ring.read(&mut picture, &mut audio).is_none() {
        assert!(Instant::now() < end, "no picture");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((picture[0], picture[2]), (10, 200));
    (h, ring, shm)
}

/// The end of the pipe, or `None` when the helper is silent for `quiet`.
fn end_of(h: &mut Helper, quiet: Duration) -> Option<HelperError> {
    loop {
        match h.next_message(quiet) {
            Ok(Some(_)) => {}
            Ok(None) => return None,
            Err(e) => return Some(e),
        }
    }
}

#[test]
fn a_crashed_ndi_helper_closes_the_pipe_and_leaves_nothing() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let (mut h, ring, shm) = open("(Crash)");
    let pid = h.pid();
    assert!(matches!(end_of(&mut h, WAIT), Some(HelperError::Closed)));
    // The mapping of this side outlives the helper, so a read never faults.
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    let mut ring = ring;
    while ring.read(&mut picture, &mut audio).is_some() {}
    drop(h);
    drop(ring);
    assert!(Ring::open(&shm).is_err(), "shared memory left behind");
    assert_eq!(anyplay_jobs::live_children(), before);
    assert!(!alive(pid));
}

#[test]
fn a_hung_ndi_helper_is_killed_and_leaves_nothing() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let (mut h, ring, shm) = open("(Hang)");
    let pid = h.pid();
    assert!(end_of(&mut h, Duration::from_millis(500)).is_none());
    assert!(alive(pid));
    let started = Instant::now();
    drop(h);
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(ring);
    assert!(Ring::open(&shm).is_err(), "shared memory left behind");
    assert_eq!(anyplay_jobs::live_children(), before);
    assert!(!alive(pid), "helper {pid} outlived close");
}

#[test]
fn a_new_area_of_a_crashed_ndi_helper_is_removed_too() {
    let _serial = serial();
    let mut h = start_fake(&[], WAIT).unwrap();
    let (first, _) = h
        .open("LIVE-PC (Resize)", Bandwidth::Highest, WAIT)
        .unwrap();
    let second = loop {
        match h.next_message(WAIT).unwrap() {
            Some(Message::Format { shm: Some(shm), .. }) => break shm,
            Some(_) => {}
            None => panic!("no change"),
        }
    };
    // As a crash does: no `bye`, no clean end.
    kill(h.pid());
    assert!(end_of(&mut h, WAIT).is_some());
    drop(h);
    for shm in [first, second] {
        assert!(Ring::open(&shm).is_err(), "{shm:?}");
    }
}

#[cfg(unix)]
fn kill(pid: u32) {
    let ok = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    assert!(ok.unwrap().success());
}

#[cfg(windows)]
fn kill(pid: u32) {
    let ok = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .status();
    assert!(ok.unwrap().success());
}

#[test]
fn a_close_does_not_wait_for_an_ndi_helper_that_says_no_hello() {
    let _serial = serial();
    let before = anyplay_jobs::live_children();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let got = Helper::start_until(&fake_path(), &["--no-hello"], 3 * WAIT, move || {
        stop.load(Ordering::Relaxed)
    });
    assert!(got.is_err());
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(anyplay_jobs::live_children(), before);
    closer.join().unwrap();
}

/// Open files, sockets and mappings of this process. On Windows this counts kernel handles, so
/// a file mapping that is not closed shows here.
#[cfg(unix)]
fn handles() -> usize {
    let dir = if cfg!(target_os = "macos") {
        "/dev/fd"
    } else {
        "/proc/self/fd"
    };
    std::fs::read_dir(dir).unwrap().count()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn handles() -> usize {
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(h: isize, count: *mut u32) -> i32;
    }
    let mut n = 0u32;
    // SAFETY: the handle is the pseudo handle of this process and `n` outlives the call.
    assert!(unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) } != 0);
    n as usize
}

#[test]
fn ndi_opens_in_a_row_leave_no_handle_and_no_child() {
    let _serial = serial();
    let children = anyplay_jobs::live_children();
    // The first run loads what stays for the life of the process.
    drop(open("(Bars)"));
    let before = handles();
    const TURNS: usize = 12;
    for i in 0..TURNS {
        let (h, ring, shm) = open("(Bars)");
        if i % 2 == 0 {
            kill(h.pid());
        }
        drop((h, ring));
        assert!(Ring::open(&shm).is_err(), "shared memory left behind");
    }
    assert_eq!(anyplay_jobs::live_children(), children);
    // Other test threads and the system can hold a few. A leak of one for each turn is more.
    let after = handles();
    assert!(after < before + TURNS / 2, "{before} then {after}");
}

#[test]
fn the_ndi_shared_memory_of_a_helper_is_a_name_of_this_session() {
    let _serial = serial();
    let (_h, _ring, shm) = open("(Bars)");
    // The forms that the real helper uses, so the reader is tested with them.
    let start = if cfg!(windows) { "Local\\" } else { "/" };
    assert!(shm.name.starts_with(start), "{}", shm.name);
    let long = Shm {
        size: shm.size + (1 << 20),
        ..shm
    };
    assert!(Ring::open(&long).is_err(), "longer than the area");
}
