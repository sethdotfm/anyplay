mod common;

use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyplay_jobs::{ChildGuard, Priority};
use common::{alive, field, gone_within, helper};

fn piped(args: &[&str]) -> std::process::Command {
    let mut cmd = helper(args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

/// Reads the first `n` lines the child prints.
fn first_lines(guard: &mut ChildGuard, n: usize) -> Vec<String> {
    let out = guard.take_stdout().expect("stdout is piped");
    let lines: Vec<String> = BufReader::new(out)
        .lines()
        .take(n)
        .map(Result::unwrap)
        .collect();
    assert_eq!(lines.len(), n);
    lines
}

#[test]
fn child_dies_on_drop() {
    let mut guard = ChildGuard::spawn(piped(&["sleep"])).unwrap();
    let pid = field(&first_lines(&mut guard, 1), "pid");
    assert_eq!(pid, guard.id());
    assert!(alive(pid));

    let start = Instant::now();
    drop(guard);
    assert!(
        start.elapsed() < Duration::from_millis(200),
        "drop took {:?}",
        start.elapsed()
    );
    // The pid is gone at once, not a zombie waiting for a reaper.
    assert!(!alive(pid));
}

#[test]
fn drop_kills_descendants() {
    let mut guard = ChildGuard::spawn(piped(&["tree"])).unwrap();
    let grandchild = field(&first_lines(&mut guard, 2), "grandchild");
    assert!(alive(grandchild));

    drop(guard);
    assert!(
        gone_within(grandchild, Duration::from_secs(1)).is_some(),
        "grandchild outlived the guard"
    );
}

#[test]
fn explicit_kill_returns_a_status_and_drop_after_it_is_harmless() {
    let mut guard = ChildGuard::spawn(piped(&["sleep"])).unwrap();
    let pid = guard.id();
    let status = guard.kill().unwrap();
    assert!(!status.success());
    assert!(!alive(pid));
    // Second kill and the drop use the cached status.
    assert_eq!(guard.kill().unwrap(), status);
}

#[test]
fn wait_and_try_wait_report_a_natural_exit() {
    let mut guard = ChildGuard::spawn(piped(&["nice"])).unwrap();
    let status = guard.wait().unwrap();
    assert!(status.success());
    assert_eq!(guard.try_wait().unwrap(), Some(status));
}

#[test]
fn try_wait_is_none_while_running() {
    let mut guard = ChildGuard::spawn(piped(&["sleep"])).unwrap();
    assert_eq!(guard.try_wait().unwrap(), None);
}

#[test]
fn missing_program_is_an_error() {
    let err = ChildGuard::spawn(std::process::Command::new("anyplay-no-such-program")).err();
    assert_eq!(err.map(|e| e.kind()), Some(std::io::ErrorKind::NotFound));
}

#[test]
fn normal_priority_is_available() {
    let guard = ChildGuard::spawn_with(piped(&["sleep"]), Priority::Normal).unwrap();
    assert!(alive(guard.id()));
}

#[cfg(unix)]
#[test]
fn drop_kills_a_child_that_ignores_sigterm_and_its_background_job() {
    let mut cmd = std::process::Command::new("sh");
    cmd.args(["-c", "trap '' TERM HUP INT; sleep 300 & echo $!; wait"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut guard = ChildGuard::spawn(cmd).unwrap();
    let sleeper: u32 = first_lines(&mut guard, 1)[0].parse().unwrap();
    let pid = guard.id();

    drop(guard);
    assert!(!alive(pid));
    assert!(gone_within(sleeper, Duration::from_secs(1)).is_some());
}

/// Runs the crashing parent role and returns the pid of the child it started through the guard.
fn crash_parent_with(kind: &str) -> u32 {
    let dir = std::env::temp_dir().join(format!("anyplay-jobs-{}-{kind}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("child.pid");
    let _ = std::fs::remove_file(&file);

    let status = helper(&["guarded-parent", kind, file.to_str().unwrap()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "the parent should have aborted");
    let pid = std::fs::read_to_string(&file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    pid
}

#[test]
fn child_dies_when_parent_dies() {
    let pid = crash_parent_with("write");
    let took = gone_within(pid, Duration::from_secs(1));
    assert!(took.is_some(), "child {pid} outlived its crashed parent");
}

#[cfg(unix)]
#[test]
fn child_dies_when_parent_dies_with_a_shell_writer() {
    let pid = crash_parent_with("sh-writer");
    assert!(
        gone_within(pid, Duration::from_secs(1)).is_some(),
        "writer {pid} outlived its crashed parent"
    );
}

#[test]
fn guard_does_not_touch_a_sibling_child() {
    let mut a = ChildGuard::spawn(piped(&["sleep"])).unwrap();
    let b = ChildGuard::spawn(piped(&["sleep"])).unwrap();
    let (a_pid, b_pid) = (a.id(), b.id());
    a.kill().unwrap();
    sleep(Duration::from_millis(50));
    assert!(!alive(a_pid));
    assert!(alive(b_pid));
}
