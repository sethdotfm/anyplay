//! Child process guard and cancellable job runner.
//!
//! Every child of AnyPlay starts here, so cancel, drop, close and a crash all end it.
//! - Drop and `kill` end the whole tree (process group on Unix, job object on Windows).
//! - Windows kills the tree when AnyPlay dies, because the kernel closes the job handle.
//! - Unix has no such hook. The child must keep stdout piped to AnyPlay and keep writing:
//!   its next write to the closed pipe ends it. A child that never writes outlives a crash.
//! - A child that leaves the group (setsid) or the job escapes the guard. ffmpeg does not.

use std::ffi::OsString;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as sys;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;

/// Cancel and timeout checks run at least this often while the child is quiet.
const TICK: Duration = Duration::from_millis(10);
/// After the child exits, wait this long for the pipes to close before killing leftovers.
const PIPE_GRACE: Duration = Duration::from_millis(250);
/// Longer lines are cut. Keeps a binary or runaway stream from filling memory.
const MAX_LINE: usize = 64 * 1024;

static LIVE: AtomicUsize = AtomicUsize::new(0);

/// Guards that exist right now. The release loop expects 0 after close.
pub fn live_children() -> usize {
    LIVE.load(Ordering::SeqCst)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    /// Nice 10 on Unix, `BELOW_NORMAL_PRIORITY_CLASS` on Windows.
    #[default]
    Low,
    Normal,
}

/// Owns one child and its descendants. Dropping it kills the tree and reaps the child.
pub struct ChildGuard {
    child: Child,
    /// Gone after the first kill: the number of a group that ended can belong to another one.
    tree: Option<sys::Tree>,
    status: Option<ExitStatus>,
}

impl ChildGuard {
    /// Starts `cmd` at low priority. Stdio is the caller's choice, but pipe stdout (see the module note).
    pub fn spawn(cmd: Command) -> io::Result<Self> {
        Self::spawn_with(cmd, Priority::Low)
    }

    pub fn spawn_with(mut cmd: Command, priority: Priority) -> io::Result<Self> {
        sys::prepare(&mut cmd, priority);
        let mut child = cmd.spawn()?;
        let tree = match sys::attach(&child) {
            Ok(tree) => tree,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        LIVE.fetch_add(1, Ordering::SeqCst);
        Ok(Self {
            child,
            tree: Some(tree),
            status: None,
        })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Only a child that the caller started with a piped stdin has one.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_none() {
            self.status = self.child.try_wait()?;
        }
        Ok(self.status)
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        let status = self.child.wait()?;
        self.status = Some(status);
        Ok(status)
    }

    /// Kills the tree, including leftovers of a child that already exited, and reaps the child.
    pub fn kill(&mut self) -> io::Result<ExitStatus> {
        if let Some(tree) = self.tree.take() {
            tree.kill(&mut self.child);
        }
        self.wait()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.kill();
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Shared flag that ends a running job. Clones share one flag.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug)]
pub struct JobSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub current_dir: Option<PathBuf>,
    pub priority: Priority,
    /// Kills the job after this long. `None` means no limit.
    pub timeout: Option<Duration>,
    /// Bytes. A longer line of stdout is cut.
    pub max_line: usize,
}

impl JobSpec {
    pub fn new<I, S>(program: impl Into<OsString>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            current_dir: None,
            priority: Priority::Low,
            timeout: None,
            max_line: MAX_LINE,
        }
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn max_line(mut self, bytes: usize) -> Self {
        self.max_line = bytes;
        self
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &self.current_dir {
            cmd.current_dir(dir);
        }
        cmd
    }
}

#[derive(Debug)]
pub struct JobResult {
    /// Exit status. After cancel or timeout this is the status of the killed child.
    pub status: ExitStatus,
    pub cancelled: bool,
    pub timed_out: bool,
    /// Last non-empty stderr line, for the "MEASUREMENT FAILED" message.
    pub last_stderr: Option<String>,
}

impl JobResult {
    pub fn success(&self) -> bool {
        !self.cancelled && !self.timed_out && self.status.success()
    }
}

enum Msg {
    Line(String),
    OutEof,
    ErrEof,
}

/// Runs a job to the end, to `cancel`, or to the timeout, and calls `on_line` for each stdout line.
///
/// `on_line` runs on the calling thread. The child is dead and reaped when this returns,
/// also when `on_line` panics.
pub fn run_job(
    spec: &JobSpec,
    cancel: &CancelToken,
    mut on_line: impl FnMut(&str),
) -> io::Result<JobResult> {
    let mut guard = ChildGuard::spawn_with(spec.command(), spec.priority)?;
    let stdout = guard.take_stdout();
    let stderr = guard.take_stderr();

    let (tx, rx) = mpsc::channel();
    let last_stderr = Arc::new(Mutex::new(None::<String>));
    // Reader threads end on EOF, which the kill below forces. They are not joined: an escaped
    // descendant holding a pipe must not block the caller.
    if let Some(out) = stdout {
        let tx = tx.clone();
        let max = spec.max_line;
        thread::Builder::new()
            .name("job-stdout".into())
            .spawn(move || {
                read_lines(out, max, |line| tx.send(Msg::Line(line)).is_ok());
                let _ = tx.send(Msg::OutEof);
            })?;
    }
    if let Some(err) = stderr {
        let tx = tx.clone();
        let last = Arc::clone(&last_stderr);
        thread::Builder::new()
            .name("job-stderr".into())
            .spawn(move || {
                read_lines(err, MAX_LINE, |line| {
                    if let Some(line) = stderr_line(&line) {
                        *last.lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
                    }
                    true
                });
                let _ = tx.send(Msg::ErrEof);
            })?;
    }
    drop(tx);

    let deadline = spec.timeout.map(|t| Instant::now() + t);
    let (mut out_open, mut err_open) = (true, true);
    let mut exited_at: Option<Instant> = None;
    let (mut cancelled, mut timed_out) = (false, false);

    while out_open || err_open {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            timed_out = true;
            break;
        }
        match rx.recv_timeout(TICK) {
            Ok(Msg::Line(line)) => on_line(&line),
            Ok(Msg::OutEof) => out_open = false,
            Ok(Msg::ErrEof) => err_open = false,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        match exited_at {
            None => {
                if guard.try_wait()?.is_some() {
                    exited_at = Some(Instant::now());
                }
            }
            Some(at) if at.elapsed() > PIPE_GRACE => break,
            Some(_) => {}
        }
    }

    // Also sweeps descendants that outlived a child which exited on its own.
    let status = guard.kill()?;
    // `on_line` can be slower than the child, so lines that arrived in time can still wait here.
    // Only those: a descendant that escaped and keeps writing must not hold the job open.
    if !cancelled && !timed_out {
        let waiting: Vec<Msg> = rx.try_iter().collect();
        for msg in waiting {
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                timed_out = true;
                break;
            }
            if let Msg::Line(line) = msg {
                on_line(&line);
            }
        }
    }
    let last_stderr = last_stderr
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(JobResult {
        status,
        cancelled,
        timed_out,
        last_stderr,
    })
}

