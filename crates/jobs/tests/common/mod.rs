#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub fn helper_path() -> PathBuf {
    // The test binary's directory depends on the cargo layout version, so search upward
    // for the profile directory that holds the example.
    let name = format!("jobs_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name} above {exe:?}; run through cargo test"))
}

pub fn helper(args: &[&str]) -> Command {
    let mut cmd = Command::new(helper_path());
    cmd.args(args);
    cmd
}

/// A zombie of this process counts as alive, so "gone" also proves that the guard reaped its child.
#[cfg(unix)]
pub fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the pid exists.
    let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
    (r == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH))
        && !is_orphan_zombie(pid)
}

/// A killed grandchild that waits for init to reap it. Init in a container can take seconds.
#[cfg(target_os = "linux")]
fn is_orphan_zombie(pid: u32) -> bool {
    // "pid (comm) state ppid ...", and comm can hold spaces and parentheses.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let mut fields = stat
        .rsplit_once(')')
        .map_or("", |(_, rest)| rest)
        .split_whitespace();
    fields.next() == Some("Z") && fields.next() != Some(&std::process::id().to_string())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn is_orphan_zombie(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked, used once and closed.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let waiting = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        waiting
    }
}

/// Time until `pid` is gone, or `None` if it outlives `limit`.
pub fn gone_within(pid: u32, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    loop {
        if !alive(pid) {
            return Some(start.elapsed());
        }
        if start.elapsed() > limit {
            return None;
        }
        sleep(Duration::from_millis(5));
    }
}

pub fn field(lines: &[String], key: &str) -> u32 {
    lines
        .iter()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_else(|| panic!("no {key} in {lines:?}"))
        .parse()
        .unwrap()
}
