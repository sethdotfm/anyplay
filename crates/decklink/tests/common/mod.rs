#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

pub fn fake_path() -> PathBuf {
    let name = format!("fake_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name} above {exe:?}; run through cargo test"))
}

pub fn start_fake(
    flags: &[&str],
    timeout: std::time::Duration,
) -> Result<anyplay_decklink_client::helper::Helper, anyplay_decklink_client::helper::HelperError> {
    anyplay_decklink_client::helper::Helper::start(&fake_path(), flags, timeout)
}

#[cfg(unix)]
pub fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}")])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
}

/// The live child count is global, so the tests that start helpers take turns.
pub fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
