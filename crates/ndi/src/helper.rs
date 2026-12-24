//! The NDI helper process: start it through `anyplay-jobs`, check the version, talk over the
//! pipe. Same life cycle as the DeckLink helper (ADR 0013), with the NDI messages.

use crate::protocol::{
    Bandwidth, Format, Message, PROTOCOL_VERSION, Shm, SourceInfo, decode, encode,
};
use crate::timecode::to_smpte;
use anyplay_decklink_client::helper::read_lines;
use anyplay_jobs::ChildGuard;
use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub use anyplay_decklink_client::helper::{HelperError, LiveClock};

/// A running helper. Dropping it asks the helper to exit, then kills the tree.
pub struct Helper {
    guard: ChildGuard,
    stdin: ChildStdin,
    rx: Receiver<Result<Message, String>>,
    /// Messages that arrived while a call waited for another one.
    pending: VecDeque<Message>,
    build: String,
    runtime: bool,
    /// The source's format, for the frame rate of its timecode.
    format: Option<Format>,
}

impl Helper {
    /// Starts the program, waits up to `timeout` for its hello and checks the major version.
    pub fn start(program: &Path, args: &[&str], timeout: Duration) -> Result<Self, HelperError> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut guard = ChildGuard::spawn(cmd).map_err(HelperError::Spawn)?;
        let stdin = guard.take_stdin().ok_or(HelperError::Closed)?;
        let stdout = guard.take_stdout().ok_or(HelperError::Closed)?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("ndi-pipe".into())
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
            build: String::new(),
            runtime: false,
            format: None,
        };
        let hello = helper
            .wait_for(timeout, |m| matches!(m, Message::Hello { .. }))
            .map_err(|_| HelperError::NoHello)?;
        let Message::Hello {
            version,
            helper: build,
            runtime,
            ..
        } = hello
        else {
            unreachable!("wait_for matched a hello")
        };
        PROTOCOL_VERSION
            .check(version)
            .map_err(HelperError::Version)?;
        helper.build = build.unwrap_or_default();
        helper.runtime = runtime.unwrap_or(false);
        helper.send(&Message::Hello {
            version: PROTOCOL_VERSION,
            helper: None,
            app: Some(format!("anyplay {}", env!("CARGO_PKG_VERSION"))),
            runtime: None,
        })?;
        Ok(helper)
    }

    pub fn pid(&self) -> u32 {
        self.guard.id()
    }

    /// The helper's own build text, for the settings row.
    pub fn build(&self) -> &str {
        &self.build
    }

    /// The NDI runtime loaded in the helper.
    pub fn runtime(&self) -> bool {
        self.runtime
    }

    /// The format of the open source, after `open` and each change.
    pub fn format(&self) -> Option<Format> {
        self.format
    }

    pub fn send(&mut self, m: &Message) -> Result<(), HelperError> {
        self.stdin
            .write_all(encode(m).as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(HelperError::Io)
    }

    pub fn list_sources(&mut self, timeout: Duration) -> Result<Vec<SourceInfo>, HelperError> {
        self.send(&Message::ListSources)?;
        match self.wait_for(timeout, |m| matches!(m, Message::Sources { .. }))? {
            Message::Sources { sources } => Ok(sources),
            _ => unreachable!("wait_for matched sources"),
        }
    }

    /// Opens a source. The answer names the shared memory and the source's format.
    pub fn open(
        &mut self,
        name: &str,
        bandwidth: Bandwidth,
        timeout: Duration,
    ) -> Result<(Shm, Format), HelperError> {
        self.send(&Message::OpenSource {
            name: name.to_owned(),
            bandwidth,
        })?;
        match self.wait_for(timeout, |m| matches!(m, Message::Opened { .. }))? {
            Message::Opened { shm, format } => {
                self.format = Some(format);
                // What waited belongs to the source before.
                self.pending
                    .retain(|m| !matches!(m, Message::Format { .. } | Message::Timecode { .. }));
                Ok((shm, format))
            }
            _ => unreachable!("wait_for matched opened"),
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
                Ok(Ok(Message::Unknown)) | Ok(Err(_)) => {}
                Ok(Ok(m)) => self.pending.push_back(m),
                Err(RecvTimeoutError::Timeout) => return Err(HelperError::Timeout),
                Err(RecvTimeoutError::Disconnected) => return Err(HelperError::Closed),
            }
        }
    }

    /// Reads messages for up to `timeout` or until `done` is true. A timecode goes to `clock` at
    /// the source's rate; the no-timecode value leaves the clock alone. A format change is kept.
    /// The messages that came while a call waited go first.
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
                Ok(Ok(Message::Timecode { ticks })) => {
                    if let Some(tc) = self
                        .format
                        .and_then(|f| to_smpte(ticks, f.fps_num, f.fps_den))
                    {
                        clock.set_source_timecode(tc);
                    }
                }
                Ok(Ok(Message::Format { format })) => self.format = Some(format),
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
