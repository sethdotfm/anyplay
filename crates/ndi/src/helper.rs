//! The NDI helper process: start it through `anyplay-jobs`, check the version, talk over the
//! pipe. Same life cycle as the DeckLink helper (ADR 0013), with the NDI messages.

use crate::protocol::{
    Bandwidth, Format, Message, PROTOCOL_VERSION, Shm, SourceInfo, State, decode, encode,
};
use crate::timecode::to_smpte;
use anyplay_decklink_client::helper::read_lines;
use anyplay_jobs::{ChildGuard, Priority};
use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use anyplay_decklink_client::helper::{HelperError, LiveClock};

/// How long a helper gets to exit after `bye`, so that it can leave the NDI source properly.
const EXIT_WAIT: Duration = Duration::from_millis(500);

/// Between two looks at the caller's stop while a call waits.
const STOP_CHECK: Duration = Duration::from_millis(50);

/// Where the helper looks for the NDI runtime, before `/usr/local/lib`.
const RUNTIME_ENV: &str = "NDI_RUNTIME_DIR_V6";

/// The runtime folder to name to the helper on a Mac that has no runtime where it looks by
/// itself: NDI Tools keeps its copy inside each app. `None` leaves the helper to its own search,
/// as on Windows, where the runtime installer sets the variable.
fn runtime_dir() -> Option<&'static Path> {
    if !cfg!(target_os = "macos")
        || std::env::var_os(RUNTIME_ENV).is_some()
        || Path::new("/usr/local/lib/libndi.dylib").exists()
    {
        return None;
    }
    [
        "/Applications/NDI Scan Converter.app/Contents/Frameworks",
        "/Library/NDI SDK for Apple/lib/macOS",
    ]
    .map(Path::new)
    .into_iter()
    .find(|dir| dir.join("libndi.dylib").exists())
}

/// A running helper. Dropping it asks the helper to exit, then kills the tree and takes away
/// the shared memory that a helper with no clean exit leaves.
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
    state: State,
    /// The area of the last `format` message, until the reader takes it.
    shm: Option<Shm>,
    stop: Box<dyn Fn() -> bool + Send>,
    /// The name of each area that the helper told of.
    areas: Arc<Mutex<Vec<String>>>,
}

impl Helper {
    /// Starts the program, waits up to `timeout` for its hello and checks the major version.
    pub fn start(program: &Path, args: &[&str], timeout: Duration) -> Result<Self, HelperError> {
        Self::start_until(program, args, timeout, || false)
    }

