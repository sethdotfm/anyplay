//! What a process holds: child processes, open handles, threads and memory (SPEC 10.3). The
//! release tests in `crates/app` include this file with `#[path]`; it uses only the standard
//! library and the tools of the OS (`ps` and `lsof` on macOS, PowerShell on Windows), so it adds
//! no dependency. Every command here ends on its own and has a finite output.

use std::path::Path;
use std::process::{Command, Stdio};

fn output(cmd: &mut Command) -> Option<(u32, String)> {
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let id = child.id();
    let out = child.wait_with_output().ok()?;
    Some((id, String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// Direct and indirect children of `pid`. The tool that asks is not counted.
#[cfg(unix)]
pub fn children(pid: u32) -> Vec<u32> {
    let Some((me, text)) = output(Command::new("ps").args(["-A", "-o", "pid=,ppid="])) else {
        return Vec::new();
    };
    let rows: Vec<(u32, u32)> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace().map(|x| x.parse::<u32>().ok());
            Some((it.next()??, it.next()??))
        })
        .filter(|(p, _)| *p != me)
        .collect();
    let mut found = Vec::new();
    let mut queue = vec![pid];
    while let Some(parent) = queue.pop() {
        for (p, pp) in &rows {
            if *pp == parent && !found.contains(p) {
                found.push(*p);
                queue.push(*p);
            }
        }
    }
    found
}

#[cfg(windows)]
pub fn children(pid: u32) -> Vec<u32> {
    let script = format!(
        "Get-CimInstance Win32_Process | Where-Object {{ $_.ParentProcessId -eq {pid} }} | ForEach-Object {{ $_.ProcessId }}"
    );
    let Some((me, text)) =
        output(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
    else {
        return Vec::new();
    };
    // The PowerShell that asks is a child of this process too.
    text.lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .filter(|p| *p != me)
        .collect()
}

/// Descriptors that the process has open, counted by `lsof` (the working directory, the program
/// and loaded libraries are in the count, and do not change while it runs).
#[cfg(unix)]
pub fn handle_count(pid: u32) -> usize {
    output(Command::new("lsof").args(["-n", "-P", "-F", "f", "-p", &pid.to_string()]))
        .map_or(0, |(_, t)| t.lines().filter(|l| l.starts_with('f')).count())
}

#[cfg(windows)]
pub fn handle_count(pid: u32) -> usize {
    let script = format!("(Get-Process -Id {pid}).HandleCount");
    output(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
        .and_then(|(_, t)| t.trim().parse().ok())
        .unwrap_or(0)
}

/// Resident memory in kilobytes.
#[cfg(unix)]
pub fn rss_kb(pid: u32) -> u64 {
    output(Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]))
        .and_then(|(_, t)| t.trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(windows)]
pub fn rss_kb(pid: u32) -> u64 {
    let script = format!("[int64]((Get-Process -Id {pid}).WorkingSet64 / 1024)");
    output(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
        .and_then(|(_, t)| t.trim().parse().ok())
        .unwrap_or(0)
}

/// Threads of the process.
#[cfg(target_os = "macos")]
pub fn thread_count(pid: u32) -> usize {
    // One header row, then one row per thread.
    output(Command::new("ps").args(["-M", "-p", &pid.to_string()]))
        .map_or(0, |(_, t)| t.lines().count().saturating_sub(1))
}

#[cfg(target_os = "linux")]
pub fn thread_count(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task")).map_or(0, Iterator::count)
}

#[cfg(windows)]
pub fn thread_count(pid: u32) -> usize {
    let script = format!("(Get-Process -Id {pid}).Threads.Count");
    output(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
        .and_then(|(_, t)| t.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether the process still has `file` open. Windows tells it for any process: an open that
/// shares nothing fails while another handle is open. A rename does not show it, because mpv
/// opens its files with the right to rename and delete them.
#[cfg(unix)]
pub fn file_open(pid: u32, file: &Path) -> bool {
    let want = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    output(Command::new("lsof").args(["-n", "-P", "-F", "n", "-p", &pid.to_string()])).is_some_and(
        |(_, t)| {
            t.lines()
                .filter_map(|l| l.strip_prefix('n'))
                .any(|n| Path::new(n) == want)
        },
    )
}

#[cfg(windows)]
pub fn file_open(_pid: u32, file: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::File::options()
        .read(true)
        .share_mode(0)
        .open(file)
        .is_err()
}
