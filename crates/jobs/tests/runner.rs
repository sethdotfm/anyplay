mod common;

use std::thread;
use std::time::{Duration, Instant};

use anyplay_jobs::{CancelToken, JobSpec, Priority, run_job};
use common::{alive, field, gone_within, helper_path};

fn spec(args: &[&str]) -> JobSpec {
    JobSpec::new(helper_path(), args.iter().copied())
}

#[test]
fn job_streams_lines() {
    let start = Instant::now();
    let mut seen: Vec<(String, Duration)> = Vec::new();
    let result = run_job(&spec(&["slow-lines"]), &CancelToken::new(), |line| {
        seen.push((line.to_owned(), start.elapsed()));
    })
    .unwrap();

    let texts: Vec<&str> = seen.iter().map(|(t, _)| t.as_str()).collect();
    assert!(texts[0].starts_with("pid="));
    assert_eq!(&texts[1..], ["first", "second"]);
    // "first" arrives while the child still sleeps before "second".
    assert!(
        seen[1].1 < Duration::from_millis(300),
        "first line was delayed to {:?}",
        seen[1].1
    );
    assert!(seen[2].1 >= Duration::from_millis(350));
    assert!(result.success());
    assert!(!result.cancelled && !result.timed_out);
    assert_eq!(result.last_stderr, None);
}

#[test]
fn lines_that_wait_when_the_child_exits_still_arrive() {
    let mut lines = Vec::new();
    let result = run_job(&spec(&["burst"]), &CancelToken::new(), |l| {
        if lines.is_empty() {
            // The child writes the rest and exits while the first line is in work.
            thread::sleep(Duration::from_millis(200));
        }
        lines.push(l.to_owned());
    })
    .unwrap();
    assert!(result.success());
    let want: Vec<String> = (0..200).map(|n| format!("line {n}")).collect();
    assert_eq!(&lines[1..], want);
}

#[test]
fn job_reports_exit_status_and_last_stderr_line() {
    let mut out = Vec::new();
    let result = run_job(&spec(&["fail"]), &CancelToken::new(), |l| {
        out.push(l.to_owned())
    })
    .unwrap();

    assert_eq!(result.status.code(), Some(3));
    assert!(!result.success());
    // The trailing empty stderr line does not replace the message.
    assert_eq!(result.last_stderr.as_deref(), Some("error: boom"));
    assert_eq!(&out[1..], ["one", "two"]);
}

#[test]
fn job_low_priority() {
    let mut lines = Vec::new();
    run_job(&spec(&["nice"]), &CancelToken::new(), |l| {
        lines.push(l.to_owned())
    })
    .unwrap();
    let reported = lines.iter().find(|l| !l.starts_with("pid=")).unwrap();
    #[cfg(unix)]
    assert_eq!(reported, "nice=10");
    #[cfg(windows)]
    assert_eq!(reported, "class=0x4000");
}

#[cfg(unix)]
fn priority_of_a_plain_child() -> String {
    // SAFETY: plain syscall.
    let nice = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    format!("nice={nice}")
}

#[cfg(windows)]
fn priority_of_a_plain_child() -> String {
    use windows_sys::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetPriorityClass, IDLE_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS,
    };
    // SAFETY: the pseudo handle of the current process is always valid.
    let own = unsafe { GetPriorityClass(GetCurrentProcess()) };
    // A child inherits only the two classes under normal.
    let class = match own {
        IDLE_PRIORITY_CLASS | BELOW_NORMAL_PRIORITY_CLASS => own,
        _ => NORMAL_PRIORITY_CLASS,
    };
    format!("class={class:#x}")
}

#[test]
fn normal_priority_job_keeps_the_parent_priority() {
    let mut job = spec(&["nice"]);
    job.priority = Priority::Normal;
    let mut lines = Vec::new();
    run_job(&job, &CancelToken::new(), |l| lines.push(l.to_owned())).unwrap();
    assert!(lines.contains(&priority_of_a_plain_child()), "{lines:?}");
}

#[test]
fn child_dies_on_cancel() {
    let cancel = CancelToken::new();
    let mut lines = Vec::new();
    let start = Instant::now();
    let result = run_job(&spec(&["write"]), &cancel, |line| {
        lines.push(line.to_owned());
        if lines.len() == 4 {
            cancel.cancel();
        }
    })
    .unwrap();

    assert!(result.cancelled && !result.success());
    assert!(!result.timed_out);
    assert_eq!(lines.len(), 4, "no line is delivered after cancel");
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "cancel took {:?}",
        start.elapsed()
    );
    assert!(!alive(field(&lines, "pid")));
}

