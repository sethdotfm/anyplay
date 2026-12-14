// Own test binary: the counter is process-wide, so no other test may start children here.

mod common;

use std::process::Stdio;
use std::time::Duration;

use anyplay_jobs::{CancelToken, ChildGuard, JobSpec, live_children, run_job};
use common::helper;

fn guard() -> ChildGuard {
    let mut cmd = helper(&["sleep"]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ChildGuard::spawn(cmd).unwrap()
}

#[test]
fn live_children_count() {
    assert_eq!(live_children(), 0);

    let a = guard();
    let b = guard();
    let c = guard();
    assert_eq!(live_children(), 3);
    drop(b);
    assert_eq!(live_children(), 2);
    drop(a);
    drop(c);
    assert_eq!(live_children(), 0);

    // Failed spawns never count.
    assert!(ChildGuard::spawn(std::process::Command::new("anyplay-no-such-program")).is_err());
    assert_eq!(live_children(), 0);

    // A job counts while it runs and leaves nothing behind, however it ends.
    let spec = JobSpec::new(common::helper_path(), ["write"]);
    let cancel = CancelToken::new();
    let mut during = 0;
    run_job(&spec, &cancel, |_| {
        during = live_children();
        cancel.cancel();
    })
    .unwrap();
    assert_eq!(during, 1);
    assert_eq!(live_children(), 0);

    let timed = spec.clone().timeout(Duration::from_millis(100));
    run_job(&timed, &CancelToken::new(), |_| {}).unwrap();
    assert_eq!(live_children(), 0);

    let done = JobSpec::new(common::helper_path(), ["nice"]);
    run_job(&done, &CancelToken::new(), |_| {}).unwrap();
    assert_eq!(live_children(), 0);
}
