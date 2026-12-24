//! The helper process: start it through `anyplay-jobs`, check the version, talk over the pipe.

use crate::protocol::{DeviceInfo, MAX_LINE, Message, PROTOCOL_VERSION, Version, decode, encode};
use anyplay_jobs::ChildGuard;
use anyplay_probe::Timecode;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum HelperError {
    Spawn(std::io::Error),
    /// No hello arrived in time, or the helper ended first.
    NoHello,
    /// The plain-words reason from `Version::check`.
    Version(String),
    Closed,
    Timeout,
    Io(std::io::Error),
    /// The helper sent `error`.
    Helper(String),
}

impl std::fmt::Display for HelperError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HelperError::Spawn(e) => write!(f, "The plugin did not start: {e}"),
            HelperError::NoHello => f.write_str("The plugin did not answer."),
            HelperError::Version(reason) => f.write_str(reason),
            HelperError::Closed => f.write_str("The plugin closed."),
            HelperError::Timeout => f.write_str("The plugin took too long."),
            HelperError::Io(e) => write!(f, "The plugin pipe failed: {e}"),
            HelperError::Helper(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for HelperError {}

/// The seam for the live clock. The live session implements it, and the RP 188 timecode of the
/// SDI source goes in through it.
pub trait LiveClock {
    fn set_source_timecode(&mut self, tc: Timecode);
}

/// A running helper. Dropping it asks the helper to exit, then kills the tree.
pub struct Helper {
    guard: ChildGuard,
    stdin: ChildStdin,
    rx: Receiver<Result<Message, String>>,
    /// Messages that arrived while a call waited for another one.
    pending: VecDeque<Message>,
    version: Version,
    build: String,
    driver: bool,
    stderr_tail: Arc<Mutex<String>>,
}

impl Helper {
    /// Starts the program, waits up to `timeout` for its hello and checks the major version.
    pub fn start(program: &Path, args: &[&str], timeout: Duration) -> Result<Self, HelperError> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut guard = ChildGuard::spawn(cmd).map_err(HelperError::Spawn)?;
        let stdin = guard.take_stdin().ok_or(HelperError::Closed)?;
        let stdout = guard.take_stdout().ok_or(HelperError::Closed)?;
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = guard.take_stderr() {
            keep_last_line(stderr, Arc::clone(&stderr_tail));
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("decklink-pipe".into())
            .spawn(move || {
                read_lines(stdout, |line| {
                    let message = std::str::from_utf8(line)
                        .map_err(|e| e.to_string())
                        .and_then(decode);
                    tx.send(message).is_ok()
                });
            })
            .map_err(HelperError::Spawn)?;
        let mut helper = Self {
            guard,
            stdin,
            rx,
            pending: VecDeque::new(),
            version: PROTOCOL_VERSION,
            build: String::new(),
            driver: false,
            stderr_tail,
        };
        let hello = helper
            .wait_for(timeout, |m| matches!(m, Message::Hello { .. }))
            .map_err(|_| HelperError::NoHello)?;
        let Message::Hello {
            version,
            helper: build,
            driver,
            ..
        } = hello
        else {
            unreachable!("wait_for matched a hello")
        };
        PROTOCOL_VERSION
            .check(version)
            .map_err(HelperError::Version)?;
        helper.version = version;
        helper.build = build.unwrap_or_default();
        helper.driver = driver.unwrap_or(false);
        helper.send(&Message::Hello {
            version: PROTOCOL_VERSION,
            helper: None,
            app: Some(format!("anyplay {}", env!("CARGO_PKG_VERSION"))),
            driver: None,
        })?;
        Ok(helper)
    }

    pub fn pid(&self) -> u32 {
        self.guard.id()
    }

    pub fn version(&self) -> Version {
        self.version
    }

    /// The helper's own build text, for the settings row.
    pub fn build(&self) -> &str {
        &self.build
    }

    /// Blackmagic Desktop Video is installed.
    pub fn driver(&self) -> bool {
        self.driver
    }

    /// The last line that the helper wrote to stderr.
    pub fn last_log(&self) -> String {
        self.stderr_tail
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn send(&mut self, m: &Message) -> Result<(), HelperError> {
        self.stdin
            .write_all(encode(m).as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(HelperError::Io)
    }

    pub fn list_devices(&mut self, timeout: Duration) -> Result<Vec<DeviceInfo>, HelperError> {
        self.send(&Message::ListDevices)?;
        match self.wait_for(timeout, |m| matches!(m, Message::Devices { .. }))? {
            Message::Devices { devices } => Ok(devices),
            _ => unreachable!("wait_for matched devices"),
        }
    }

    /// Returns the next message that `want` accepts. Others wait in the queue for `pump`.
    /// An `error` message from the helper ends the wait.
    fn wait_for(
        &mut self,
        timeout: Duration,
        want: impl Fn(&Message) -> bool,
    ) -> Result<Message, HelperError> {
        if let Some(i) = self.pending.iter().position(&want) {
            return Ok(self.pending.remove(i).expect("position is in range"));
        }
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Ok(m)) if want(&m) => return Ok(m),
                Ok(Ok(Message::Error { reason, .. })) => return Err(HelperError::Helper(reason)),
                Ok(Ok(Message::Unknown)) => {}
                Ok(Ok(m)) => self.pending.push_back(m),
                // A damaged line is skipped. The helper may still answer.
                Ok(Err(_)) => {}
                Err(RecvTimeoutError::Timeout) => return Err(HelperError::Timeout),
                Err(RecvTimeoutError::Disconnected) => return Err(HelperError::Closed),
            }
        }
    }

    /// Reads messages for up to `timeout` or until `done` is true. The RP 188 timecode goes to
    /// `clock`, first those that came while a call waited. Other messages stay in the queue for
    /// `wait_for`.
    pub fn pump<C: LiveClock>(
        &mut self,
        clock: &mut C,
        timeout: Duration,
        done: impl Fn(&C) -> bool,
    ) {
        let deadline = Instant::now() + timeout;
        let mut waiting = std::mem::take(&mut self.pending);
        while !done(clock) {
            let left = deadline.saturating_duration_since(Instant::now());
            let next = match waiting.pop_front() {
                Some(m) => Ok(Ok(m)),
                None => self.rx.recv_timeout(left),
            };
            match next {
                Ok(Ok(Message::Timecode {
                    hours,
                    minutes,
                    seconds,
                    frames,
                    drop_frame,
                })) => clock.set_source_timecode(Timecode {
                    hours,
                    minutes,
                    seconds,
                    frames,
                    drop_frame,
                }),
                Ok(Ok(m)) => self.pending.push_back(m),
                Ok(Err(_)) => {}
                Err(_) => break,
            }
        }
        self.pending.append(&mut waiting);
    }
}