/// Calls `f` for each line (`\n` or `\r\n` ended, lossy UTF-8) until EOF, a read error, or `f` returns false.
/// A final line without a newline counts. Lines over `MAX_LINE` bytes are cut.
/// Windows tools and cmd scripts leave trailing spaces and CR on a line.
fn stderr_line(line: &str) -> Option<String> {
    let line = line.trim_end();
    (!line.trim_start().is_empty()).then(|| line.to_string())
}

fn read_lines(mut reader: impl Read, max: usize, mut f: impl FnMut(String) -> bool) {
    let mut chunk = [0u8; 8192];
    let mut line: Vec<u8> = Vec::new();
    let mut emit = |line: &mut Vec<u8>| {
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        let text = String::from_utf8_lossy(line).into_owned();
        line.clear();
        f(text)
    };
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for piece in chunk[..n].split_inclusive(|&b| b == b'\n') {
            let ends = piece.last() == Some(&b'\n');
            let body = if ends {
                &piece[..piece.len() - 1]
            } else {
                piece
            };
            let room = max.saturating_sub(line.len());
            line.extend_from_slice(&body[..body.len().min(room)]);
            if ends && !emit(&mut line) {
                return;
            }
        }
    }
    if !line.is_empty() {
        emit(&mut line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kill_uses_up_the_tree() {
        // This test program again, with a filter that runs no test.
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.arg("no-test-has-this-name")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut guard = ChildGuard::spawn(cmd).unwrap();
        assert!(guard.tree.is_some());
        let status = guard.kill().unwrap();
        // The drop finds no tree, so it cannot signal a group that reused the number.
        assert!(guard.tree.is_none());
        assert_eq!(guard.kill().unwrap(), status);
    }

    #[test]
    fn stderr_line_drops_trailing_space_and_cr() {
        assert_eq!(stderr_line("boom \r"), Some("boom".into()));
        assert_eq!(
            stderr_line("  indented error"),
            Some("  indented error".into())
        );
        assert_eq!(stderr_line(" \r"), None);
        assert_eq!(stderr_line(""), None);
    }

    fn lines(input: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        read_lines(input, MAX_LINE, |l| {
            out.push(l);
            true
        });
        out
    }

    #[test]
    fn splits_lf_and_crlf() {
        assert_eq!(lines(b"a\nb\r\nc\n"), ["a", "b", "c"]);
    }

    #[test]
    fn keeps_final_line_without_newline() {
        assert_eq!(lines(b"a\nb"), ["a", "b"]);
    }

    #[test]
    fn keeps_empty_lines_and_ignores_empty_input() {
        assert_eq!(lines(b"a\n\nb\n"), ["a", "", "b"]);
        assert!(lines(b"").is_empty());
    }

    #[test]
    fn replaces_invalid_utf8() {
        assert_eq!(lines(b"a\xffb\n"), ["a\u{fffd}b"]);
    }

    #[test]
    fn cuts_long_lines_and_resumes_at_the_next() {
        let mut input = vec![b'x'; MAX_LINE * 2 + 10];
        input.extend_from_slice(b"\nok\n");
        let out = lines(&input);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].len(), MAX_LINE);
        assert_eq!(out[1], "ok");
    }

    #[test]
    fn a_job_can_take_longer_lines() {
        let input = vec![b'x'; MAX_LINE + 10];
        let mut out = Vec::new();
        read_lines(&input[..], MAX_LINE * 2, |l| {
            out.push(l.len());
            true
        });
        assert_eq!(out, [MAX_LINE + 10]);
    }

    #[test]
    fn joins_a_line_split_across_reads() {
        struct Dribble<'a>(&'a [&'a [u8]]);
        impl Read for Dribble<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let Some((first, rest)) = self.0.split_first() else {
                    return Ok(0);
                };
                self.0 = rest;
                buf[..first.len()].copy_from_slice(first);
                Ok(first.len())
            }
        }
        let mut out = Vec::new();
        read_lines(Dribble(&[b"he", b"llo\nwor", b"ld\n"]), MAX_LINE, |l| {
            out.push(l);
            true
        });
        assert_eq!(out, ["hello", "world"]);
    }

    #[test]
    fn stops_when_the_callback_says_so() {
        let mut seen = 0;
        read_lines(&b"a\nb\nc\n"[..], MAX_LINE, |_| {
            seen += 1;
            false
        });
        assert_eq!(seen, 1);
    }
}