    /// Like `start`. Each wait for an answer, now and later, ends as `Closed` once `stop` is
    /// true, so a close never waits for a helper that does not answer.
    pub fn start_until(
        program: &Path,
        args: &[&str],
        timeout: Duration,
        stop: impl Fn() -> bool + Send + 'static,
    ) -> Result<Self, HelperError> {
        let mut cmd = Command::new(program);
        if let Some(dir) = runtime_dir() {
            cmd.env(RUNTIME_ENV, dir);
        }
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Not the low priority of the jobs: a live picture that comes late is lost.
        let mut guard =
            ChildGuard::spawn_with(cmd, Priority::Normal).map_err(HelperError::Spawn)?;
        let stdin = guard.take_stdin().ok_or(HelperError::Closed)?;
        let stdout = guard.take_stdout().ok_or(HelperError::Closed)?;
        let (tx, rx) = mpsc::channel();
        let areas = Arc::new(Mutex::new(Vec::new()));
        let named = areas.clone();
        std::thread::Builder::new()
            .name("ndi-pipe".into())
            .spawn(move || {
                read_lines(stdout, |line| {
                    let message = std::str::from_utf8(line)
                        .map_err(|e| e.to_string())
                        .and_then(decode);
                    if let Ok(
                        Message::Opened { shm, .. } | Message::Format { shm: Some(shm), .. },
                    ) = &message
                    {
                        lock(&named).push(shm.name.clone());
                    }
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
            state: State::Idle,
            shm: None,
            stop: Box::new(stop),
            areas,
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

    /// The last `status` of the helper.
    pub fn state(&self) -> State {
        self.state
    }

    /// The new shared memory of a format change, once.
    pub fn take_shm(&mut self) -> Option<Shm> {
        self.shm.take()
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

    /// Asks for a source. `next_message` then gives `opened`, or `status` while it is not there.
    pub fn request_open(&mut self, name: &str, bandwidth: Bandwidth) -> Result<(), HelperError> {
        // What waited belongs to the source before.
        self.pending.retain(|m| {
            !matches!(
                m,
                Message::Opened { .. } | Message::Format { .. } | Message::Timecode { .. }
            )
        });
        self.state = State::Idle;
        self.shm = None;
        self.send(&Message::OpenSource {
            name: name.to_owned(),
            bandwidth,
        })
    }

    /// The next message, `None` when none came in `timeout`. The format, the state and the
    /// shared memory of the helper are kept up to date on the way.
    pub fn next_message(&mut self, timeout: Duration) -> Result<Option<Message>, HelperError> {
        let message = match self.pending.pop_front() {
            Some(m) => m,
            None => match self.rx.recv_timeout(timeout) {
                Ok(Ok(m)) => m,
                Ok(Err(_)) => return Ok(Some(Message::Unknown)),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => return Err(HelperError::Closed),
            },
        };
        self.note(&message);
        Ok(Some(message))
    }

    fn note(&mut self, m: &Message) {
        match m {
            Message::Opened { format, .. } => self.format = Some(*format),
            Message::Format { format, shm } => {
                self.format = Some(*format);
                if shm.is_some() {
                    self.shm.clone_from(shm);
                }
            }
            Message::Status { state, .. } => self.state = *state,
            _ => {}
        }
    }

    /// Opens a source. The answer names the shared memory and the source's format.
    pub fn open(
        &mut self,
        name: &str,
        bandwidth: Bandwidth,
        timeout: Duration,
    ) -> Result<(Shm, Format), HelperError> {
        self.request_open(name, bandwidth)?;
        match self.wait_for(timeout, |m| matches!(m, Message::Opened { .. })) {
            Ok(Message::Opened { shm, format }) => {
                self.format = Some(format);
                Ok((shm, format))
            }
            Ok(_) => unreachable!("wait_for matched opened"),
            // A source that is not on the network is not an error to the helper.
            Err(HelperError::Timeout) if self.state == State::NoSignal => Err(HelperError::Helper(
                "The NDI source is not on the network.".into(),
            )),
            Err(e) => Err(e),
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
            if (self.stop)() {
                return Err(HelperError::Closed);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left.min(STOP_CHECK)) {
                Ok(Ok(m)) if want(&m) => return Ok(m),
                Ok(Ok(Message::Error { reason, .. })) => return Err(HelperError::Helper(reason)),
                Ok(Ok(Message::Unknown)) | Ok(Err(_)) => {}
                // One comes each second: kept as the state, never queued.
                Ok(Ok(m @ Message::Status { .. })) => self.note(&m),
                Ok(Ok(m)) => self.pending.push_back(m),
                Err(RecvTimeoutError::Timeout) if left > STOP_CHECK => {}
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
                Ok(Ok(m @ (Message::Format { .. } | Message::Status { .. }))) => self.note(&m),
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
        // A polite exit first. A closed pipe means that it has ended or is about to.
        if self.send(&Message::Bye).is_ok() {
            let deadline = Instant::now() + EXIT_WAIT;
            while matches!(self.guard.try_wait(), Ok(None)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let _ = self.guard.kill();
        // The pipe thread ends with the pipe, and it has then seen every name.
        let deadline = Instant::now() + EXIT_WAIT;
        while !matches!(
            self.rx.recv_timeout(STOP_CHECK),
            Err(RecvTimeoutError::Disconnected)
        ) && Instant::now() < deadline
        {}
        for name in lock(&self.areas).drain(..) {
            crate::shm::remove(&name);
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