impl std::fmt::Debug for Helper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Helper").field("pid", &self.pid()).finish()
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // A polite exit first. The guard kills the tree when it drops after this.
        let _ = self.send(&Message::Bye);
    }
}

/// Calls `f` with each line until the end, a read error, or `f` returns false. A line over
/// `MAX_LINE` comes cut to one byte more, which `decode` refuses, and its rest is not kept.
pub fn read_lines(reader: impl Read, mut f: impl FnMut(&[u8]) -> bool) {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        let limit = MAX_LINE as u64 + 1;
        match reader.by_ref().take(limit).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        } else if line.len() > MAX_LINE && reader.skip_until(b'\n').is_err() {
            return;
        }
        if !f(&line) {
            return;
        }
    }
}

fn keep_last_line(stderr: impl Read + Send + 'static, tail: Arc<Mutex<String>>) {
    let _ = std::thread::Builder::new()
        .name("decklink-log".into())
        .spawn(move || {
            // Bytes, not `lines`: Windows gives system messages in the ANSI code page, and one line
            // that is not UTF-8 must not end the log.
            read_lines(stderr, |line| {
                let line = String::from_utf8_lossy(line);
                let line = line.trim_end();
                if !line.trim_start().is_empty()
                    && let Ok(mut t) = tail.lock()
                {
                    *t = line.to_owned();
                }
                true
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_with_no_end_takes_no_more_memory_than_the_limit() {
        let input = std::io::repeat(b'x')
            .take(40 * MAX_LINE as u64)
            .chain(&b"\nnext\n"[..])
            .chain(std::io::repeat(b'y').take(MAX_LINE as u64))
            .chain(&b"\nlast"[..]);
        let mut lines = Vec::new();
        read_lines(input, |l| {
            lines.push(l.to_vec());
            true
        });
        let sizes: Vec<usize> = lines.iter().map(Vec::len).collect();
        assert_eq!(sizes, [MAX_LINE + 1, 4, MAX_LINE, 4]);
        assert!(decode(std::str::from_utf8(&lines[0]).unwrap()).is_err());
        assert_eq!((&lines[1][..], &lines[3][..]), (&b"next"[..], &b"last"[..]));
    }
}
