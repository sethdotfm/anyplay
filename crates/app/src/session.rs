//! The session state machine of SPEC 3. It owns the player behind a trait, so tests need no libmpv.
//! Open, close, a failed load and a playback error all run the same release steps (SPEC 10.2).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What `app` shows as the reason of a Failed session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    NotFound,
    CannotRead,
    CannotPlay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailKind,
    /// One line from the OS or mpv. Never empty.
    pub reason: String,
}

impl Failure {
    pub fn new(kind: FailKind, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self {
            kind,
            reason: if reason.is_empty() {
                "no reason given".into()
            } else {
                reason
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Empty,
    /// The source is selected and the first frame is not shown yet.
    Opening {
        path: PathBuf,
    },
    Ready {
        path: PathBuf,
    },
    /// The error text stays until the next open or close.
    Failed {
        path: PathBuf,
        failure: Failure,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    FirstFrame,
    LoadFailed(String),
    PlaybackFailed(String),
}

/// The picture of the open file, once mpv knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureInfo {
    pub width: u32,
    pub height: u32,
    /// Display aspect, with the pixel aspect ratio applied.
    pub aspect: f32,
}

/// One mpv core and what hangs on it. `release` runs steps 2 to 5 of SPEC 10.2 and returns the
/// thread that finishes them, so that a slow share cannot freeze the window.
pub trait Player {
    fn load(&mut self, path: &Path) -> Result<(), String>;
    fn poll(&mut self) -> Vec<PlayerEvent>;
    fn picture(&self) -> Option<PictureInfo>;
    fn release(self: Box<Self>) -> Option<JoinHandle<()>>;
}

pub type Factory = Box<dyn FnMut() -> Result<Box<dyn Player>, String>>;

pub struct Session {
    state: State,
    player: Option<Box<dyn Player>>,
    make: Factory,
    opened_at: Option<Instant>,
    first_frame: Option<Duration>,
    releasing: Vec<JoinHandle<()>>,
}

fn classify(path: &Path) -> Option<Failure> {
    match std::fs::metadata(path) {
        Ok(m) if m.is_dir() => Some(Failure::new(FailKind::CannotPlay, "this is a folder")),
        Ok(_) => match std::fs::File::open(path) {
            Ok(_) => None,
            Err(e) => Some(Failure::new(FailKind::CannotRead, e.to_string())),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => {
            Some(Failure::new(FailKind::NotFound, e.to_string()))
        }
        Err(e) => Some(Failure::new(FailKind::CannotRead, e.to_string())),
    }
}

impl Session {
    pub fn new(make: Factory) -> Self {
        Self {
            state: State::Empty,
            player: None,
            make,
            opened_at: None,
            first_frame: None,
            releasing: Vec::new(),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.state {
            State::Empty => None,
            State::Opening { path } | State::Ready { path } | State::Failed { path, .. } => {
                Some(path)
            }
        }
    }

    pub fn picture(&self) -> Option<PictureInfo> {
        self.player.as_deref().and_then(|p| p.picture())
    }

    pub fn player_ref(&self) -> Option<&(dyn Player + 'static)> {
        self.player.as_deref()
    }

    pub fn player_mut(&mut self) -> Option<&mut (dyn Player + 'static)> {
        self.player.as_deref_mut()
    }

    /// Time from `open` to the first frame of the last open that got one.
    pub fn first_frame_time(&self) -> Option<Duration> {
        self.first_frame
    }

    /// Runs the release steps. The state is Empty when this returns.
    pub fn close(&mut self) {
        self.release();
        self.state = State::Empty;
    }

    fn release(&mut self) {
        self.opened_at = None;
        if let Some(p) = self.player.take()
            && let Some(h) = p.release()
        {
            self.releasing.push(h);
        }
    }

    /// Opens `path`. An open session is released first.
    pub fn open(&mut self, path: &Path) {
        self.release();
        self.first_frame = None;
        let path = path.to_path_buf();
        // Nothing runs for a path that cannot open: no core, so no handle to free.
        if let Some(failure) = classify(&path) {
            self.state = State::Failed { path, failure };
            return;
        }
        let mut player = match (self.make)() {
            Ok(p) => p,
            Err(e) => {
                self.state = State::Failed {
                    path,
                    failure: Failure::new(FailKind::CannotPlay, e),
                };
                return;
            }
        };
        match player.load(&path) {
            Ok(()) => {
                self.player = Some(player);
                self.opened_at = Some(Instant::now());
                self.state = State::Opening { path };
            }
            Err(e) => {
                self.player = Some(player);
                self.fail(path, Failure::new(FailKind::CannotPlay, e));
            }
        }
    }

    fn fail(&mut self, path: PathBuf, failure: Failure) {
        self.release();
        self.state = State::Failed { path, failure };
    }

    /// Reads the player's events and moves the state. Returns true when the state changed.
    pub fn poll(&mut self) -> bool {
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let events = player.poll();
        let mut changed = false;
        for ev in events {
            let Some(path) = self.path().map(Path::to_path_buf) else {
                break;
            };
            match (ev, &self.state) {
                (PlayerEvent::FirstFrame, State::Opening { .. }) => {
                    self.first_frame = self.opened_at.map(|t| t.elapsed());
                    self.state = State::Ready { path };
                    changed = true;
                }
                (PlayerEvent::LoadFailed(r), State::Opening { .. })
                | (PlayerEvent::PlaybackFailed(r), State::Opening { .. } | State::Ready { .. }) => {
                    self.fail(path, Failure::new(FailKind::CannotPlay, r));
                    changed = true;
                    break;
                }
                // A late event for a state that has moved on.
                _ => {}
            }
        }
        changed
    }

    /// Waits for release threads, up to `limit` in all (SPEC 10.2: 2 s at window close).
    pub fn wait_released(&mut self, limit: Duration) {
        let end = Instant::now() + limit;
        for h in std::mem::take(&mut self.releasing) {
            while !h.is_finished() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(2));
            }
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }

    /// Joins release threads that have ended and drops the handles.
    pub fn reap(&mut self) {
        let (done, running): (Vec<_>, Vec<_>) = std::mem::take(&mut self.releasing)
            .into_iter()
            .partition(|h| h.is_finished());
        self.releasing = running;
        for h in done {
            let _ = h.join();
        }
    }
}
