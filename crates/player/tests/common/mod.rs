//! Shared helpers for the long tests: media paths, a process-wide lock, thread and handle counts.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, Instant};

/// Thread and handle counts cover the whole process, so tests take turns.
pub fn serial() -> MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn media(name: &str) -> PathBuf {
    let p = root().join("target/test-media").join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media`",
        p.display()
    );
    p
}

pub fn manifest() -> serde_json::Value {
    let p = root().join("target/test-media/manifest.json");
    serde_json::from_str(&std::fs::read_to_string(&p).expect("manifest.json: run gen-media"))
        .unwrap()
}

#[cfg(target_os = "macos")]
pub fn thread_count() -> Option<usize> {
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_threads(task: u32, list: *mut *mut u32, count: *mut u32) -> i32;
        fn vm_deallocate(task: u32, addr: usize, size: usize) -> i32;
    }
    unsafe {
        let mut list: *mut u32 = std::ptr::null_mut();
        let mut n: u32 = 0;
        if task_threads(mach_task_self_, &mut list, &mut n) != 0 {
            return None;
        }
        vm_deallocate(mach_task_self_, list as usize, n as usize * 4);
        Some(n as usize)
    }
}

#[cfg(target_os = "linux")]
pub fn thread_count() -> Option<usize> {
    Some(std::fs::read_dir("/proc/self/task").ok()?.count())
}

#[cfg(windows)]
pub fn thread_count() -> Option<usize> {
    None
}

#[cfg(unix)]
pub fn handle_count() -> Option<usize> {
    // One of the entries is the directory handle itself, the same every time.
    let dir = if cfg!(target_os = "macos") {
        "/dev/fd"
    } else {
        "/proc/self/fd"
    };
    Some(std::fs::read_dir(dir).ok()?.count())
}

#[cfg(windows)]
pub fn handle_count() -> Option<usize> {
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(h: isize, count: *mut u32) -> i32;
    }
    let mut n = 0u32;
    (unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) } != 0).then_some(n as usize)
}

/// True when this process holds an open descriptor for `path`.
#[cfg(target_os = "macos")]
pub fn has_open_descriptor(path: &Path) -> bool {
    let want = std::fs::canonicalize(path).unwrap();
    let mut buf = [0 as libc::c_char; libc::PATH_MAX as usize];
    (0..4096).any(|fd| unsafe {
        libc::fcntl(fd, libc::F_GETPATH, buf.as_mut_ptr()) == 0
            && Path::new(&*std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy()) == want
    })
}

#[cfg(not(target_os = "macos"))]
pub fn has_open_descriptor(_path: &Path) -> bool {
    false
}

/// Waits until `f` returns the same value on three samples in a row. Threads that just ended
/// need a moment to leave the count.
pub fn settled(mut f: impl FnMut() -> Option<usize>) -> Option<usize> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut last = f()?;
    let mut same = 0;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(40));
        let now = f()?;
        if now == last {
            same += 1;
            if same >= 3 {
                return Some(now);
            }
        } else {
            same = 0;
            last = now;
        }
    }
    Some(last)
}
