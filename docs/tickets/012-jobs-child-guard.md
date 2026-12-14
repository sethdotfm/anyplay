# 012 Jobs: child process guard and job runner

## Goal

One place that starts child processes, so that every child dies on cancel, on drop, on close and on a crash of AnyPlay.

## Owns

- `crates/jobs/src/lib.rs`, `crates/jobs/src/unix.rs`, `crates/jobs/src/windows.rs`
- `crates/jobs/tests/`

## Depends on

002

## Parallel with

all pure-logic and UI tickets.

## Acceptance tests

- `child_dies_on_drop`: Dropping the guard kills a sleeping child within 200 ms and reaps it (no zombie on macOS).
- `child_dies_on_cancel`: `cancel()` during a streaming read ends the read and the child.
- `child_dies_when_parent_dies`: A helper parent process starts a child through the guard, then aborts. The child is gone within 1 s. Windows uses a job object with kill-on-close. On macOS the child ends on its next write to the closed pipe, so the test child writes in a loop.
- `job_streams_lines`: The runner delivers stdout lines to a callback as they arrive and reports exit status and the last stderr line.
- `job_low_priority`: The child runs at low priority (nice 10, or `BELOW_NORMAL_PRIORITY_CLASS`).
- `live_children_count`: `live_children()` returns 0 after all guards drop. The release loop uses this.

## Notes

- If the macOS parent-death test cannot pass with the pipe alone, add a small `kqueue` `NOTE_EXIT` watcher in the child side through a wrapper flag of the `anyplay` binary, and record the change.
