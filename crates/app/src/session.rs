//! The session state machine of SPEC 3. It owns the player behind a trait, so tests need no libmpv.
//! Open, close, a failed load and a playback error all run the same release steps (SPEC 10.2).

use crate::audio::{AudioCmd, AudioSnapshot, AudioState, AudioView};
use crate::transport::{Cmd, TimeBase, TransportState, snap_rate};
use anyplay_ui::model::Fault;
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
    /// Runs a transport command. `now` is seconds on one clock for the whole run.
    fn command(&mut self, _cmd: Cmd, _now: f64) {}
    /// Called each frame while the file is open: sends waiting seeks and moves a backward shuttle.
    /// Returns true when the window should repaint soon (the meters move).
    fn tick(&mut self, _now: f64) -> bool {
        false
    }
    fn transport(&self) -> TransportState {
        TransportState::default()
    }
    /// `None` until mpv has the track list.
    fn audio(&self) -> Option<AudioSnapshot> {
        None
    }
    fn audio_command(&mut self, _cmd: AudioCmd) {}
    /// Frames per second of the loaded file, as mpv reports it.
    fn frame_rate(&self) -> Option<f64> {
        None
    }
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
    /// What the timecode readout knows about the open file. Reset by each open.
    pub time: TimeBase,
    /// The mode row's state.
    pub audio: AudioState,
    /// Faults that other sources set: color, probe, dropped frames. RESET leaves them alone.
    pub extra_faults: Vec<Fault>,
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
            time: TimeBase::default(),
            audio: AudioState::default(),
            extra_faults: Vec::new(),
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

    /// A transport command. Only a Ready session takes one: before the first frame there is
    /// nothing to play, and after a failure there is no player.
    pub fn command(&mut self, cmd: Cmd, now: f64) {
        if matches!(self.state, State::Ready { .. })
            && let Some(p) = self.player.as_mut()
        {
            p.command(cmd, now);
        }
    }

    /// True when the meters moved, so the window should repaint soon.
    pub fn tick(&mut self, now: f64) -> bool {
        if matches!(self.state, State::Ready { .. })
            && let Some(p) = self.player.as_mut()
        {
            return p.tick(now);
        }
        false
    }

    pub fn transport(&self) -> TransportState {
        self.player
            .as_ref()
            .map(|p| p.transport())
            .unwrap_or_default()
    }

    fn send_monitor(&mut self, monitor: Option<anyplay_meters::graph::Monitor>) {
        if let (Some(m), Some(p)) = (monitor, self.player.as_mut()) {
            p.audio_command(AudioCmd::SetMonitor(m));
        }
    }

    pub fn toggle_solo(&mut self, n: usize) {
        let m = self.audio.toggle_solo(n);
        self.send_monitor(m);
    }

    pub fn toggle_mute(&mut self, n: usize) {
        let m = self.audio.toggle_mute(n);
        self.send_monitor(m);
    }

    pub fn set_monitor_pair(&mut self, left: usize, right: usize) {
        let m = self.audio.set_pair(left, right);
        self.send_monitor(m);
    }

    /// RESET: peaks, clips, audio fault times and the latched true peak. Faults from other sources stay.
    pub fn reset_meters(&mut self) {
        self.audio.reset();
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::Reset);
        }
    }

    /// The meters, the loudness cells and the audio faults for the view model.
    pub fn audio_view(&mut self, limit_dbtp: f32) -> AudioView {
        let position = self.transport().position;
        match self.player.as_ref().and_then(|p| p.audio()) {
            Some(snap) => self.audio.view(&snap, limit_dbtp, position),
            None => AudioView::none(),
        }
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
        self.time = TimeBase::default();
        self.audio.clear();
        self.extra_faults.clear();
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
                    if let Some(fps) = self.player.as_ref().and_then(|p| p.frame_rate()) {
                        self.time.rate = snap_rate(fps);
                    }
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
