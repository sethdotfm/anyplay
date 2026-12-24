//! The release tests and the RSS budget read these numbers, and a tool of the OS that fails gives
//! zero, which looks like a clean release. So each number is checked on a process that holds
//! something.

#[path = "../src/proc_stats.rs"]
#[allow(dead_code)]
mod proc_stats;

use std::process::{Command, Stdio};

fn me() -> u32 {
    std::process::id()
}

#[test]
fn a_running_child_is_counted_until_it_ends() {
    // `sort` is on macOS and Windows, and waits for its input to close.
    let mut child = Command::new("sort")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let id = child.id();
    let running = proc_stats::children(me());
    drop(child.stdin.take());
    child.wait().unwrap();
    assert!(running.contains(&id), "{id} is not in {running:?}");
    assert!(!proc_stats::children(me()).contains(&id));
}

#[test]
fn an_open_file_is_seen_until_it_is_closed() {
    let path = std::env::temp_dir().join(format!("anyplay-proc-stats-{}", me()));
    std::fs::write(&path, "x").unwrap();
    let mut options = std::fs::File::options();
    options.read(true);
    // Rust lets others rename an open file on Windows, and `file_open` cannot see such a file.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0x1 | 0x2);
    let file = options.open(&path).unwrap();
    let open = proc_stats::file_open(me(), &path);
    drop(file);
    let closed = proc_stats::file_open(me(), &path);
    std::fs::remove_file(&path).unwrap();
    assert!(open, "the open file was not seen");
    assert!(!closed, "the closed file is still seen");
}

#[test]
fn handles_and_memory_are_not_zero_for_a_live_process() {
    assert!(proc_stats::handle_count(me()) > 2);
    // A Rust test program holds more than 500 kB.
    assert!(proc_stats::rss_kb(me()) > 500);
}
