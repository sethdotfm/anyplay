//! The session state machine of SPEC 3. It owns the player behind a trait, so tests need no libmpv.
//! Open, close, a failed load and a playback error all run the same release steps (SPEC 10.2).

use crate::audio::{AudioCmd, AudioSnapshot, AudioState, AudioView, LiveClock};
use crate::audio_track::{ActiveTracks, Refused, TrackFacts};
use crate::cue_list::CueSource;
use crate::faults::{self, DropLog, FaultInputs, PlayerFault};
use crate::info::{self, Facts};
use crate::live::{self, Capture, Memory, Selection};
use crate::measure::{HeaderProbe, Measure, NoTools, TagProbe, Tools, Wake};
use crate::ndi::{NdiCtx, NdiNow, NdiSource};
use crate::photo::{PhotoHeader, PhotoReader};
use crate::sources;
use crate::stream::{StreamCtx, StreamStats};
use crate::transport::{Cmd, TimeBase, TransportState, file_rate, snap_rate};
use anyplay_capture::{Camera, Devices, ListError, Media, Mode, Pending, Permission, Requester};
use anyplay_meters::range::{Gated, RangeLoudness, Span};
use anyplay_player::live::{LiveError, LiveRequest, Permissions};
use anyplay_player::ndi::Signal;
use anyplay_player::video_info::{LiveRate, VideoReport};
use anyplay_probe::{ColorField, ColorOverrides, MediaInfo, TagSources, start_timecode};
use anyplay_stream::StreamSpec;
use anyplay_ui::action::Action;
use anyplay_ui::model::{
    CaptionsView, CueList, FactStrip, FactTag, Fault, FaultEvent, FaultKind, Job, Mark, Range, Tabs,
};
use anyplay_ui::source::{InUse, SourceMode, Sources};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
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
    /// What the operator can do about it, when the reason is one that AnyPlay knows.
    pub help: Option<&'static str>,
}

impl Failure {
    pub fn new(kind: FailKind, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        let reason = if reason.is_empty() {
            "no reason given".into()
        } else {
            reason
        };
        Self {
            kind,
            help: help_for(&reason),
            reason,
        }
    }
}

/// The reason of a decoder that failed on this many frames before the first picture.
const DECODE_FAIL_FRAMES: usize = 12;
/// A file with no picture this long after the open fails, so it never waits with no message.
/// Long enough for a slow share and an 8K intra frame.
pub const NO_PICTURE_WAIT: Duration = Duration::from_secs(20);

/// Seconds. A play that stops this close to the end, or to OUT, stopped where it should.
const END_SLACK_S: f64 = 0.5;
/// A read check reads this much from the place where play stopped: more than one large frame, so
/// that it comes to the bytes that mpv could not read.
const READ_CHECK_BYTES: u64 = 16 << 20;

/// Reads a part of the open file on its own thread, because a lost share can hold the read. mpv
/// takes a read error as the end of the file, so its events cannot tell the two apart.
struct ReadCheck {
    rx: Receiver<std::io::Result<()>>,
    thread: Option<JoinHandle<()>>,
}

impl ReadCheck {
    /// `at` is the byte that mpv read last. Without it the read starts at `share` of the file.
    fn start(file: PathBuf, at: Option<u64>, share: f64, wake: Option<Wake>) -> Self {
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new()
            .name("anyplay-read-check".into())
            .spawn(move || {
                let _ = tx.send(read_part(&file, at, share));
                if let Some(w) = wake {
                    w();
                }
            })
            .ok();
        Self { rx, thread }
    }
}

fn read_part(file: &Path, at: Option<u64>, share: f64) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(file)?;
    let at = match at {
        Some(at) => at,
        None => (f.metadata()?.len() as f64 * share) as u64,
    };
    f.seek(SeekFrom::Start(at))?;
    std::io::copy(&mut f.take(READ_CHECK_BYTES), &mut std::io::sink()).map(|_| ())
}

/// What `Session::check_reading` knows about the open file.
#[derive(Default)]
struct Reading {
    check: Option<ReadCheck>,
    /// Something looked like a read error since the last check started.
    doubt: bool,
    /// Read faults of the player that a check has answered for.
    faults: usize,
    /// The playhead at the last poll, while a forward play ran.
    forward_at: Option<f64>,
}

