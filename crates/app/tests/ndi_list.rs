//! The NDI source list of the CAMERA panel with the fake helper of `crates/ndi`: a helper that
//! crashes or hangs. No network and no libmpv.

use anyplay_app::ndi::Discovery;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The count of child processes is global, so the tests take turns.
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn fake() -> PathBuf {
    let name = format!("fake_ndi_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name}; run through cargo test --workspace"))
}

/// A folder with a copy of the fake under a name that sets its fault.
struct Copy(PathBuf);

impl Copy {
    fn new(fault: &str) -> Copy {
        let dir = std::env::temp_dir().join(format!("anyplay-ndi-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{fault}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(fake(), &path).unwrap();
        Copy(path)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_dir(self.0.parent().unwrap());
    }
}

fn until(seconds: u64, what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn start(program: &Path) -> Discovery {
    Discovery::start(program, || {})
}

fn finish(list: Discovery) {
    let started = Instant::now();
    list.finish();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(anyplay_jobs::live_children(), 0);
}

#[test]
fn the_ndi_list_comes_back_after_the_helper_crashed() {
    let _serial = serial();
    let tag = format!("list-{}", std::process::id());
    let marker = std::env::temp_dir().join(format!("anyplay-fake-ndi-{tag}"));
    let _ = std::fs::remove_file(&marker);
    let copy = Copy::new(&format!("list-crash-{tag}"));
    let list = start(&copy.0);
    until(10, "a list", || list.take().is_some_and(|s| s.len() == 3));
    assert!(marker.exists(), "the first helper did not crash");
    let _ = std::fs::remove_file(&marker);
    finish(list);
}

#[test]
fn the_ndi_list_ends_at_once_with_a_helper_that_hangs() {
    let _serial = serial();
    let copy = Copy::new("list-hang");
    let list = start(&copy.0);
    until(5, "a helper", || anyplay_jobs::live_children() == 1);
    std::thread::sleep(Duration::from_millis(300));
    finish(list);
    // Closing the panel does not wait, and the helper still goes soon.
    let list = start(&copy.0);
    until(5, "a helper", || anyplay_jobs::live_children() == 1);
    let started = Instant::now();
    drop(list);
    assert!(started.elapsed() < Duration::from_millis(100));
    until(3, "the end of the helper", || {
        anyplay_jobs::live_children() == 0
    });
}

#[test]
fn the_ndi_list_gives_up_after_three_crashes() {
    let _serial = serial();
    let tag = format!("down-{}", std::process::id());
    let marker = std::env::temp_dir().join(format!("anyplay-fake-ndi-{tag}"));
    let _ = std::fs::remove_file(&marker);
    let copy = Copy::new(&format!("list-down-{tag}"));
    let list = start(&copy.0);
    until(25, "the end of the list", || list.ended());
    let starts = std::fs::read(&marker).unwrap().len();
    let _ = std::fs::remove_file(&marker);
    assert_eq!(starts, 3);
    assert!(list.take().is_none());
    finish(list);
}