#[test]
fn cancel_from_another_thread_ends_a_silent_read() {
    let cancel = CancelToken::new();
    let remote = cancel.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        remote.cancel();
    });

    let mut lines = Vec::new();
    let start = Instant::now();
    let result = run_job(&spec(&["sleep"]), &cancel, |l| lines.push(l.to_owned())).unwrap();
    canceller.join().unwrap();

    assert!(result.cancelled);
    let took = start.elapsed();
    assert!(
        took >= Duration::from_millis(140) && took < Duration::from_millis(600),
        "{took:?}"
    );
    assert!(!alive(field(&lines, "pid")));
}

#[test]
fn cancel_before_start_returns_without_running_the_job_to_the_end() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let start = Instant::now();
    let result = run_job(&spec(&["sleep"]), &cancel, |_| {}).unwrap();
    assert!(result.cancelled);
    assert!(start.elapsed() < Duration::from_millis(500));
}

#[test]
fn cancel_kills_descendants_too() {
    let cancel = CancelToken::new();
    let mut lines = Vec::new();
    run_job(&spec(&["tree"]), &cancel, |line| {
        lines.push(line.to_owned());
        if line.starts_with("grandchild=") {
            cancel.cancel();
        }
    })
    .unwrap();

    assert!(gone_within(field(&lines, "pid"), Duration::from_secs(1)).is_some());
    assert!(gone_within(field(&lines, "grandchild"), Duration::from_secs(1)).is_some());
}

#[test]
fn timeout_kills_a_silent_child() {
    let mut lines = Vec::new();
    let start = Instant::now();
    let job = spec(&["sleep"]).timeout(Duration::from_millis(200));
    let result = run_job(&job, &CancelToken::new(), |l| lines.push(l.to_owned())).unwrap();

    assert!(result.timed_out && !result.cancelled && !result.success());
    let took = start.elapsed();
    assert!(
        took >= Duration::from_millis(190) && took < Duration::from_millis(700),
        "{took:?}"
    );
    assert!(!alive(field(&lines, "pid")));
}

#[test]
fn timeout_applies_while_the_child_keeps_writing() {
    let mut count = 0;
    let start = Instant::now();
    // The child writes every 20 ms. The timeout leaves room for a slow start, and the upper bound
    // is far under any run that the timeout did not stop.
    let timeout = Duration::from_millis(400);
    let job = spec(&["write"]).timeout(timeout);
    let result = run_job(&job, &CancelToken::new(), |_| count += 1).unwrap();

    assert!(result.timed_out);
    assert!(count > 3, "{count} lines");
    let took = start.elapsed();
    assert!(
        took >= timeout - Duration::from_millis(10) && took < timeout + Duration::from_millis(1500),
        "{took:?}"
    );
}

#[test]
fn a_job_that_finishes_before_its_timeout_is_not_timed_out() {
    let job = spec(&["nice"]).timeout(Duration::from_secs(10));
    let start = Instant::now();
    let result = run_job(&job, &CancelToken::new(), |_| {}).unwrap();
    assert!(result.success() && !result.timed_out);
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn leftover_descendant_holding_the_pipe_does_not_hang_the_job() {
    let mut lines = Vec::new();
    let start = Instant::now();
    let result = run_job(&spec(&["daemon"]), &CancelToken::new(), |l| {
        lines.push(l.to_owned())
    })
    .unwrap();

    assert!(result.status.success());
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "took {:?}",
        start.elapsed()
    );
    assert!(gone_within(field(&lines, "grandchild"), Duration::from_secs(1)).is_some());
}

#[test]
fn a_panic_in_the_callback_still_kills_the_child() {
    let mut pid = 0;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = run_job(&spec(&["sleep"]), &CancelToken::new(), |line| {
            pid = line.strip_prefix("pid=").unwrap().parse().unwrap();
            panic!("callback failed");
        });
    }));
    assert!(outcome.is_err());
    assert!(pid != 0);
    assert!(gone_within(pid, Duration::from_secs(1)).is_some());
}

#[test]
fn missing_program_is_an_error() {
    let job = JobSpec::new("anyplay-no-such-program", Vec::<String>::new());
    let err = run_job(&job, &CancelToken::new(), |_| {}).err().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

/// The packet scan parses each line, so its reader can be behind the child when the child exits.
#[test]
fn a_slow_reader_still_gets_every_line_of_a_finished_job() {
    let mut count = 0;
    let result = run_job(&spec(&["lines", "400"]), &CancelToken::new(), |_| {
        count += 1;
        thread::sleep(Duration::from_millis(2));
    })
    .unwrap();

    assert!(result.success());
    // The pid line and the 400 lines.
    assert_eq!(count, 401);
}