/// The help line for a reason. Reasons from mpv are its `mpv_error_string` texts.
pub fn help_for(reason: &str) -> Option<&'static str> {
    use anyplay_ui::labels as l;
    let r = reason.to_ascii_lowercase();
    if r.starts_with("no decoder for") {
        Some(l::HELP_NO_DECODER)
    } else if r.contains("decoder failed on") {
        Some(l::HELP_DECODE_FAILED)
    } else if r.starts_with("no picture after") {
        Some(l::HELP_NO_PICTURE)
    } else if r.contains("no audio or video data played") || r.contains("nothing to play") {
        Some(l::HELP_NOTHING_PLAYED)
    } else if r.contains("unrecognized file format") {
        Some(l::HELP_UNKNOWN_FORMAT)
    } else {
        None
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
    /// A camera or an audio input (SPEC 5). There is no path and no file.
    Live(LiveState),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveState {
    /// The lists have no camera. No player.
    NoCamera,
    /// The system prompt for access is open. There is no deadline: the operator is reading it.
    /// No player exists yet.
    WaitingForAccess,
    Opening,
    Ready,
    /// The reason stays until the next open or close.
    Failed(LiveError),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    FirstFrame,
    LoadFailed(String),
    PlaybackFailed(String),
    /// A camera session ended or never opened, with the reason that the player worked out.
    LiveFailed(LiveError),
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
    /// For the release tests: backward play uses kept pictures, however slow the machine is.
    fn run_ring_always(&mut self) {}
    /// A backward play shows kept pictures (SPEC 7.12).
    fn ring_play(&self) -> bool {
        false
    }
    /// The window shows no picture, so mpv drops frames that are no fault of this play.
    fn set_hidden(&mut self, _hidden: bool) {}
    fn transport(&self) -> TransportState {
        TransportState::default()
    }
    /// The position of the first picture of a file. `None` before it.
    fn first_position(&self) -> Option<f64> {
        None
    }
    /// `None` until mpv has the track list.
    fn audio(&self) -> Option<AudioSnapshot> {
        None
    }
    fn audio_command(&mut self, _cmd: AudioCmd) {}
    /// The sound goes to mpv's null output, because no device opened.
    fn no_audio_output(&self) -> bool {
        false
    }
    /// The stream time of the audio that the meters show now. Live mode ties it to the clock.
    fn audio_pts(&self) -> Option<f64> {
        None
    }
    /// The stream time where INTEGRATED and TRUE PEAK start. `None` while they count from the open.
    fn loudness_from(&self) -> Option<f64> {
        None
    }
    /// The text of the cue on screen now, for the checks of the captions.
    fn caption_text(&self) -> Option<String> {
        None
    }
    /// mpv's `af` (the monitor mix) as it holds it now, for the checks of the routes.
    fn audio_filter(&self) -> Option<String> {
        None
    }
    /// What mpv decided for the first frame. `None` until there is one.
    fn video_report(&mut self) -> Option<VideoReport> {
        None
    }
    /// Frames dropped since the last RESET.
    fn dropped_frames(&self) -> u64 {
        0
    }
    /// The measured display rate while a file plays forward. `None` when paused or unknown.
    fn live_rate(&self) -> Option<LiveRate> {
        None
    }
    /// Faults that mpv logged during playback.
    fn faults(&self) -> Vec<PlayerFault> {
        Vec::new()
    }
    /// The byte of the file that the player read last.
    fn file_position(&self) -> Option<u64> {
        None
    }
    /// Frames per second of the loaded file, as mpv reports it.
    fn frame_rate(&self) -> Option<f64> {
        None
    }
    /// The header probe found an alpha plane. Hardware decode can drop it, so decode in software.
    fn keep_alpha(&mut self) {}
    /// Seconds between two keyframes of the open file, for backward play. `None` when not known.
    fn set_gop(&mut self, _seconds: Option<f64>) {}
    /// Seconds of frame 0, so that a seek lands on the frame it names.
    fn set_first_frame(&mut self, _seconds: f64) {}
    /// Seconds of the container that are 0 on the player's clock. `None` when it does not say.
    fn start_time(&self) -> Option<f64> {
        None
    }
    /// The LUT file for the picture, or none. The LUT is a view aid: only the picture changes.
    fn set_lut(&mut self, _path: Option<&std::path::Path>) {}
    /// The operator's values over the color tags. Only the picture changes, also when stopped.
    fn set_color(&mut self, _overrides: &ColorOverrides) {}
    /// What the picture does with the LUT. `None` with no LUT or before the first picture.
    fn lut_status(&self) -> Option<anyplay_ui::model::LutStatus> {
        None
    }
    /// Zoom (1 is fit) and the video point at the middle of the view, 0 to 1 on each axis.
    fn set_framing(&mut self, _zoom: f64, _center: (f64, f64)) {}
    /// An NDI source's signal, format and timecode. `None` for anything else.
    fn ndi(&self) -> Option<NdiNow> {
        None
    }
    /// A network stream's numbers. `None` for a file and a camera.
    fn stream_stats(&self) -> Option<StreamStats> {
        None
    }
    /// The caption tracks mpv has now; embedded 608/708 joins after the first frames.
    fn caption_tracks(&self) -> Vec<anyplay_probe::CaptionTrack> {
        Vec::new()
    }
    /// The caption track to show (mpv `sid`) and whether captions show.
    fn set_captions(&mut self, _sid: Option<u32>, _visible: bool) {}
    /// OPEN CAPTION FILE: adds a caption file as a track.
    fn add_captions(&mut self, _path: &Path) -> Result<(), String> {
        Err("this player has no captions".into())
    }
    /// The style options of the CAPTIONS settings, applied at once.
    fn set_caption_style(&mut self, _options: &[(String, String)]) {}
    fn release(self: Box<Self>) -> Option<JoinHandle<()>>;
}

pub type Factory = Box<dyn FnMut() -> Result<Box<dyn Player>, String>>;

/// Makes the player of a camera session. The permissions were checked before.
pub type LiveFactory = Box<dyn FnMut(&LiveRequest, Permissions) -> Result<Box<dyn Player>, String>>;

/// Makes and loads the player of one connection of a network stream.
pub type StreamFactory = Box<dyn FnMut(&StreamSpec) -> Result<Box<dyn Player>, String>>;

/// The device that the session opened last.
#[derive(Clone, Debug)]
struct Current {
    camera: Camera,
    mode: Option<Mode>,
    audio: Option<anyplay_capture::AudioInput>,
}

/// An OPEN CAMERA that waits for the answer to the system prompt. Dropping it cancels the wait.
struct Waiting {
    sel: Selection,
    asked: Vec<(Media, Pending)>,
}

/// What opens once the second device list is in.
enum Then {
    Camera,
    /// The audio input alone, after this failure of the video input.
    AudioAlone(LiveError),
}

/// The device list just before an open, read on its own thread. Dropping it cancels the open.
struct Listing {
    list: Receiver<Result<Devices, ListError>>,
    then: Then,
}

/// How often the open panel reads the device lists.
const DEVICE_SCAN_EVERY: Duration = Duration::from_secs(2);

struct LiveCtx {
    capture: Arc<dyn Capture>,
    access: Arc<dyn Requester>,
    waiting: Option<Waiting>,
    listing: Option<Listing>,
    factory: Option<LiveFactory>,
    /// As read when OPEN CAMERA ran or the panel opened: a waiting open holds indexes into it.
    devices: Devices,
    list_failed: bool,
    /// A list that the open panel asked for, and when the last one started.
    scan: Option<Receiver<Result<Devices, ListError>>>,
    scanned: Option<Instant>,
    current: Option<Current>,
    memory: Memory,
    /// The video input failed to open and the audio input runs alone.
    video_fault: Option<LiveError>,
    /// The one clock of every live time.
    clock: LiveClock,
    /// The open network stream, across its reconnects.
    stream: Option<StreamCtx>,
    /// The time of day of OPEN STREAM, and when that was.
    stream_opened: Option<(f64, Instant)>,
    stream_factory: Option<StreamFactory>,
    /// The open NDI source, across a change of its format.
    ndi: Option<NdiCtx>,
    /// The sources that discovery named last.
    ndi_sources: Vec<anyplay_ndi_client::protocol::SourceInfo>,
}

/// The longest keyframe interval of a scan in seconds: it bounds what an exact seek decodes. One
/// frame for an all-intra file, `None` with fewer than two keyframes.
fn gop_secs(v: &anyplay_probe::VideoScan) -> Option<f64> {
    let frames = v.keyframe_interval?.max;
    let (first, last) = (v.frame_times.first()?, v.frame_times.last()?);
    let frame_s = (last - first) / (v.frame_times.len() as f64 - 1.0);
    let secs = frames as f64 * frame_s;
    (secs.is_finite() && secs > 0.0).then_some(secs)
}

pub struct Session {
    state: State,
    player: Option<Box<dyn Player>>,
    /// The meter rules from the settings. A new player gets them when it is installed.
    ballistics: anyplay_meters::model::Ballistics,
    /// Listening volume in dB (SPEC 7.6). Starts at 0 and is not saved.
    volume_db: f32,
    make: Factory,
    opened_at: Option<Instant>,
    first_frame: Option<Duration>,
    releasing: Vec<JoinHandle<()>>,
    /// What the timecode readout knows about the open file. Reset by each open.
    pub time: TimeBase,
    /// The mode row's state.
    pub audio: AudioState,
    tools: Arc<dyn Tools>,
    wake: Option<Wake>,
    header: Option<HeaderProbe>,
    media: Option<MediaInfo>,
    probe_failed: bool,
    measure: Option<Measure>,
    scan_applied: bool,
    report: Option<VideoReport>,
    /// Frames mpv dropped since RESET, as events. Never a fault of the file.
    drops: DropLog,
    /// A seek command went out since the last `file_view`.
    seek_sent: bool,
    epoch: std::time::Instant,
    /// Faults that clear on their own: a kind and when it was noted.
    transient: Vec<(FaultKind, Instant)>,
    /// The IN and OUT points. Not saved: they last until the file closes.
    range: Range,
    /// What INTEGRATED and TRUE PEAK show with a range.
    range_loudness: RangeLoudness,
    live: LiveCtx,
    /// A photo skips the ffprobe header probe: LibRaw or libheif reads its header (SPEC 4.1).
    photo: PhotoCtx,
    /// The lowest rate that plain forward play at 1x held while it was slow, and the file's
    /// rate. Kept until the next file, so a short recovery does not hide it.
    slow_decode: Option<(f64, f64)>,
    reading: Reading,
    /// The zoom and the center since the last open. A stream that reconnects gives them to its
    /// new player.
    framing: Option<(f64, (f64, f64))>,
    /// The operator's values over the color tags. They belong to one source, as `framing`: a
    /// reconnect keeps them, an open drops them, and nothing saves them.
    color: ColorOverrides,
    /// The second read of the color tags, and what it gave.
    tag_probe: Option<TagProbe>,
    tag_sources: Option<TagSources>,
    /// Moves at each open by the operator, so the window sets its zoom back to fit.
    open_count: u64,
    /// Moves when the probe, the photo facts or the open file change.
    file_generation: u64,
    /// Moves when anything `file_view` reads changes.
    generation: u64,
    /// The inputs, the drop events and the result of the last `file_view` build.
    view_cache: Option<(ViewInputs, Vec<FaultEvent>, FileView)>,
    /// What the captions show. A new file starts with them on.
    captions: crate::captions::CaptionState,
    /// The `sid` and visibility that the player has, so a change goes out once.
    captions_sent: Option<(Option<u32>, bool)>,
    /// The cues the CAPTIONS tab read.
    cues: crate::cue_list::CueCache,
    /// The operator asked for the cues of this file, so the job may read the container.
    cues_asked: bool,
    /// The active audio track of the open file. Not saved: a new open picks the default again.
    tracks: ActiveTracks,
    /// The active track when the last ANALYZE started: its results keep this name.
    measure_track: Option<anyplay_ui::model::ActiveTrack>,
}

/// Everything `file_view` builds from, kept to tell a frame that changed nothing.
#[derive(Clone, Debug, PartialEq)]
struct ViewInputs {
    file: u64,
    slow_decode: Option<(f64, f64)>,
    report: Option<VideoReport>,
    overrides: Option<ColorOverrides>,
    dropped: u64,
    player_faults: Vec<PlayerFault>,
    live_rate: Option<LiveRate>,
    pair: (u32, u32),
    measure: Option<MeasureKey>,
    active_track: Option<anyplay_ui::model::ActiveTrack>,
    analyzed_track: Option<anyplay_ui::model::ActiveTrack>,
}

/// A measure view without its results copied: the scans are compared by their `Arc`.
#[derive(Clone, Debug, PartialEq)]
struct MeasureKey {
    percent: f32,
    running: bool,
    packets: Option<usize>,
    loudness: Option<usize>,
    active_picture: Option<anyplay_probe::CropRect>,
    errors: Vec<String>,
    range: Option<(f64, f64)>,
}

impl MeasureKey {
    fn of(m: &crate::measure::MeasureView) -> Self {
        Self {
            percent: m.percent,
            running: m.running,
            packets: m.packets.as_ref().map(|p| Arc::as_ptr(p) as usize),
            loudness: m.loudness.as_ref().map(|l| Arc::as_ptr(l) as usize),
            active_picture: m.active_picture,
            errors: m.errors.clone(),
            range: m.range,
        }
    }
}

struct PhotoCtx {
    reader: PhotoReader,
    /// Set at open from the extension and the first bytes, before the header is read.
    kind: Option<anyplay_photo::PhotoKind>,
    header: Option<PhotoHeader>,
    facts: Option<anyplay_photo::PhotoFacts>,
}

/// How long ONE FILE ONLY stays in the strip (SPEC 9).
pub const TRANSIENT_FAULT: Duration = Duration::from_secs(10);

/// What the file part of the view model needs from the session.
#[derive(Clone, Debug, Default)]
pub struct FileView {
    pub summary: Option<String>,
    pub tabs: Tabs,
    pub fact_strip: FactStrip,
    /// Faults that are not the meters' own: probe, color, dropped frames, decode, read, jobs.
    pub faults: Vec<Fault>,
    /// Plain forward play at 1x stayed below the file's rate: measured and file rate, in fps.
    pub slow_decode: Option<(f64, f64)>,
    pub marks: Vec<Mark>,
    /// Dropped frames, decode errors and the clips of the loudness scan, with their ranges.
    pub events: Vec<FaultEvent>,
    pub job: Job,
    /// IN and OUT of the run whose results the tabs show, in seconds. `None` for the whole file.
    pub analyzed_range: Option<(f64, f64)>,
    /// The audio track of that run: `TRACK 2`, `ALL TRACKS`.
    pub analyzed_track: Option<String>,
}

/// The header probe analyzes this much of the file. A picture that starts later has no start time
/// of its own: ffprobe gives it the container's.
const HEADER_REACH_S: f64 = 1.0;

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
    /// A session with no tools: the header probe fails, which tests rely on not starting a child.
    pub fn new(make: Factory) -> Self {
        Self::with_tools(make, Arc::new(NoTools), None)
    }

    pub fn with_tools(make: Factory, tools: Arc<dyn Tools>, wake: Option<Wake>) -> Self {
        Self {
            state: State::Empty,
            player: None,
            ballistics: Default::default(),
            volume_db: 0.0,
            make,
            opened_at: None,
            first_frame: None,
            releasing: Vec::new(),
            time: TimeBase::default(),
            audio: AudioState::default(),
            tools,
            wake,
            header: None,
            media: None,
            probe_failed: false,
            measure: None,
            scan_applied: false,
            report: None,
            drops: DropLog::default(),
            seek_sent: false,
            epoch: std::time::Instant::now(),
            transient: Vec::new(),
            range: Range::default(),
            range_loudness: RangeLoudness::default(),
            live: LiveCtx {
                capture: Arc::new(live::SystemCapture),
                access: Arc::new(live::NoAccess),
                waiting: None,
                listing: None,
                factory: None,
                devices: live::empty_devices(),
                list_failed: false,
                scan: None,
                scanned: None,
                current: None,
                memory: Memory::default(),
                video_fault: None,
                clock: LiveClock::system(),
                stream: None,
                stream_opened: None,
                stream_factory: None,
                ndi: None,
                ndi_sources: Vec::new(),
            },
            slow_decode: None,
            reading: Reading::default(),
            framing: None,
            color: ColorOverrides::default(),
            tag_probe: None,
            tag_sources: None,
            open_count: 0,
            file_generation: 0,
            generation: 0,
            view_cache: None,
            photo: PhotoCtx {
                reader: crate::photo::system_reader(),
                kind: None,
                header: None,
                facts: None,
            },
            captions: crate::captions::CaptionState::default(),
            captions_sent: None,
            cues: Default::default(),
            cues_asked: false,
            tracks: ActiveTracks::default(),
            measure_track: None,
        }
    }

    /// The clock of the live times. The default is the system time of day.
    pub fn with_live_clock(mut self, clock: LiveClock) -> Self {
        self.live.clock = clock;
        self
    }

    /// Who reads the header of a photo.
    pub fn with_photo_reader(mut self, reader: PhotoReader) -> Self {
        self.photo.reader = reader;
        self
    }

    /// The camera facts of the open photo, once read.
    pub fn photo(&self) -> Option<&anyplay_photo::PhotoFacts> {
        self.photo.facts.as_ref()
    }

    /// The camera side of the session: where the device lists come from and how a player is made.
    pub fn with_live(mut self, capture: Arc<dyn Capture>, factory: LiveFactory) -> Self {
        self.live.capture = capture;
        self.live.factory = Some(factory);
        self
    }

    /// How a network stream's player is made.
    pub fn with_streams(mut self, factory: StreamFactory) -> Self {
        self.live.stream_factory = Some(factory);
        self
    }

    /// Who answers the request for camera and microphone access.
    pub fn with_access(mut self, access: Arc<dyn Requester>) -> Self {
        self.live.access = access;
        self
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.state {
            State::Empty | State::Live(_) => None,
            State::Opening { path } | State::Ready { path } | State::Failed { path, .. } => {
                Some(path)
            }
        }
    }

    pub fn picture(&self) -> Option<PictureInfo> {
        self.player.as_deref().and_then(|p| p.picture())
    }

    /// The open file is a still image: one frame and no time line.
    pub fn is_still(&self) -> bool {
        self.photo.kind.is_some() || self.media.as_ref().is_some_and(MediaInfo::is_still)
    }

    /// A transport command. Only a Ready session takes one: before the first frame there is
    /// nothing to play, and after a failure there is no player. A still takes none.
    pub fn command(&mut self, cmd: Cmd, now: f64) {
        if matches!(cmd, Cmd::SeekTo(_) | Cmd::Scrub(_)) {
            self.seek_sent = true;
        }
        if matches!(self.state, State::Ready { .. })
            && !self.is_still()
            && let Some(p) = self.player.as_mut()
        {
            p.command(cmd, now);
            // A pause is not a stop that needs a check, and a play can end before the next poll.
            let t = p.transport();
            self.reading.forward_at = (t.playing && t.speed > 0.0).then_some(t.position);
        }
    }

    pub fn lut_status(&self) -> Option<anyplay_ui::model::LutStatus> {
        self.player.as_ref()?.lut_status()
    }

    /// Sets or removes the LUT of the picture on the running player.
    pub fn set_lut(&mut self, path: Option<&std::path::Path>) {
        if let Some(p) = self.player.as_mut() {
            p.set_lut(path);
        }
    }

    /// Puts `value` over one color tag. `None` is AUTO. Nothing writes to the file.
    pub fn override_color(&mut self, field: ColorField, value: Option<&'static str>) {
        if self.color_overrides().is_some() {
            self.color.set(field, value);
            self.send_color();
        }
    }

    /// Every color tag back to AUTO.
    pub fn color_auto(&mut self) {
        self.color = ColorOverrides::default();
        self.send_color();
    }

    fn send_color(&mut self) {
        if let Some(p) = self.player.as_mut() {
            p.set_color(&self.color);
        }
    }

    /// The overrides, or `None` when the picture takes none: there is no picture yet, or it is a
    /// developed photo, which has its color from the develop and not from tags.
    pub fn color_overrides(&self) -> Option<ColorOverrides> {
        let picture = self.report.is_some() && self.photo.kind.is_none();
        (picture || self.color.any()).then_some(self.color)
    }

    /// The matrix and the range that the picture is read with, for the scopes and the view aids:
    /// the operator's, else what the player decided, else the tag of the header.
    pub fn signal(&self) -> (Option<&str>, Option<&str>) {
        // mpv shows the first video track.
        let tags = self
            .media
            .as_ref()
            .and_then(|m| m.video_tracks().next())
            .and_then(|t| t.video());
        let used = self.report.as_ref().map(|r| &r.color);
        let matrix = used
            .and_then(|c| c.matrix.as_deref())
            .or(tags.and_then(|v| v.color_space.as_deref()));
        let range = used
            .and_then(|c| c.range.as_deref())
            .or(tags.and_then(|v| v.color_range.as_deref()));
        let over = self.color.for_picture(matrix);
        (over.matrix.or(matrix), over.range.or(range))
    }

    /// Zoom and pan of the picture. Takes effect on the next frame that mpv draws.
    pub fn set_framing(&mut self, zoom: f64, center: (f64, f64)) {
        self.framing = Some((zoom, center));
        if let Some(p) = self.player.as_mut() {
            p.set_framing(zoom, center);
        }
    }

    pub fn range(&self) -> Range {
        self.range
    }

    /// Runs the IN and OUT actions. Only a file that plays has a range. Returns true when
    /// `action` is one of them.
    pub fn range_action(&mut self, action: &Action) -> bool {
        let is_range = matches!(
            action,
            Action::MarkIn
                | Action::MarkOut
                | Action::SetIn(_)
                | Action::SetOut(_)
                | Action::ClearIn
                | Action::ClearOut
                | Action::ClearRange
                | Action::ToggleLoop
        );
        if !is_range || !matches!(self.state, State::Ready { .. }) {
            return is_range;
        }
        let st = self.transport();
        let (before, d) = (self.range, st.duration);
        match action {
            Action::MarkIn => self.range.set_in(st.position, d),
            Action::MarkOut => self.range.set_out(st.position, d),
            Action::SetIn(t) => self.range.set_in(*t, d),
            Action::SetOut(t) => self.range.set_out(*t, d),
            Action::ClearIn => self.range.clear_in(),
            Action::ClearOut => self.range.clear_out(),
            Action::ClearRange => self.range.clear(),
            Action::ToggleLoop => self.range.toggle_loop(),
            _ => {}
        }
        if self.range != before {
            self.command(Cmd::SetLoop(self.range.loop_bounds(d)), 0.0);
        }
        true
    }

    /// Call before each `poll`, so that a new player knows it too.
    pub fn set_hidden(&mut self, hidden: bool) {
        if let Some(p) = self.player.as_mut() {
            p.set_hidden(hidden);
        }
    }

    /// True when the meters moved, so the window should repaint soon.
    pub fn tick(&mut self, now: f64) -> bool {
        if matches!(
            self.state,
            State::Ready { .. } | State::Live(LiveState::Ready)
        ) && let Some(p) = self.player.as_mut()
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

    pub fn set_ballistics(&mut self, ballistics: anyplay_meters::model::Ballistics) {
        self.ballistics = ballistics;
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::SetBallistics(ballistics));
        }
    }

    /// Every new player starts with the digital peak rules, so it only needs a command for another choice.
    fn install(&mut self, mut player: Box<dyn Player>) {
        if self.ballistics != Default::default() {
            player.audio_command(AudioCmd::SetBallistics(self.ballistics));
        }
        // The GOP belongs to one file: not known until ANALYZE scans this one.
        player.set_gop(None);
        // A new core starts at full volume.
        if self.volume_db != 0.0 {
            player.audio_command(AudioCmd::SetVolume(self.volume_db));
        }
        if let Some((zoom, center)) = self.framing {
            player.set_framing(zoom, center);
        }
        if self.color.any() {
            player.set_color(&self.color);
        }
        self.player = Some(player);
    }

    pub fn open_count(&self) -> u64 {
        self.open_count
    }

    /// The picture of a new open starts at fit (SPEC 7.1) and with the color tags at AUTO.
    fn count_open(&mut self) {
        self.open_count += 1;
        self.framing = None;
        self.color = ColorOverrides::default();
    }

    pub fn toggle_solo(&mut self, n: usize) {
        let m = self.audio.toggle_solo(n);
        self.send_monitor(m);
    }

    pub fn toggle_mute(&mut self, n: usize) {
        let m = self.audio.toggle_mute(n);
        self.send_monitor(m);
    }

    pub fn cycle_route(&mut self, n: usize) {
        let m = self.audio.cycle_route(n);
        self.send_monitor(m);
    }

    /// The listening volume in dB. 0 at every launch and for every file: it is never saved.
    pub fn volume_db(&self) -> f32 {
        self.volume_db
    }

    /// The volume fader. Clamped to the range OFF to 0 dB, so monitoring never adds gain.
    pub fn set_volume(&mut self, db: f32) {
        let floor = anyplay_ui::model::VOLUME_OFF_DB;
        self.volume_db = if db.is_nan() {
            0.0
        } else {
            db.clamp(floor, 0.0)
        };
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::SetVolume(self.volume_db));
        }
    }

    /// RESET: peaks, clips, audio fault times, the latched true peak and the monitor patching.
    /// Faults from other sources and the volume stay.
    pub fn reset_meters(&mut self) {
        let monitor = self.audio.reset_monitor();
        self.send_monitor(monitor);
        self.audio.reset();
        self.drops.reset();
        self.range_loudness = RangeLoudness::default();
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::RestartLoudness);
            p.audio_command(AudioCmd::Reset);
        }
    }

    /// A click on a latched channel (`Some(n)` from 1), or Shift+click (`None`): clears the clip
    /// latch and the CH n CLIP alarm only. Solo, mute, routes, loudness and volume stay.
    pub fn clear_clip(&mut self, channel: Option<usize>) {
        self.audio.clear_clip(channel);
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::ClearClip(channel.map(|n| n as u32)));
        }
    }

    /// The meters, the loudness cells and the audio faults for the view model.
    pub fn audio_view(&mut self, limit_dbtp: f32) -> AudioView {
        let mut view = self.meters_view(limit_dbtp);
        if self.player.as_ref().is_some_and(|p| p.no_audio_output()) {
            view.faults.push(Fault::new(FaultKind::NoAudioOutput));
        }
        if !self.is_live() {
            view.audio.active_track = self.tracks.pick();
            view.audio.track_choices = self
                .media
                .as_ref()
                .map(crate::audio_track::track_choices)
                .unwrap_or_default();
        }
        view
    }

    /// The active audio track: `None` with no audio and in live mode.
    pub fn active_track(&self) -> Option<anyplay_ui::model::ActiveTrack> {
        self.tracks.pick()
    }

    /// A press in the AUDIO TRACK list or on a track heading. The playhead, pause state, speed
    /// and IN and OUT stay; the meters, loudness, routes, mute and solo start again (SPEC 6.1).
    /// Refused in live mode and while ANALYZE runs. `Ok(false)` when the track is active already.
    pub fn pick_audio_track(
        &mut self,
        pick: anyplay_ui::model::ActiveTrack,
    ) -> Result<bool, Refused> {
        let job = self.measure.as_ref().is_some_and(|m| m.view().running);
        if !self.tracks.set(pick, self.is_live(), job)? {
            return Ok(false);
        }
        let position = self.transport().position;
        self.audio.change_track(pick, position);
        // Integrated loudness and true peak count from the playhead again.
        self.range_loudness = RangeLoudness::default();
        if let Some(p) = self.player.as_mut() {
            p.audio_command(AudioCmd::SetTrack(pick));
        }
        Ok(true)
    }

    /// Key T: the next track of the list, ALL TRACKS after the last, then the first again.
    pub fn next_audio_track(&mut self) -> Result<bool, Refused> {
        match self.tracks.next() {
            Some(pick) => self.pick_audio_track(pick),
            None => Err(Refused::NotAChoice),
        }
    }

    fn meters_view(&mut self, limit_dbtp: f32) -> AudioView {
        let t = self.transport();
        let Some(snap) = self.player.as_ref().and_then(|p| p.audio()) else {
            return AudioView::none();
        };
        let live = self.is_live();
        // One clock for every live time: the meters stamp frames with the stream time of the
        // device, and the position counts since the first frame. Both go onto the clock here.
        let (snap, position) = if live {
            let mut snap = snap;
            if let Some(pts) = self.player.as_ref().and_then(|p| p.audio_pts()) {
                self.live.clock.anchor(pts, t.position);
            }
            self.live.clock.localize(&mut snap);
            (snap, self.live.clock.at_position(t.position))
        } else {
            (snap, t.position)
        };
        let mut view = self.audio.view(&snap, limit_dbtp, position);
        view.audio.volume_db = self.volume_db;
        let span = self.range.is_set().then(|| Span {
            start: self.range.start(),
            end: self.range.end(t.duration),
        });
        let step = self.range_loudness.step(span, t.position);
        if step.restart_graph
            && let Some(p) = self.player.as_mut()
        {
            p.audio_command(AudioCmd::RestartLoudness);
        }
        let shown = self.range_loudness.gate(Gated {
            integrated_lufs: view.loudness.integrated_lufs,
            true_peak_dbtp: view.loudness.true_peak_dbtp,
        });
        view.loudness.integrated_lufs = shown.integrated_lufs;
        view.loudness.true_peak_dbtp = shown.true_peak_dbtp;
        view.loudness.counted_from = self.range_loudness.from().map(|from| {
            if live {
                self.live.clock.at_position(from)
            } else {
                from
            }
        });
        // The player also starts to count at a change of the routes. The sound is not exactly at
        // the playhead, so a start near the playhead's own keeps the time of the frame.
        const SAME_START_S: f64 = 0.2;
        // In live mode the first meter value ties the stream time to the clock.
        let counted = (self.player.as_ref())
            .filter(|p| !live || p.audio_pts().is_some())
            .and_then(|p| p.loudness_from());
        if let (None, Some(start), Some(from)) = (span, counted, view.loudness.counted_from) {
            let start = if live {
                self.live.clock.at_stream(start)
            } else {
                start
            };
            if (start - from).abs() > SAME_START_S {
                view.loudness.counted_from = Some(start);
            }
        }
        view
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
        self.color = ColorOverrides::default();
        self.live.stream = None;
        self.live.ndi = None;
        self.live.current = None;
        self.live.video_fault = None;
        self.state = State::Empty;
    }

    /// The probe, the jobs and what they gave belong to one file.
    fn forget_file(&mut self) {
        self.header = None;
        self.tag_probe = None;
        self.photo.header = None;
        self.photo.kind = None;
        self.measure = None;
        self.drop_results();
    }

    /// Step 5 of the release steps: what the probe and the jobs gave.
    fn drop_results(&mut self) {
        self.file_generation += 1;
        self.slow_decode = None;
        self.media = None;
        self.tag_sources = None;
        self.photo.facts = None;
        self.probe_failed = false;
        self.scan_applied = false;
        self.report = None;
        self.drops.reset();
    }

    fn release(&mut self) {
        self.range.clear();
        self.live.waiting = None;
        self.live.listing = None;
        self.live.clock.stop();
        self.opened_at = None;
        // Dropping the probe and the jobs kills their children and waits for them.
        let (header, measure) = (self.header.take(), self.measure.take());
        let tag_probe = self.tag_probe.take();
        // A read of a slow or lost share can take minutes, so the window does not wait for it.
        let photo_header = self.photo.header.take();
        self.releasing
            .extend(photo_header.and_then(PhotoHeader::into_thread));
        let reading = std::mem::take(&mut self.reading);
        self.releasing.extend(reading.check.and_then(|c| c.thread));
        let cues = std::mem::take(&mut self.cues);
        self.cues_asked = false;
        let player = self.player.take();
        let handle = crate::release::run(
            move || {
                drop(header);
                drop(tag_probe);
                drop(measure);
                drop(cues);
            },
            player,
            || self.drop_results(),
        );
        self.releasing.extend(handle);
    }

    /// Opens `path`. An open session is released first.
    pub fn open(&mut self, path: &Path) {
        self.release();
        self.count_open();
        self.captions = crate::captions::CaptionState::default();
        self.captions_sent = None;
        self.tracks = ActiveTracks::default();
        self.first_frame = None;
        self.time = TimeBase::default();
        self.audio.clear();
        self.forget_file();
        self.transient.clear();
        self.live.stream = None;
        self.live.current = None;
        self.live.video_fault = None;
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
        // A file that cannot be read was caught by `classify`, so an error here is no photo.
        self.photo.kind = anyplay_photo::kind(&path).ok().flatten();
        match player.load(&path) {
            Ok(()) => {
                self.install(player);
                if self.photo.kind.is_some() {
                    // A photo has no ffprobe: its header comes from LibRaw or libheif.
                    self.photo.header = Some(PhotoHeader::start(
                        self.photo.reader.clone(),
                        path.clone(),
                        self.wake.clone(),
                    ));
                } else {
                    // The first child of an open (SPEC 4.1). The picture does not wait for it.
                    self.header = Some(HeaderProbe::start(
                        self.tools.clone(),
                        path.clone(),
                        self.wake.clone(),
                    ));
                }
                self.opened_at = Some(Instant::now());
                self.state = State::Opening { path };
            }
            Err(e) => {
                self.install(player);
                self.fail(path, Failure::new(FailKind::CannotPlay, e));
            }
        }
    }

    /// SPEC 2: the tabs keep the header probe after a failure, so a probe that has not answered
    /// keeps running. Close and the next open release it.
    fn fail(&mut self, path: PathBuf, failure: Failure) {
        let (header, media) = (self.header.take(), self.media.take());
        let probe_failed = self.probe_failed;
        let (tag_probe, tag_sources) = (self.tag_probe.take(), self.tag_sources.take());
        self.release();
        // No picture is left to put a value on.
        self.color = ColorOverrides::default();
        self.header = header;
        self.media = media;
        self.probe_failed = probe_failed;
        self.tag_probe = tag_probe;
        self.tag_sources = tag_sources;
        self.state = State::Failed { path, failure };
    }

    /// A file that is still opening fails when its decoder fails on every frame, or when no
    /// picture comes in `NO_PICTURE_WAIT`. Photos develop on their own thread and are not timed.
    fn check_opening(&mut self, now: Instant) -> bool {
        let State::Opening { path } = &self.state else {
            return false;
        };
        let path = path.clone();
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        let decode_faults = player
            .faults()
            .iter()
            .filter(|f| f.kind == faults::PlayerFaultKind::Decode)
            .count();
        let codec = self
            .media
            .as_ref()
            .and_then(|m| m.video_tracks().next())
            .and_then(|t| t.codec_name.clone());
        let reason = if decode_faults >= DECODE_FAIL_FRAMES {
            match codec {
                Some(c) => format!("the {c} decoder failed on {decode_faults} frames"),
                None => format!("the video decoder failed on {decode_faults} frames"),
            }
        } else if self.photo.kind.is_none()
            && self.opened_at.is_some_and(|t| now - t >= NO_PICTURE_WAIT)
        {
            format!("no picture after {} s", NO_PICTURE_WAIT.as_secs())
        } else {
            return false;
        };
        self.fail(path, Failure::new(FailKind::CannotPlay, reason));
        true
    }

    /// A play that stops or wraps before its end, or a read fault, can be a file that cannot be
    /// read any more, or a cut or damaged file. A read of the file tells which.
    fn check_reading(&mut self) -> bool {
        let State::Ready { path } = &self.state else {
            return false;
        };
        let path = path.clone();
        match self.reading.check.as_ref().map(|c| c.rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                let check = self.reading.check.take();
                self.releasing.extend(check.and_then(|c| c.thread));
                if let Ok(Err(e)) = answer {
                    self.fail(path, Failure::new(FailKind::CannotRead, e.to_string()));
                    return true;
                }
            }
        }
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        let t = player.transport();
        let read_faults = player
            .faults()
            .iter()
            .filter(|f| f.kind == faults::PlayerFaultKind::Read)
            .count();
        let forward_at = (t.playing && t.speed > 0.0).then_some(t.position);
        let before = std::mem::replace(&mut self.reading.forward_at, forward_at);
        let stopped_early = before.is_some()
            && !t.playing
            && (t.duration <= 0.0 || t.position < t.duration - END_SLACK_S);
        // With LOOP on, the transport goes to IN at the end of the file, wherever that comes.
        let wrapped_early = match (before, forward_at, self.range.loop_bounds(t.duration)) {
            (Some(from), Some(to), Some((_, out))) => {
                to < from - END_SLACK_S && from < out - END_SLACK_S
            }
            _ => false,
        };
        self.reading.doubt |= stopped_early || wrapped_early || read_faults > self.reading.faults;
        self.reading.faults = read_faults;
        if self.reading.doubt && self.reading.check.is_none() {
            self.reading.doubt = false;
            let at = before.unwrap_or(t.position);
            let share = if t.duration > 0.0 {
                (at / t.duration).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.reading.check = Some(ReadCheck::start(
                path,
                player.file_position(),
                share,
                self.wake.clone(),
            ));
        }
        false
    }

    /// How long until `poll` must run again with no event: while a file opens, and during a
    /// stream, as one with no data sends none.
    pub fn opening_deadline(&self, now: Instant) -> Option<Duration> {
        if self.live.stream.is_some() {
            return Some(Duration::from_secs(1));
        }
        match (&self.state, self.opened_at) {
            (State::Opening { .. }, Some(t)) if self.photo.kind.is_none() => {
                Some((t + NO_PICTURE_WAIT).saturating_duration_since(now))
            }
            _ => None,
        }
    }

    /// Reads the player's events and moves the state. Returns true when the state changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = self.poll_info();
        changed |= self.poll_access();
        changed |= self.poll_listing();
        changed |= self.poll_scan();
        changed |= self.cues.poll();
        changed |= self.poll_player();
        changed |= self.poll_ndi();
        self.sync_first_frame();
        changed |= self.check_reading();
        changed | self.check_opening(Instant::now())
    }

    fn poll_player(&mut self) -> bool {
        let mut changed = false;
        let Some(player) = self.player.as_mut() else {
            return changed;
        };
        let events = player.poll();
        for ev in events {
            if let State::Live(phase) = &self.state {
                match (ev, phase) {
                    (PlayerEvent::FirstFrame, LiveState::Opening) => {
                        self.first_frame = self.opened_at.map(|t| t.elapsed());
                        // The player position counts from this frame, so the clock does.
                        let clock = self.stream_clock();
                        self.live
                            .clock
                            .start(self.live.stream.is_some().then_some(clock));
                        self.state = State::Live(LiveState::Ready);
                        // A stream that connects again has a new player with the default mix.
                        self.send_monitor(self.audio.monitor().cloned());
                        if let Some(s) = self.live.stream.as_mut() {
                            s.playing(clock);
                        }
                        changed = true;
                    }
                    (PlayerEvent::LiveFailed(e), LiveState::Opening | LiveState::Ready)
                        if self.live.stream.is_some() =>
                    {
                        self.stream_lost(e.to_string(), Instant::now());
                        changed = true;
                        break;
                    }
                    (PlayerEvent::LiveFailed(e), LiveState::Opening)
                        if self.audio_can_run_alone(&e) =>
                    {
                        self.fall_back_to_audio(e);
                        changed = true;
                        break;
                    }
                    (PlayerEvent::LiveFailed(e), LiveState::Opening | LiveState::Ready) => {
                        self.fail_live(e);
                        changed = true;
                        break;
                    }
                    _ => {}
                }
                continue;
            }
            let Some(path) = self.path().map(Path::to_path_buf) else {
                break;
            };
            match (ev, &self.state) {
                (PlayerEvent::FirstFrame, State::Opening { .. }) => {
                    self.first_frame = self.opened_at.map(|t| t.elapsed());
                    self.set_file_rate();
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

    /// Seconds of the container that the player calls 0. mpv and ffprobe can differ here: in
    /// Matroska mpv takes the first block, which need not be the earliest one.
    fn clock_base(&self) -> f64 {
        self.player
            .as_ref()
            .and_then(|p| p.start_time())
            .or_else(|| self.media.as_ref()?.container.start_time_secs)
            .unwrap_or(0.0)
    }

    /// Frame 0 in player time, for the readout. The scan knows it exactly; until then it is the
    /// header's start of the picture track, so ANALYZE does not move the readout.
    fn sync_first_frame(&mut self) {
        if self.is_live() {
            return;
        }
        let scanned = self
            .time
            .scan_times
            .as_ref()
            .and_then(|t| t.first().copied());
        let first = scanned.or_else(|| self.header_first_frame()).unwrap_or(0.0);
        if first != self.time.first_frame_secs {
            self.time.first_frame_secs = first;
            if let Some(p) = self.player.as_mut() {
                p.set_first_frame(first);
            }
        }
    }

    fn header_first_frame(&self) -> Option<f64> {
        let media = self.media.as_ref()?;
        let start = media.picture_tracks().next()?.start_time_secs?;
        let no_start = media.container.start_time_secs == Some(start);
        let shown = self.player.as_ref().and_then(|p| p.first_position());
        let shown = shown.filter(|at| no_start && *at >= HEADER_REACH_S);
        Some(shown.unwrap_or(start - self.clock_base()))
    }

    /// The first frame and the header probe come in either order, so each of them calls this.
    fn set_file_rate(&mut self) {
        let base = self
            .media
            .as_ref()
            .and_then(|m| m.video_tracks().find_map(|t| t.video()))
            .and_then(|v| v.r_frame_rate);
        if let Some(fps) = self.player.as_ref().and_then(|p| p.frame_rate()) {
            self.time.rate = file_rate(fps, base);
        }
    }

    /// The header probe's answer and the job results move the timebase and the tabs.
    fn poll_info(&mut self) -> bool {
        let mut changed = false;
        if let Some(h) = self.photo.header.as_mut()
            && let Some(result) = h.poll()
        {
            let header = self.photo.header.take();
            self.releasing
                .extend(header.and_then(PhotoHeader::into_thread));
            changed = true;
            self.file_generation += 1;
            match result {
                Ok(facts) => self.photo.facts = Some(facts),
                Err(reason) => {
                    if let Some(path) = self.path().map(Path::to_path_buf) {
                        self.fail(path, Failure::new(FailKind::CannotPlay, reason));
                    }
                }
            }
        }
        if let Some(h) = self.header.as_mut()
            && let Some(result) = h.poll()
        {
            self.header = None;
            changed = true;
            self.file_generation += 1;
            match result {
                Ok(media) => {
                    self.time.start = start_timecode(&media);
                    self.time.vfr = info::vfr(Some(&media), None);
                    if crate::video::media_has_alpha(&media)
                        && let Some(p) = self.player.as_mut()
                    {
                        p.keep_alpha();
                    }
                    if let Some(reason) = faults::missing_decoder(&media)
                        && !matches!(self.state, State::Failed { .. })
                        && let Some(path) = self.path().map(Path::to_path_buf)
                    {
                        // mpv would play the sound over a blank picture, or the picture with no sound.
                        self.fail(path, Failure::new(FailKind::CannotPlay, reason));
                    }
                    self.tracks = ActiveTracks::for_file(&TrackFacts::of(&media));
                    self.audio.set_active(self.tracks.pick());
                    if let (Some(pick), Some(p)) = (self.tracks.pick(), self.player.as_mut()) {
                        p.audio_command(AudioCmd::SetTrack(pick));
                    }
                    if anyplay_probe::has_two_tag_places(&media)
                        && let Some(path) = self.path().map(Path::to_path_buf)
                    {
                        // The first picture only, and only where the tags can disagree.
                        self.tag_probe =
                            Some(TagProbe::start(self.tools.clone(), path, self.wake.clone()));
                    }
                    // SPEC 2: the tabs still show the header probe after this failure.
                    self.media = Some(media);
                    self.set_file_rate();
                }
                Err(_) => self.probe_failed = true,
            }
        }
        if let Some(p) = self.tag_probe.as_mut()
            && let Some(result) = p.poll()
        {
            self.tag_probe = None;
            // A read that failed says nothing, so there is no caution from it.
            if let Ok(Some(sources)) = result {
                self.tag_sources = Some(sources);
                self.file_generation += 1;
                changed = true;
            }
        }
        if !self.scan_applied
            && let Some(scan) = self.measure.as_ref().and_then(|m| m.view().packets)
        {
            self.scan_applied = true;
            changed = true;
            self.time.vfr = info::vfr(self.media.as_ref(), Some(&scan));
            let base = self.clock_base();
            let video = scan.video_tracks().next().and_then(|t| t.video.as_ref());
            if let Some(p) = self.player.as_mut() {
                p.set_gop(video.and_then(gop_secs));
            }
            if let Some(v) = video
                && !v.frame_times.is_empty()
            {
                self.time.scan_times =
                    Some(Arc::new(v.frame_times.iter().map(|t| t - base).collect()));
            }
        }
        changed
    }

    /// The caption tracks: mpv's list once it has one, else the header's, numbered as mpv will.
    pub fn caption_tracks(&self) -> Vec<anyplay_probe::CaptionTrack> {
        if self.is_live() {
            return Vec::new();
        }
        let from_player = self
            .player
            .as_ref()
            .map(|p| p.caption_tracks())
            .unwrap_or_default();
        if !from_player.is_empty() {
            return from_player;
        }
        self.media
            .as_ref()
            .map(|m| crate::captions::header_as_mpv(anyplay_probe::caption_tracks(m)))
            .unwrap_or_default()
    }

    /// Reads the tracks and sends a changed choice to the player.
    fn sync_captions(&mut self) {
        let ids = self.caption_tracks().iter().map(|t| t.id).collect();
        self.captions.set_tracks(ids);
        let want = self.captions.mpv();
        if self.captions_sent != Some(want)
            && let Some(p) = self.player.as_mut()
        {
            p.set_captions(want.0, want.1);
            // A new track can seek to the frame on screen: a drop from it is not a fault.
            self.seek_sent = true;
            self.captions_sent = Some(want);
        }
    }

    pub fn toggle_captions(&mut self) {
        let live = self.is_live();
        self.captions.toggle(live);
        self.sync_captions();
    }

    pub fn next_caption_track(&mut self) {
        let live = self.is_live();
        self.sync_captions();
        self.captions.next(live);
        self.sync_captions();
    }

    pub fn show_captions(&mut self, on: bool) {
        let live = self.is_live();
        self.captions.set_show(on, live);
        self.sync_captions();
    }

    pub fn select_caption_track(&mut self, sid: u32) {
        let live = self.is_live();
        self.sync_captions();
        self.captions.select(sid, live);
        self.sync_captions();
    }

    /// OPEN CAPTION FILE: the file becomes a track and shows.
    pub fn add_captions(&mut self, path: &Path) -> Result<(), String> {
        if self.is_live() {
            return Err("live mode has no captions".into());
        }
        let p = self.player.as_mut().ok_or("no file is open")?;
        p.add_captions(path)?;
        self.sync_captions();
        if let Some(last) = self.captions.tracks().last().copied() {
            self.captions.select(last, false);
            self.sync_captions();
        }
        Ok(())
    }

    /// The style of the CAPTIONS settings goes to the running player.
    pub fn set_caption_style(&mut self, options: &[(String, String)]) {
        if let Some(p) = self.player.as_mut() {
            p.set_caption_style(options);
        }
    }

    /// The text of the cue on screen now.
    pub fn caption_text(&self) -> Option<String> {
        self.player.as_ref()?.caption_text()
    }

    pub fn caption_state(&self) -> &crate::captions::CaptionState {
        &self.captions
    }

    /// The operator opened the CAPTIONS tab, or picked a track while it shows: the cues of an
    /// embedded track may be read from now to the next open.
    pub fn ask_cues(&mut self) {
        self.cues_asked = true;
        self.cues.retry();
    }

    /// CANCEL on the tab: ends the read, and waits for the operator to ask again.
    pub fn cancel_cues(&mut self) {
        self.cues_asked = false;
        self.cues.cancel();
    }

    /// What the CAPTIONS tab lists: the cues of the selected track, also while captions are off.
    /// `shows` starts the job. A sidecar is a small text file and reads at once; a track in the
    /// file needs the whole file, so it waits for `ask_cues`.
    pub fn cue_list(&mut self, shows: bool) -> CueList {
        if self.is_live() {
            return CueList::Live;
        }
        self.sync_captions();
        let tracks = self.caption_tracks();
        let Some(track) = self
            .captions
            .mpv()
            .0
            .and_then(|sid| tracks.iter().find(|t| t.id == sid))
        else {
            return CueList::NoCaptions;
        };
        let Some(format) = track.format else {
            return CueList::NotSupported;
        };
        if format.is_bitmap() {
            return CueList::Bitmap;
        }
        if !anyplay_probe::has_cue_text(format) {
            return CueList::Embedded;
        }
        let (source, base) = match (&track.path, track.stream, self.path()) {
            // A sidecar counts from its own zero, as the player shows it.
            (Some(sidecar), _, _) => (
                CueSource {
                    file: sidecar.into(),
                    stream: None,
                },
                0.0,
            ),
            (None, Some(stream), Some(file)) => (
                CueSource {
                    file: file.to_path_buf(),
                    stream: Some(stream),
                },
                // ffprobe gives container times; playback counts from the container start.
                self.media
                    .as_ref()
                    .and_then(|m| m.container.start_time_secs)
                    .unwrap_or(0.0),
            ),
            _ => return CueList::Embedded,
        };
        if let Some(list) = self.cues.get(&source) {
            return list;
        }
        let sidecar = source.stream.is_none();
        if !shows || !(sidecar || self.cues_asked) {
            return CueList::NotRead;
        }
        // The start time of the file comes with the header probe.
        if !sidecar && self.media.is_none() && !self.probe_failed {
            return CueList::Reading;
        }
        self.cues
            .start(self.tools.clone(), source, format, base, self.wake.clone());
        CueList::Reading
    }

    /// The CAPTIONS section and the CC tag. `timecode` makes file timecode from container seconds.
    pub fn caption_view(
        &mut self,
        timecode: &dyn Fn(f64) -> String,
    ) -> (CaptionsView, Option<FactTag>) {
        let live = self.is_live();
        self.sync_captions();
        let tracks = self.caption_tracks();
        // A range result does not give the cues of the whole file.
        let packets = self
            .measure
            .as_ref()
            .map(Measure::view)
            .filter(|m| m.range.is_none())
            .and_then(|m| m.packets);
        let view =
            crate::captions::view(&self.captions, &tracks, packets.as_deref(), live, timecode);
        (view, crate::captions::cc_tag(&tracks, live))
    }

    /// ANALYZE FILE. Runs the jobs again if there are results. Needs the header probe's answer:
    /// its duration and audio tracks.
    pub fn measure_file(&mut self) {
        self.start_measure(None);
    }

    /// ANALYZE RANGE: the same jobs over IN to OUT. Needs a range that has a length. The results
    /// do not feed the time base, because one range cannot give the exact frame times of the file.
    pub fn measure_range(&mut self) {
        let range = self.range;
        let duration = self.transport().duration;
        let (start, end) = (range.start(), range.end(duration));
        if range.is_set() && end > start {
            self.start_measure(Some((start, end)));
        }
    }

    fn start_measure(&mut self, range: Option<(f64, f64)>) {
        let (Some(media), Some(path)) = (self.media.as_ref(), self.path().map(Path::to_path_buf))
        else {
            return;
        };
        if !matches!(self.state, State::Ready { .. }) {
            return;
        }
        // The scan measures a plain pair; a wider mix has no scan value yet.
        let pair = self.audio.monitor().and_then(|m| m.pair());
        self.measure = None;
        self.scan_applied = range.is_some();
        // The scan measures the active track, so its results answer for that track only.
        let tracks = crate::audio_track::tracks_for(
            &crate::measure::audio_tracks(media),
            self.tracks.pick(),
        );
        self.measure_track = self.tracks.pick();
        self.measure = Some(Measure::start_on(
            self.tools.clone(),
            &path,
            media,
            tracks,
            pair,
            range,
            self.wake.clone(),
        ));
    }

    /// CANCEL: both children die and the results of this run are dropped.
    pub fn cancel_measure(&mut self) {
        self.measure = None;
        self.scan_applied = false;
    }

    /// The jobs of the last ANALYZE FILE: how many started.
    pub fn measure_job_count(&self) -> usize {
        self.measure.as_ref().map_or(0, Measure::job_count)
    }

    /// A fault from the UI that goes away after `TRANSIENT_FAULT`, or at the next open.
    pub fn note_fault(&mut self, kind: FaultKind, now: Instant) {
        self.transient.retain(|(k, _)| *k != kind);
        self.transient.push((kind, now));
    }

    pub fn has_transient(&self) -> bool {
        !self.transient.is_empty()
    }

    /// The transient faults that have not expired at `now`.
    pub fn transient_faults(&mut self, now: Instant) -> Vec<Fault> {
        self.transient
            .retain(|(_, at)| now.duration_since(*at) < TRANSIENT_FAULT);
        self.transient
            .iter()
            .map(|(k, _)| Fault::new(k.clone()))
            .collect()
    }

    /// Frames the player dropped since the last RESET, for the trace log.
    pub fn dropped_frames(&self) -> u64 {
        self.player.as_ref().map_or(0, |p| p.dropped_frames())
    }

    pub fn media(&self) -> Option<&MediaInfo> {
        self.media.as_ref()
    }

    /// The video track has an alpha plane that the picture shows (SPEC 7.15): the header probe
    /// found one, and the decoder did not drop it.
    pub fn has_alpha(&self) -> bool {
        self.media
            .as_ref()
            .is_some_and(crate::video::media_has_alpha)
            && !self.alpha_not_decoded()
    }

    /// The probe found an alpha plane, but the decoder gave a picture format without one, as a
    /// decoder that cannot read the alpha of a file does. The picture then shows opaque.
    pub fn alpha_not_decoded(&self) -> bool {
        let probed = self
            .media
            .as_ref()
            .is_some_and(crate::video::media_has_alpha);
        probed
            && self
                .report
                .as_ref()
                .and_then(|r| r.pixel_format.as_deref())
                .is_some_and(|f| !crate::video::pix_fmt_has_alpha(f))
    }

    /// The file's part of the view model, and the faults that do not come from the meters.
    pub fn file_view(&mut self) -> FileView {
        let mut view = self.position_view();
        if self.is_live() {
            // After the cache, which can hold a view from before the clock ran.
            let clock = &self.live.clock;
            for e in &mut view.events {
                e.start = clock.at_position(e.start);
                e.end = e.end.map(|t| clock.at_position(t));
            }
            for f in &mut view.faults {
                f.first_time = f.first_time.map(|t| clock.at_position(t));
            }
            for m in &mut view.marks {
                m.seconds = clock.at_position(m.seconds);
            }
        }
        view
    }

    /// `file_view` with every time as the player position.
    fn position_view(&mut self) -> FileView {
        let position = self.transport().position;
        let (report, dropped, player_faults, live_rate) = match self.player.as_mut() {
            Some(p) => (
                p.video_report(),
                p.dropped_frames(),
                p.faults(),
                p.live_rate(),
            ),
            None => (None, 0, Vec::new(), None),
        };
        if report.is_some() {
            self.report = report;
        }
        let seeking = std::mem::take(&mut self.seek_sent);
        let now = self.epoch.elapsed().as_secs_f64();
        self.drops.observe_at(dropped, position, seeking, now);
        // Only plain play at 1x compares with the file's rate.
        let average = self.player.as_ref().and_then(|p| p.frame_rate());
        if let (Some(r), Some(fps)) = (live_rate, average)
            && r.slow
            && self.transport().speed == 1.0
        {
            let lowest = self
                .slow_decode
                .map_or(r.measured, |(m, _)| m.min(r.measured));
            self.slow_decode = Some((lowest, fps));
        }
        let ext = self
            .path()
            .and_then(|p| p.extension())
            .map(|e| e.to_string_lossy().into_owned());
        let m = self.measure.as_ref().map(Measure::view);
        let pair = self
            .audio
            .monitor()
            .and_then(|m| m.pair())
            .unwrap_or((1, 2));
        let inputs = ViewInputs {
            file: self.file_generation,
            slow_decode: self.slow_decode,
            report: self.report.clone(),
            overrides: self.color_overrides(),
            dropped,
            player_faults,
            live_rate,
            pair,
            measure: m.as_ref().map(MeasureKey::of),
            active_track: self.tracks.pick(),
            analyzed_track: m.as_ref().and(self.measure_track),
        };
        if let Some((old, drops, view)) = &self.view_cache
            && *old == inputs
            && drops == self.drops.events()
        {
            return view.clone();
        }
        self.generation += 1;
        let player_faults = &inputs.player_faults;
        let packets = m.as_ref().and_then(|m| m.packets.clone());
        let loudness = m.as_ref().and_then(|m| m.loudness.clone());
        let analyzed_range = m.as_ref().and_then(|m| m.range);
        let file_gaps = packets
            .as_deref()
            .map(faults::video_gaps)
            .unwrap_or_default();
        let facts = Facts {
            media: self.media.as_ref(),
            probe_failed: self.probe_failed,
            report: self.report.as_ref(),
            player_dropped_frames: dropped,
            live_rate,
            scan: packets.as_deref(),
            crop: m.as_ref().and_then(|m| m.active_picture),
            loudness: loudness.as_deref(),
            pair,
            extension: ext.as_deref(),
            active_track: self.tracks.pick(),
            analyzed_track: m.as_ref().and(self.measure_track),
            tag_sources: self.tag_sources.as_ref(),
            overrides: inputs.overrides,
        };
        // A camera has no header. Its COLOR cell says ASSUMED, and only an override is a fault.
        let color_assumed = facts.media.is_some() && {
            let color = info::color(&facts);
            color.is_some_and(|c| c.any_assumed())
        };
        let failed = m.as_ref().is_some_and(|m| !m.errors.is_empty());
        let faults = faults::build(&FaultInputs {
            probe_failed: self.probe_failed,
            color_assumed,
            color_conflict: self
                .tag_sources
                .as_ref()
                .is_some_and(TagSources::any_conflict),
            color_override: self.color.for_picture(self.signal().0).any(),
            file_gaps: &file_gaps,
            player_faults,
            measurement_failed: failed,
            alpha_not_decoded: self.alpha_not_decoded(),
        });
        let job = match &m {
            None => Job::Idle,
            Some(m) if m.running => Job::Running { percent: m.percent },
            Some(m) if failed => Job::Failed {
                reason: m.errors.join(" "),
            },
            Some(_) => Job::Done,
        };
        let mut view = FileView {
            summary: self
                .media
                .as_ref()
                .and_then(|m| info::summary(m, ext.as_deref())),
            tabs: info::tabs(&facts),
            // The strip describes the whole file, so a range result stays out of it.
            fact_strip: info::fact_strip(&Facts {
                scan: facts.scan.filter(|_| analyzed_range.is_none()),
                loudness: facts.loudness.filter(|_| analyzed_range.is_none()),
                ..facts
            }),
            analyzed_range,
            analyzed_track: m
                .as_ref()
                .and(self.measure_track)
                .map(anyplay_ui::model::ActiveTrack::name),
            events: {
                let mut e = self.drops.events().to_vec();
                e.extend(
                    packets
                        .as_deref()
                        .map(faults::gap_events)
                        .unwrap_or_default(),
                );
                e.extend(faults::decode_events(player_faults));
                if let Some(s) = loudness.as_deref() {
                    e.extend(faults::scan_clip_events(s));
                }
                e.sort_by(|a, b| a.start.total_cmp(&b.start));
                e
            },
            slow_decode: self.slow_decode,
            marks: faults::marks(&faults, loudness.as_deref()),
            faults,
            job,
        };
        if let Some(f) = &self.photo.facts {
            crate::photo::fill_view(&mut view.tabs, &mut view.fact_strip, f);
        }
        self.view_cache = Some((inputs, self.drops.events().to_vec(), view.clone()));
        view
    }

    /// Moves each time `file_view` builds the file view again.
    pub fn generation(&self) -> u64 {
        self.generation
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

    /// True while a release thread still runs.
    pub fn release_pending(&mut self) -> bool {
        self.reap();
        !self.releasing.is_empty()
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

/// Live mode: OPEN CAMERA and the live input bar.
impl Session {
    pub fn memory(&self) -> &Memory {
        &self.live.memory
    }

    /// The settings file loads and saves the choices through this.
    pub fn memory_mut(&mut self) -> &mut Memory {
        &mut self.live.memory
    }

    pub fn is_live(&self) -> bool {
        matches!(self.state, State::Live(_))
    }

    /// The lists are read when OPEN CAMERA runs and when the panel opens (SPEC 7.11). A list
    /// that cannot be read is an empty one. An open session is not touched.
    pub fn refresh_devices(&mut self) {
        // The wait holds indexes into the lists that it was started with.
        if self.live.waiting.is_some() {
            return;
        }
        let list = self.live.capture.devices();
        self.live.list_failed = list.is_err();
        self.live.devices = self.with_ndi(list.unwrap_or_else(|_| live::empty_devices()));
        self.live.scanned = Some(Instant::now());
    }

    /// Call while the panel is open: reads the lists on another thread, so devices that come and
    /// go show. A slow bus or a network search never holds the window.
    pub fn watch_devices(&mut self) {
        let recent = |at: Instant| at.elapsed() < DEVICE_SCAN_EVERY;
        if self.live.waiting.is_some()
            || self.live.scan.is_some()
            || self.live.scanned.is_some_and(recent)
        {
            return;
        }
        let (tx, list) = channel();
        let (capture, wake) = (self.live.capture.clone(), self.wake.clone());
        // A thread that cannot start drops `tx`, and the next scan tries again.
        let _ = std::thread::Builder::new()
            .name("anyplay-scan".into())
            .spawn(move || {
                let _ = tx.send(capture.devices());
                if let Some(wake) = wake {
                    wake();
                }
            });
        self.live.scan = Some(list);
        self.live.scanned = Some(Instant::now());
    }

    fn poll_scan(&mut self) -> bool {
        let Some(scan) = self.live.scan.as_ref() else {
            return false;
        };
        let list = match scan.try_recv() {
            Err(TryRecvError::Empty) => return false,
            list => list.unwrap_or(Err(ListError::Failed)),
        };
        self.live.scan = None;
        if self.live.waiting.is_some() {
            return false;
        }
        self.live.list_failed = list.is_err();
        // A list that failed says nothing about the devices, so the old one stays.
        if let Ok(list) = list {
            self.live.devices = self.with_ndi(list);
        }
        true
    }

    /// The sources of the panel and of the live input bar.
    pub fn sources(&self) -> Sources {
        let mut out = sources::view(&self.live.devices, &self.live.memory);
        out.list_failed = self.live.list_failed;
        let live = self.is_live() && self.live.stream.is_none();
        let Some(current) = self.live.current.as_ref().filter(|_| live) else {
            return out;
        };
        let report = self.report.as_ref().filter(|r| r.width > 0);
        out.in_use = Some(InUse {
            id: current.camera.unique_id.clone(),
            name: sources::name(&current.camera),
            // An NDI source has no modes to pick, so its format is a fact and not a choice.
            mode: current
                .mode
                .as_ref()
                .filter(|_| !self.is_ndi())
                .map(sources::source_mode),
            audio: current.audio.as_ref().map(sources::audio_choice),
            size: report.map(|r| anyplay_ui::source::size_label((r.width, r.height))),
            rate: self
                .ndi()
                .and_then(|n| n.format)
                .map(|f| anyplay_ui::source::rate_label(f.fps())),
            running: !matches!(self.state, State::Live(LiveState::Failed(_)))
                && self.live.video_fault.is_none(),
        });
        out
    }

    fn with_ndi(&self, devices: Devices) -> Devices {
        let keep = self
            .live
            .current
            .as_ref()
            .map(|c| c.camera.unique_id.as_str());
        crate::ndi::with_sources(devices, &self.live.ndi_sources, keep)
    }

    /// A new list from discovery. The other devices stay as they were read.
    pub fn set_ndi_sources(&mut self, sources: Vec<anyplay_ndi_client::protocol::SourceInfo>) {
        self.live.ndi_sources = sources;
        // The wait holds indexes into the lists that it was started with.
        if self.live.waiting.is_none() {
            let devices = std::mem::replace(&mut self.live.devices, live::empty_devices());
            self.live.devices = self.with_ndi(devices);
        }
    }

    /// The sources of the last discovery, for a picker.
    pub fn ndi_sources(&self) -> Vec<NdiSource> {
        let open = self
            .live
            .current
            .as_ref()
            .and_then(|c| anyplay_capture::ndi::source_name(&c.camera));
        let now = self.ndi();
        self.live
            .ndi_sources
            .iter()
            .map(|s| {
                let now = now.filter(|_| open == Some(s.name.as_str()));
                NdiSource {
                    name: s.name.clone(),
                    host: s.host().into(),
                    source: s.source().into(),
                    signal: now.map(NdiCtx::signal_now),
                    format: now.and_then(|n| n.format),
                }
            })
            .collect()
    }

    /// The open NDI source, for the view.
    pub fn ndi(&self) -> Option<&NdiCtx> {
        self.live.ndi.as_ref()
    }

    fn is_ndi(&self) -> bool {
        self.live
            .current
            .as_ref()
            .is_some_and(|c| anyplay_capture::ndi::is_ndi(&c.camera))
    }

    /// What the NDI source does now: signal, format, timecode, and a failure.
    fn poll_ndi(&mut self) -> bool {
        if self.live.ndi.is_none() {
            return false;
        }
        let Some(now) = self.player.as_ref().and_then(|p| p.ndi()) else {
            return false;
        };
        if let Some(reason) = now.status.error {
            if let Some(n) = self.live.ndi.as_mut() {
                n.error = Some(reason.clone());
            }
            self.fail_live(LiveError::Other(reason));
            return true;
        }
        if now.status.changed {
            self.reopen_ndi();
            return true;
        }
        let position = self.transport().position;
        if let Some(tc) = now.timecode {
            self.live.clock.follow(tc, position);
        }
        let clock = if self.live.clock.is_running() {
            self.live.clock.at_position(position)
        } else {
            self.live.clock.time_of_day()
        };
        let Some(ctx) = self.live.ndi.as_mut() else {
            return false;
        };
        // With no picture on screen the clock does not run yet, so a return has no time.
        let signal = match now.status.signal {
            Signal::Running if !self.live.clock.is_running() => Signal::Connecting,
            signal => signal,
        };
        let mut changed = ctx.signal(signal, clock);
        let format = now.status.format.filter(|f| ctx.format != Some(*f));
        if let Some(f) = format {
            ctx.format = Some(f);
            let mode = Mode {
                width: f.width,
                height: f.height,
                fps: f.fps(),
                format: None,
            };
            if let Some(c) = self.live.current.as_mut() {
                c.mode = Some(mode);
            }
            self.time.rate = snap_rate(mode.fps);
            changed = true;
        }
        changed
    }

    /// The source changed its size, rate or audio: a new player, so the meters and the picture
    /// start on the new format. The dropouts stay.
    fn reopen_ndi(&mut self) {
        let sel =
            self.live.current.as_ref().and_then(|c| {
                live::find_again(&self.live.devices, &c.camera, None, c.audio.as_ref())
            });
        self.release();
        match sel {
            Some(sel) => {
                if let Some(n) = self.live.ndi.as_mut() {
                    n.format = None;
                }
                self.open_live(sel);
            }
            None => self.fail_live(LiveError::CameraDisconnected),
        }
    }

    /// OPEN CAMERA: the camera used last, or the first one, with its remembered mode and pairing.
    pub fn open_camera(&mut self) {
        // A second press while the prompt is open must not ask again.
        if self.live.waiting.is_some() {
            return;
        }
        self.refresh_devices();
        match live::choose(&self.live.devices, &self.live.memory) {
            Some(sel) => {
                let cam = self.live.devices.cameras[sel.camera].clone();
                self.live.memory.remember_camera(&cam);
                // The list is from a moment ago, so its places still hold.
                if self.prepare_live(sel) {
                    self.open_live(sel);
                }
            }
            None => {
                self.reset_for_open();
                self.live.current = None;
                self.state = State::Live(LiveState::NoCamera);
            }
        }
    }

    /// OPEN or APPLY of the panel: closes the session and opens this choice. A device that left
    /// the list since the panel was drawn opens nothing.
    pub fn open_source(&mut self, id: &str, mode: Option<SourceMode>, audio: Option<&str>) {
        let devices = &self.live.devices;
        let Some(index) = devices.cameras.iter().position(|c| c.unique_id == id) else {
            return;
        };
        let sel = Selection {
            camera: index,
            mode: sources::mode_index(&devices.cameras[index], mode),
            audio: audio.and_then(|a| devices.audio_inputs.iter().position(|x| x.unique_id == a)),
        };
        let cam = devices.cameras[sel.camera].clone();
        let mode = cam.modes.get(sel.mode).copied();
        let audio_input = sel.audio.and_then(|i| devices.audio_inputs.get(i)).cloned();
        // A pair with an NDI source and another device does not exist: nothing changes.
        if !live::pair_ok(&cam, audio_input.as_ref()) {
            return;
        }
        // With the paired input away, the panel sends what stands in for it. That is not a new
        // choice, or a cable that was out for a moment would cost the sound from then on.
        let stands_in = self.live.memory.missing_audio(devices, &cam).is_some()
            && sel.audio == live::for_camera(devices, &self.live.memory, index).audio;
        let audio_left = audio.is_some() && sel.audio.is_none();
        if stands_in || audio_left {
            self.live.memory.remember_mode(&cam, mode);
        } else {
            self.live
                .memory
                .remember_choice(&cam, mode, audio_input.as_ref());
        }
        if audio_left {
            self.reset_for_open();
            self.live.current = None;
            self.fail_live(LiveError::CameraDisconnected);
            return;
        }
        self.start_live(sel);
    }

    fn reset_for_open(&mut self) {
        self.release();
        self.count_open();
        self.live.stream = None;
        self.live.ndi = None;
        self.first_frame = None;
        self.time = TimeBase::default();
        self.audio.clear();
        self.forget_file();
        self.transient.clear();
    }

    /// A mode that does not open says nothing about the audio input, so the audio can still
    /// run. Permission and device loss are other states with their own text (SPEC 5.4).
    fn audio_can_run_alone(&self, e: &LiveError) -> bool {
        matches!(e, LiveError::Other(_))
            && !self.is_ndi()
            && self.live.video_fault.is_none()
            && self
                .live
                .current
                .as_ref()
                .is_some_and(|c| c.audio.is_some() && c.mode.is_some())
    }

    /// Opens the audio input alone after the video input failed. The picture area keeps the
    /// failure, and the meters and the loudness run on the audio.
    fn fall_back_to_audio(&mut self, video_error: LiveError) {
        self.release();
        self.list_again(Then::AudioAlone(video_error));
    }

    fn open_audio_alone(&mut self, video_error: LiveError) {
        let request = self
            .live
            .current
            .as_ref()
            .and_then(|c| c.audio.as_ref())
            .and_then(|a| live::audio_only_request(&self.live.devices, a));
        let Some(request) = request else {
            return self.fail_live(video_error);
        };
        let perms = live::permissions(&self.live.devices);
        let made = match self.live.factory.as_mut() {
            Some(make) => make(&request, perms),
            None => Err("no capture".to_owned()),
        };
        let loaded =
            made.and_then(|mut player| player.load(Path::new(&request.url)).map(|()| player));
        match loaded {
            Ok(player) => {
                self.install(player);
                self.opened_at = Some(Instant::now());
                self.live.video_fault = Some(video_error);
                self.state = State::Live(LiveState::Opening);
            }
            // The audio fails as well, so the first failure is the one to show.
            Err(_) => self.fail_live(video_error),
        }
    }

    /// Reads the device lists again on another thread, then opens. The lists in use can be old:
    /// a selector or the system prompt stays open as long as the operator needs.
    fn list_again(&mut self, then: Then) {
        let (tx, list) = channel();
        let (capture, wake) = (self.live.capture.clone(), self.wake.clone());
        // A thread that cannot start drops `tx`, which reads as a list that failed.
        let _ = std::thread::Builder::new()
            .name("anyplay-list".into())
            .spawn(move || {
                let _ = tx.send(capture.devices());
                if let Some(wake) = wake {
                    wake();
                }
            });
        self.live.listing = Some(Listing { list, then });
        self.state = State::Live(LiveState::Opening);
    }

    /// Opens the devices that were picked, at their places in the new list.
    fn poll_listing(&mut self) -> bool {
        let Some(listing) = self.live.listing.as_ref() else {
            return false;
        };
        let list = match listing.list.try_recv() {
            Ok(list) => list,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(ListError::Failed),
        };
        let Some(Listing { then, .. }) = self.live.listing.take() else {
            return false;
        };
        // The access was checked before this list, and a prompt can have just changed it.
        let perms = live::permissions(&self.live.devices);
        self.live.devices = self.with_ndi(Devices {
            camera_permission: perms.camera,
            audio_permission: perms.audio,
            ..list.unwrap_or_else(|_| live::empty_devices())
        });
        match then {
            Then::AudioAlone(video_error) => self.open_audio_alone(video_error),
            Then::Camera => {
                let sel = self.live.current.as_ref().and_then(|c| {
                    live::find_again(&self.live.devices, &c.camera, c.mode, c.audio.as_ref())
                });
                match sel {
                    Some(sel) => self.open_live(sel),
                    None => self.fail_live(LiveError::CameraDisconnected),
                }
            }
        }
        true
    }

    /// What the player decided for the picture: size, pixel format and color.
    pub fn video_report(&self) -> Option<&VideoReport> {
        self.report.as_ref()
    }

    /// The video failure that the audio-only session shows in the picture area.
    pub fn live_video_fault(&self) -> Option<&LiveError> {
        self.live.video_fault.as_ref()
    }

    /// Opens a selection of a list that can be old.
    fn start_live(&mut self, sel: Selection) {
        if self.prepare_live(sel) {
            // A source opens by its name, so an old list is no matter.
            if self.is_ndi() {
                self.open_live(sel);
            } else {
                self.list_again(Then::Camera);
            }
        }
    }

    fn set_current(&mut self, sel: Selection) {
        let devices = &self.live.devices;
        let camera = devices.cameras[sel.camera].clone();
        self.live.current = Some(Current {
            mode: camera.modes.get(sel.mode).copied(),
            audio: sel.audio.and_then(|i| devices.audio_inputs.get(i)).cloned(),
            camera,
        });
    }

    /// Closes the session and checks the selection and the access. True when the open can go on.
    fn prepare_live(&mut self, sel: Selection) -> bool {
        self.reset_for_open();
        self.live.video_fault = None;
        self.set_current(sel);
        let request = live::request(&self.live.devices, sel);
        let perms = live::permissions(&self.live.devices);
        let request = match request {
            Ok(r) => r,
            Err(e) => {
                self.state = State::Live(LiveState::Failed(e));
                return false;
            }
        };
        // An NDI source comes from the network: the system has no prompt for it here.
        if self.is_ndi() {
            return true;
        }
        if let Some(e) = live::denied(request.wanted, perms) {
            self.state = State::Live(LiveState::Failed(e));
            return false;
        }
        let undecided = live::undecided(request.wanted, perms);
        if !undecided.is_empty() {
            // The prompt can stay open as long as the operator needs. Opening now would start the
            // 3 s deadline and fail the open before the operator answers.
            let asked = undecided
                .into_iter()
                .map(|m| (m, self.live.access.request(m)))
                .collect();
            self.live.waiting = Some(Waiting { sel, asked });
            self.state = State::Live(LiveState::WaitingForAccess);
            return false;
        }
        true
    }

    /// Makes the player. `sel` points into the lists as they are now.
    fn open_live(&mut self, sel: Selection) {
        self.set_current(sel);
        if self.is_ndi() {
            self.live.ndi.get_or_insert_default();
        }
        let mode = self.live_mode();
        let perms = live::permissions(&self.live.devices);
        let request = match live::request(&self.live.devices, sel) {
            Ok(r) => r,
            Err(e) => return self.fail_live(e),
        };
        let made = match self.live.factory.as_mut() {
            Some(make) => make(&request, perms),
            None => Err("no capture".to_owned()),
        };
        match made {
            Ok(mut player) => match player.load(Path::new(&request.url)) {
                Ok(()) => {
                    self.install(player);
                    self.time.rate = mode.and_then(|m| snap_rate(m.fps));
                    self.opened_at = Some(Instant::now());
                    self.state = State::Live(LiveState::Opening);
                }
                Err(e) => {
                    self.install(player);
                    self.fail_live(LiveError::Other(e));
                }
            },
            Err(e) => self.state = State::Live(LiveState::Failed(LiveError::Other(e))),
        }
    }

    /// Reads the answers to the system prompt. Granted starts the normal open, denied fails it.
    fn poll_access(&mut self) -> bool {
        let Some(waiting) = self.live.waiting.as_mut() else {
            return false;
        };
        let answers: Vec<(Media, Option<Permission>)> = waiting
            .asked
            .iter_mut()
            .map(|(m, p)| (*m, p.poll()))
            .collect();
        if let Some((media, _)) = answers.iter().find(|(_, a)| *a == Some(Permission::Denied)) {
            let e = live::refused(*media);
            self.release();
            self.set_permission(*media, Permission::Denied);
            self.state = State::Live(LiveState::Failed(e));
            return true;
        }
        if answers.iter().any(|(_, a)| a.is_none()) {
            return false;
        }
        let sel = waiting.sel;
        self.live.waiting = None;
        for (media, _) in answers {
            self.set_permission(media, Permission::Granted);
        }
        self.start_live(sel);
        true
    }

    fn set_permission(&mut self, media: Media, p: Permission) {
        match media {
            Media::Camera => self.live.devices.camera_permission = p,
            Media::Microphone => self.live.devices.audio_permission = p,
        }
    }

    /// Which access the open waits for, for the live bar.
    pub fn waiting_for(&self) -> Option<Media> {
        self.live
            .waiting
            .as_ref()?
            .asked
            .first()
            .map(|(media, _)| *media)
    }

    /// A camera session ends: the same release steps as any other end (SPEC 10.2).
    fn fail_live(&mut self, e: LiveError) {
        self.release();
        self.color = ColorOverrides::default();
        self.state = State::Live(LiveState::Failed(e));
    }

    /// OPEN STREAM: closes the session and connects. A failed connect is a dropout like any
    /// other: the stream tries again after the backoff.
    pub fn open_stream(&mut self, spec: StreamSpec) {
        self.reset_for_open();
        self.live.current = None;
        self.live.video_fault = None;
        self.live.stream = Some(StreamCtx::new(spec));
        self.live.stream_opened = Some((self.live.clock.time_of_day(), Instant::now()));
        self.connect_stream(Instant::now());
    }

    fn connect_stream(&mut self, now: Instant) {
        let Some(ctx) = self.live.stream.as_mut() else {
            return;
        };
        ctx.connecting();
        let spec = ctx.spec().clone();
        let made = match self.live.stream_factory.as_mut() {
            Some(make) => make(&spec),
            None => Err("no stream player".to_owned()),
        };
        match made {
            Ok(player) => {
                self.install(player);
                self.opened_at = Some(Instant::now());
                self.state = State::Live(LiveState::Opening);
            }
            Err(e) => {
                self.state = State::Live(LiveState::Opening);
                self.stream_lost(e, now);
            }
        }
    }

    /// The connection ended: free the player, note the NO SIGNAL, wait for the next try.
    fn stream_lost(&mut self, reason: String, now: Instant) {
        let clock = self.stream_clock();
        self.release();
        if let Some(s) = self.live.stream.as_mut() {
            // The reason can quote an RTSP or RTMP URL with its password, so it is not printed.
            eprintln!("stream: {} ended", s.spec().display_url());
            s.lost(clock, now, reason);
        }
        self.state = State::Live(LiveState::Opening);
    }

    /// The live clock now. A stream carries no timecode, so its clock is the time of day,
    /// with or without a picture. It counts on past 24 h, so the events of the next day sort
    /// after those of the evening; the text of a live time wraps at midnight.
    fn stream_clock(&self) -> f64 {
        const DAY_S: f64 = 86_400.0;
        let day = self.live.clock.time_of_day();
        // Rounded, so a clock change of some hours does not count as a day.
        let days = self.live.stream_opened.map_or(0.0, |(from, at)| {
            ((from + at.elapsed().as_secs_f64() - day) / DAY_S).round()
        });
        day + days * DAY_S
    }

    /// Starts the next try when it is due, and reads the stream's numbers. Returns true when
    /// the view changed. Call once a frame.
    pub fn poll_stream(&mut self, now: Instant) -> bool {
        let Some(s) = self.live.stream.as_ref() else {
            return false;
        };
        if s.retry_due(now) {
            self.connect_stream(now);
            return true;
        }
        let clock = self.stream_clock();
        let stats = self.player.as_ref().and_then(|p| p.stream_stats());
        if let (Some(s), Some(stats)) = (self.live.stream.as_mut(), stats) {
            s.sample(clock, stats);
        }
        // The NO SIGNAL count down moves each second.
        self.live.stream.as_ref().is_some_and(StreamCtx::is_lost)
    }

    pub fn stream(&self) -> Option<&StreamCtx> {
        self.live.stream.as_ref()
    }

    /// The live clock now, for the stream facts.
    pub fn live_clock_now(&self) -> f64 {
        self.stream_clock()
    }

    /// The size and rate of the camera mode in use.
    pub fn live_mode(&self) -> Option<Mode> {
        self.live.current.as_ref()?.mode
    }

    pub fn live_names(&self) -> Option<(String, Option<String>, Option<String>)> {
        let c = self.live.current.as_ref()?;
        Some((
            c.camera.name.clone(),
            c.mode.as_ref().map(live::mode_text),
            c.audio.as_ref().map(|a| a.name.clone()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::LoudnessJob;
    use anyplay_jobs::CancelToken;
    use anyplay_meters::scan::{ScanError, ScanOutcome};
    use anyplay_probe::{PacketScan, ProbeError, parse_ffprobe};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An AVI whose video codec this build has no decoder for, with a PCM track that plays.
    const AVI_EVC: &str = r#"{
        "streams": [
            {"index": 0, "codec_type": "video", "codec_name": "evc",
             "codec_long_name": "EVC", "codec_tag_string": "evc1",
             "width": 320, "height": 240, "disposition": {"attached_pic": 0}},
            {"index": 1, "codec_type": "audio", "codec_name": "pcm_s16le",
             "sample_rate": "48000", "channels": 2, "disposition": {"attached_pic": 0}}
        ],
        "format": {"format_name": "avi", "duration": "2.000000"}
    }"#;

    struct Probe(&'static str);

    impl Tools for Probe {
        fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
            parse_ffprobe(self.0).map_err(ProbeError::Parse)
        }
        fn packets(
            &self,
            f: &Path,
            d: Option<f64>,
            r: Option<(f64, f64)>,
            c: &CancelToken,
            p: &mut dyn FnMut(u8),
        ) -> Result<PacketScan, ProbeError> {
            NoTools.packets(f, d, r, c, p)
        }
        fn loudness(
            &self,
            j: &LoudnessJob,
            c: &CancelToken,
            p: &mut dyn FnMut(f32),
        ) -> Result<ScanOutcome, ScanError> {
            NoTools.loudness(j, c, p)
        }
    }

    /// mpv found the audio and shows a "first frame" for it, as it does with no video decoder.
    struct AudioOnly {
        events: Vec<PlayerEvent>,
        released: Rc<RefCell<bool>>,
    }

    impl Player for AudioOnly {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            std::mem::take(&mut self.events)
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            *self.released.borrow_mut() = true;
            None
        }
    }

    fn session(json: &'static str) -> (Session, Rc<RefCell<bool>>) {
        let released = Rc::new(RefCell::new(false));
        let r = released.clone();
        let make: Factory = Box::new(move || {
            Ok(Box::new(AudioOnly {
                events: vec![PlayerEvent::FirstFrame],
                released: r.clone(),
            }) as Box<dyn Player>)
        });
        (
            Session::with_tools(make, Arc::new(Probe(json)), None),
            released,
        )
    }

    const MP4_H264: &str = r#"{
        "streams": [
            {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 320, "height": 180},
            {"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2}
        ],
        "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2"}
    }"#;

    /// A player that sends `events` on its first poll and reports `decode_faults` decode faults.
    struct Scripted {
        events: Vec<PlayerEvent>,
        decode_faults: usize,
    }

    impl Player for Scripted {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            std::mem::take(&mut self.events)
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn faults(&self) -> Vec<PlayerFault> {
            (0..self.decode_faults)
                .map(|_| PlayerFault {
                    kind: faults::PlayerFaultKind::Decode,
                    time: 0.0,
                    text: "Error while decoding frame!".into(),
                })
                .collect()
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            None
        }
    }

    fn scripted(events: Vec<PlayerEvent>, decode_faults: usize) -> Session {
        let mut events = Some(events);
        let make: Factory = Box::new(move || {
            Ok(Box::new(Scripted {
                events: events.take().unwrap_or_default(),
                decode_faults,
            }) as Box<dyn Player>)
        });
        Session::with_tools(make, Arc::new(Probe(MP4_H264)), None)
    }

    fn failure(s: &Session) -> Failure {
        match s.state() {
            State::Failed { failure, .. } => failure.clone(),
            other => panic!("not failed: {other:?}"),
        }
    }

    #[test]
    fn failure_keeps_the_file_facts_and_says_what_to_do() {
        let path = temp_avi("nothing-played");
        let mut s = scripted(
            vec![PlayerEvent::PlaybackFailed(
                "no audio or video data played".into(),
            )],
            0,
        );
        s.open(&path);
        poll_until(&mut s, |s| matches!(s.state(), State::Failed { .. }));
        assert_eq!(
            failure(&s).help,
            Some(anyplay_ui::labels::HELP_NOTHING_PLAYED)
        );
        // The probe outlives the player, so the tabs and the fact strip still fill.
        poll_until(&mut s, |s| s.media().is_some());
        assert!(matches!(s.state(), State::Failed { .. }));
        let vm = crate::app::view_model(&mut s, false);
        assert_eq!(
            vm.picture.error_help.as_deref(),
            Some(anyplay_ui::labels::HELP_NOTHING_PLAYED)
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn decode_errors_before_the_first_picture_fail_with_the_codec() {
        let path = temp_avi("decode-fails");
        let mut s = scripted(Vec::new(), DECODE_FAIL_FRAMES);
        s.open(&path);
        // The codec name comes from the probe, so wait for it before the first check.
        poll_until(&mut s, |s| {
            s.media().is_some() || matches!(s.state(), State::Failed { .. })
        });
        poll_until(&mut s, |s| matches!(s.state(), State::Failed { .. }));
        let f = failure(&s);
        assert_eq!(f.kind, FailKind::CannotPlay);
        assert!(
            f.reason.contains("decoder failed on 12 frames"),
            "{}",
            f.reason
        );
        assert_eq!(f.help, Some(anyplay_ui::labels::HELP_DECODE_FAILED));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_file_with_no_picture_fails_after_the_wait() {
        let path = temp_avi("no-picture");
        let mut s = scripted(Vec::new(), 0);
        s.open(&path);
        s.poll();
        assert!(matches!(s.state(), State::Opening { .. }));
        let now = Instant::now();
        assert!(
            s.opening_deadline(now)
                .is_some_and(|d| d <= NO_PICTURE_WAIT)
        );
        s.opened_at = Some(now - NO_PICTURE_WAIT);
        s.poll();
        let f = failure(&s);
        assert_eq!(f.reason, "no picture after 20 s");
        assert_eq!(f.help, Some(anyplay_ui::labels::HELP_NO_PICTURE));
        assert_eq!(s.opening_deadline(now), None);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn decoder_start_failure_names_the_codec() {
        let r = faults::decoder_start_failure(
            "vd",
            "Failed to initialize a decoder for codec 'notchlc'.",
        );
        assert_eq!(r.as_deref(), Some("no decoder for video codec notchlc"));
        assert_eq!(
            help_for(&r.unwrap()),
            Some(anyplay_ui::labels::HELP_NO_DECODER)
        );
        let r =
            faults::decoder_start_failure("ad", "Failed to initialize a decoder for codec 'opus'.");
        assert_eq!(r.as_deref(), Some("no decoder for audio codec opus"));
        assert_eq!(
            faults::decoder_start_failure("vd", "Selected decoder: h264"),
            None
        );
        assert_eq!(
            faults::decoder_start_failure(
                "cplayer",
                "Failed to initialize a decoder for codec 'x'."
            ),
            None
        );
    }

    fn poll_until(s: &mut Session, done: impl Fn(&Session) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !done(s) {
            assert!(Instant::now() < end, "state stays {:?}", s.state());
            s.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn temp_avi(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("anyplay-{name}-{}.avi", std::process::id()));
        std::fs::write(&p, b"RIFF").unwrap();
        p
    }

    #[test]
    fn video_track_without_decoder_is_cannot_play() {
        let path = temp_avi("evc");
        let (mut s, released) = session(AVI_EVC);
        s.open(&path);
        poll_until(&mut s, |s| matches!(s.state(), State::Failed { .. }));
        let State::Failed { failure, .. } = s.state().clone() else {
            unreachable!()
        };
        assert_eq!(failure.kind, FailKind::CannotPlay);
        assert!(failure.reason.contains("evc"), "{}", failure.reason);
        // The sound stops: the player is gone.
        assert!(*released.borrow());
        assert!(s.player.is_none());
        let vm = crate::app::view_model(&mut s, false);
        assert!(
            vm.faults
                .iter()
                .any(|f| f.kind == FaultKind::CannotPlayThisFile)
        );
        let (fault, reason) = vm.picture.error.expect("the picture shows the error");
        assert_eq!(fault.kind, FaultKind::CannotPlayThisFile);
        assert!(reason.contains("evc"), "{reason}");
        // SPEC 2: the tabs still show the header probe.
        assert!(s.media().is_some());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn decodable_avi_stays_ready() {
        const AVI_MJPEG: &str = r#"{
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "mjpeg",
                 "codec_tag_string": "MJPG", "width": 320, "height": 180},
                {"index": 1, "codec_type": "audio", "codec_name": "pcm_s16le", "channels": 2}
            ],
            "format": {"format_name": "avi"}
        }"#;
        let path = temp_avi("mjpeg");
        let (mut s, released) = session(AVI_MJPEG);
        s.open(&path);
        poll_until(&mut s, |s| s.media().is_some());
        s.poll();
        assert!(matches!(s.state(), State::Ready { .. }), "{:?}", s.state());
        assert!(!*released.borrow());
        let _ = std::fs::remove_file(path);
    }

    /// A player whose dropped frame count the test sets.
    struct Dropping(Rc<std::cell::Cell<u64>>);

    impl Player for Dropping {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            Vec::new()
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn dropped_frames(&self) -> u64 {
            self.0.get()
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            None
        }
    }

    #[test]
    fn file_view_rebuilds_only_on_a_new_generation() {
        let dropped = Rc::new(std::cell::Cell::new(0));
        let d = dropped.clone();
        let make: Factory = Box::new(move || Ok(Box::new(Dropping(d.clone())) as Box<dyn Player>));
        const AVI_MJPEG: &str = r#"{
            "streams": [{"index": 0, "codec_type": "video", "codec_name": "mjpeg",
                         "width": 320, "height": 180}],
            "format": {"format_name": "avi"}
        }"#;
        let mut s = Session::with_tools(make, Arc::new(Probe(AVI_MJPEG)), None);
        let path = temp_avi("generation");
        s.open(&path);
        poll_until(&mut s, |s| s.media().is_some());
        let first = s.file_view();
        let g = s.generation();
        // A paused frame, again and again: nothing changed, nothing is built.
        for _ in 0..60 {
            let again = s.file_view();
            assert_eq!(again.tabs, first.tabs);
        }
        assert_eq!(s.generation(), g);
        // Each input that changes the view moves the generation once.
        dropped.set(5);
        let v = s.file_view();
        assert_eq!(s.generation(), g + 1, "player drops");
        assert!(!v.events.is_empty(), "{:?}", v.events);
        s.file_view();
        assert_eq!(s.generation(), g + 1);
        // A new file.
        s.open(&path);
        s.file_view();
        assert!(s.generation() > g + 1);
        let _ = std::fs::remove_file(path);
    }

    /// A player that the start of the meters left one frame after the first picture.
    struct OneFrameOn(Vec<PlayerEvent>);

    impl Player for OneFrameOn {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            std::mem::take(&mut self.0)
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn transport(&self) -> TransportState {
            TransportState {
                position: 3.061,
                ..TransportState::default()
            }
        }
        fn first_position(&self) -> Option<f64> {
            Some(3.021)
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            None
        }
    }

    #[test]
    fn frame_0_of_a_late_picture_is_the_first_one_shown() {
        // ffprobe gives a picture past its reach the start of the container.
        const LATE_TS: &str = r#"{
            "streams": [{"index": 0, "codec_type": "video", "codec_name": "mpeg4",
                         "width": 320, "height": 180, "start_time": "1.400000"}],
            "format": {"format_name": "mpegts", "start_time": "1.400000"}
        }"#;
        let make: Factory =
            Box::new(|| Ok(Box::new(OneFrameOn(vec![PlayerEvent::FirstFrame])) as Box<dyn Player>));
        let mut s = Session::with_tools(make, Arc::new(Probe(LATE_TS)), None);
        let path = temp_avi("late-picture");
        open_ready(&mut s, &path);
        assert_eq!(s.time.first_frame_secs, 3.021);
        let _ = std::fs::remove_file(path);
    }

    /// Every scan of this tool finds 25 fps video with these keyframe intervals, in frames.
    struct GopTools(Option<anyplay_probe::KeyframeInterval>);

    impl Tools for GopTools {
        fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
            parse_ffprobe(MP4_H264).map_err(ProbeError::Parse)
        }
        fn packets(
            &self,
            _: &Path,
            _: Option<f64>,
            _: Option<(f64, f64)>,
            _: &CancelToken,
            _: &mut dyn FnMut(u8),
        ) -> Result<PacketScan, ProbeError> {
            Ok(PacketScan {
                tracks: vec![anyplay_probe::TrackScan {
                    stream_index: 0,
                    kind: anyplay_probe::ScanKind::Video,
                    packets: 251,
                    corrupt_packets: 0,
                    bytes: 251,
                    bits_per_second: Vec::new(),
                    bitrate: None,
                    video: Some(anyplay_probe::VideoScan {
                        frame_count: 251,
                        frame_times: (0..251).map(|i| f64::from(i) / 25.0).collect(),
                        keyframes: 2,
                        keyframe_interval: self.0,
                        frame_rate_type: None,
                        untimed_frames: 0,
                        gaps: Vec::new(),
                    }),
                    cues: None,
                }],
                bad_lines: 0,
                mean_bps: None,
            })
        }
        fn loudness(
            &self,
            j: &LoudnessJob,
            c: &CancelToken,
            p: &mut dyn FnMut(f32),
        ) -> Result<ScanOutcome, ScanError> {
            NoTools.loudness(j, c, p)
        }
    }

    /// Players of one session share the transport, as if one player opened every file.
    struct WithTransport {
        transport: Rc<RefCell<anyplay_player::transport::Transport>>,
        events: Vec<PlayerEvent>,
    }

    impl Player for WithTransport {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            std::mem::take(&mut self.events)
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn set_gop(&mut self, seconds: Option<f64>) {
            self.transport.borrow_mut().set_gop(seconds);
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            None
        }
    }

    /// Opens a file with this keyframe interval (minimum, usual, maximum) and no scan yet.
    fn gop_session(
        name: &str,
        interval: Option<(u64, u64, u64)>,
    ) -> (
        Session,
        Rc<RefCell<anyplay_player::transport::Transport>>,
        PathBuf,
    ) {
        let transport = Rc::new(RefCell::new(anyplay_player::transport::Transport::new()));
        let t = transport.clone();
        let make: Factory = Box::new(move || {
            Ok(Box::new(WithTransport {
                transport: t.clone(),
                events: vec![PlayerEvent::FirstFrame],
            }) as Box<dyn Player>)
        });
        let interval =
            interval.map(|(min, usual, max)| anyplay_probe::KeyframeInterval { min, usual, max });
        let mut s = Session::with_tools(make, Arc::new(GopTools(interval)), None);
        let path = temp_avi(name);
        open_ready(&mut s, &path);
        (s, transport, path)
    }

    fn open_ready(s: &mut Session, path: &Path) {
        s.open(path);
        poll_until(s, |s| {
            s.media().is_some() && matches!(s.state(), State::Ready { .. })
        });
    }

    fn analyze(s: &mut Session) {
        s.measure_file();
        poll_until(s, |s| s.scan_applied);
    }

    #[test]
    fn scan_result_sets_transport_gop() {
        // The longest interval counts, not the usual one: 50 frames at 25 fps.
        let (mut s, t, path) = gop_session("gop-set", Some((12, 25, 50)));
        analyze(&mut s);
        assert_eq!(t.borrow().gop(), Some(2.0));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn new_file_clears_gop_until_scanned() {
        let (mut s, t, path) = gop_session("gop-new", Some((50, 50, 50)));
        analyze(&mut s);
        assert_eq!(t.borrow().gop(), Some(2.0));
        open_ready(&mut s, &path);
        assert_eq!(t.borrow().gop(), None);
        analyze(&mut s);
        assert_eq!(t.borrow().gop(), Some(2.0));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn all_intra_scan_sets_one_frame_gop() {
        let (mut s, t, path) = gop_session("gop-intra", Some((1, 1, 1)));
        analyze(&mut s);
        assert_eq!(t.borrow().gop(), Some(0.04));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn no_scan_leaves_gop_unknown() {
        let (mut s, t, path) = gop_session("gop-none", Some((50, 50, 50)));
        assert_eq!(s.measure_job_count(), 0, "an open starts no scan");
        assert_eq!(t.borrow().gop(), None);
        // A scan of one part of the file does not speak for the rest.
        s.start_measure(Some((1.0, 2.0)));
        poll_until(&mut s, |s| {
            s.measure
                .as_ref()
                .is_some_and(|m| m.view().packets.is_some())
        });
        s.poll();
        assert_eq!(t.borrow().gop(), None);
        // One keyframe has no interval.
        let (mut one, t, path_one) = gop_session("gop-one", None);
        analyze(&mut one);
        assert_eq!(t.borrow().gop(), None);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path_one);
    }
}
