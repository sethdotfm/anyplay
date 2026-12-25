//! The eframe app: builds the view model from the session each frame, draws the shell and the
//! picture, and carries out the actions that the shell returns.

use crate::cli::Cli;
use crate::faults;
use crate::keys::{self, Binding};
use crate::live::Memory;
use crate::measure::RealTools;
use crate::mpv_player::MpvPlayer;
use crate::session::{FailKind, LiveState, Player, Session, State};
use crate::settings::{self, AudioDevice, Persist, Settings, Store};
use crate::transport::{Cmd, readout, scrub_mode};
use crate::video::Surface;
use anyplay_player::Options;
use anyplay_ui::action::{Action, Setting};
use anyplay_ui::fonts;
use anyplay_ui::labels;
use anyplay_ui::model::{
    AccessWait, AlphaView, Build, CaptionColor, CaptionSettings, FactCell, FactId, FactTag,
    FactValue, Fault, FaultKind, Field, Level, Mark, Picture, Row, Session as UiSession,
    StreamStatus, Tab, TopBar, Transport as UiTransport, ViewModel,
};
use anyplay_ui::shell::Shell;
use anyplay_ui::theme;
use anyplay_ui::workspace::Unit;
use eframe::{egui, glow};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The picture check of `--exit-after-first-frame` gives up after this long.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(8);
/// The window start-up draws about five frames in the first 150 ms (winit and egui events), and
/// focus events can add a few up to about 1.2 s when another window of the app has just closed.
/// The reactive test counts the frames after this.
const SETTLE: Duration = Duration::from_secs(2);
/// The pace of the work in a hidden window. The tap holds about 20 s of sound, so this is ample.
const HIDDEN_PACE: Duration = Duration::from_millis(100);
/// How long the color picker must be still before its color is saved.
const COLOR_REST: Duration = Duration::from_millis(400);
/// SPEC 10.2: the process waits this long for the release threads at window close.
const EXIT_RELEASE_WAIT: Duration = Duration::from_secs(2);

/// `--play-backward` starts here, in seconds.
const CYCLE_BACK_FROM_S: f64 = 4.0;

/// `--release-cycles`: open, show, close, wait for the release, say so on stdout, wait for the
/// test's answer on stdin, again.
struct Cycles {
    total: u32,
    done: u32,
    phase: CyclePhase,
    frames_shown: u32,
    ack: std::sync::mpsc::Receiver<()>,
}

enum CyclePhase {
    Showing,
    /// `--play-backward`: a backward play, until its kept pictures are on screen.
    Backward {
        since: Instant,
        frames: u32,
    },
    Releasing,
    Waiting,
}

/// `--check-play`: Space, wait, Space, then the playhead must have moved and the shuttle stopped.
#[derive(Default)]
struct PlayCheck {
    stage: u8,
    since: Option<Instant>,
}

pub struct AnyPlay {
    /// Lives while the live bar shows a device list.
    ndi_list: Option<crate::ndi::Discovery>,
    ndi_runtime_missing: bool,
    /// Why the last OFF of the NDI plugin row removed nothing.
    ndi_plugin_failed: Option<String>,
    session: Session,
    shell: Shell,
    surface: Surface,
    cli: Cli,
    started: Instant,
    /// Frames drawn, and those after the start-up burst, for the reactive test.
    frames: u64,
    settled_frames: u64,
    trace: bool,
    /// File drag lines for the trace log.
    drop_trace: crate::drop::DropTrace,
    trace_printed: bool,
    /// The allocation count at the end of the last trace output, so the output does not count.
    allocations: u64,
    /// The fullscreen state the last pass saw, for [`release_keys_on_fullscreen_change`].
    was_fullscreen: Option<bool>,
    alpha_view: AlphaView,
    /// The zoom and pan that the player was last given.
    framing: anyplay_ui::panels::picture::Framing,
    guides: bool,
    aids: anyplay_scopes::Aids,
    /// The scope choice, the overlay and the last bins. Not saved (SPEC 7.16).
    scopes: anyplay_ui::model::ScopesView,
    /// The scopes that the last frame put on screen.
    binned: Vec<anyplay_scopes::ScopeKind>,
    binner: ScopeBinner,
    persist: Persist,
    lost_windows: crate::workspace::LostWindows,
    /// The CAPTIONS unit was on the screen in the last frame.
    cues_shown: bool,
    /// What the next player is made with. Read when a player is made, never by a running one.
    options: Arc<Mutex<Options>>,
    audio_devices: Vec<AudioDevice>,
    /// The last seek request: a rate limited seek may still wait for a later frame to go out.
    seek_at: Option<Instant>,
    play_check: PlayCheck,
    cycles: Option<Cycles>,
    /// The meters moved in the last frame, so the next one is due.
    meters_moving: bool,
    /// Minimized, or on macOS fully covered: eframe calls `logic` and not `ui`.
    hidden: bool,
    ready_since: Option<Instant>,
    shot_asked: bool,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    open_dialog: crate::open_dialog::OpenDialog,
    lut_dialog: crate::open_dialog::OpenDialog,
    captions_dialog: crate::open_dialog::OpenDialog,
    lut: crate::lut::Lut,
    /// The `.cube` files of the LUT folder, read when SETTINGS opens.
    lut_library: Vec<PathBuf>,
    /// When the color picker gave the color that the file does not have yet.
    color_unsaved: Option<Instant>,
    exit: Arc<Mutex<Option<i32>>>,
    /// Keeps this window in the registry of ADR 0007 while it runs.
    _ipc: Option<crate::ipc::Instance>,
}

/// COPY AS JSON and the like: the text goes to the system clipboard.
pub fn copy_text(ctx: &egui::Context, text: &str) {
    ctx.copy_text(text.to_owned());
}

/// The build for the version hover. `None` when `build.rs` found no git: the hover says UNKNOWN BUILD.
pub fn build(commit: Option<&str>) -> Option<Build> {
    commit.filter(|c| !c.is_empty()).map(|commit| Build {
        commit: commit.to_owned(),
        date: env!("ANYPLAY_BUILD_DATE").to_owned(),
    })
}

/// A setting changed in the top bar. There is no sheet to close, so it saves at once; a press
/// that changes nothing writes nothing.
pub fn change_setting(
    persist: &mut Persist,
    setting: anyplay_ui::action::Setting,
    devices: &[AudioDevice],
    memory: &Memory,
) {
    persist.set(setting, devices);
    persist.sheet_closed(memory);
}

/// The scope view for this frame, with the matrix and the range of `Session::signal`. With
/// neither the scale is BT.709 and limited range.
pub fn scopes_view(
    state: &anyplay_ui::model::ScopesView,
    matrix: Option<&str>,
    range: Option<&str>,
) -> anyplay_ui::model::ScopesView {
    anyplay_ui::model::ScopesView {
        matrix: matrix.map_or_else(Default::default, anyplay_scopes::Matrix::from_tag),
        range: range.map_or_else(Default::default, anyplay_scopes::SignalRange::from_tag),
        ..state.clone()
    }
}

/// The bins of one read frame for every scope that is on. One waveform column for each frame
/// column. A frame of the wrong size gives no bins.
pub fn bin_scopes(
    frame: &crate::video::ScopeFrame,
    kinds: &[anyplay_scopes::ScopeKind],
    mode: anyplay_scopes::TraceMode,
    matrix: anyplay_scopes::Matrix,
) -> Vec<anyplay_scopes::ScopeData> {
    let f = anyplay_scopes::Frame::new(frame.width, frame.height, &frame.rgb);
    anyplay_scopes::analyze_all(true, matrix, kinds, mode, frame.width, &mut || f)
}

/// The scopes and trace that one set of bins is for.
#[derive(Clone, Debug, PartialEq)]
pub struct BinFor {
    pub kinds: Vec<anyplay_scopes::ScopeKind>,
    pub mode: anyplay_scopes::TraceMode,
}

/// One frame waiting to bin, and the bins made last. Only the newest frame waits.
#[derive(Default)]
struct BinSlot {
    job: Option<(crate::video::ScopeFrame, BinFor, anyplay_scopes::Matrix)>,
    done: Option<(BinFor, Vec<anyplay_scopes::ScopeData>)>,
    closed: bool,
}

/// Bins scope frames on a worker thread, so a UHD bin never holds the UI thread. The UI hands
/// over each read frame and takes the newest bins. The drop ends and joins the thread.
pub struct ScopeBinner {
    shared: Arc<(Mutex<BinSlot>, std::sync::Condvar)>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ScopeBinner {
    /// `done` runs on the worker after each bin, to wake the UI.
    pub fn new(done: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new((Mutex::new(BinSlot::default()), std::sync::Condvar::new()));
        let theirs = shared.clone();
        let worker = std::thread::Builder::new()
            .name("anyplay-scopes".into())
            .spawn(move || {
                let (lock, cv) = &*theirs;
                loop {
                    let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while slot.job.is_none() && !slot.closed {
                        slot = cv.wait(slot).unwrap_or_else(|e| e.into_inner());
                    }
                    if slot.closed {
                        return;
                    }
                    let Some((frame, what, matrix)) = slot.job.take() else {
                        continue;
                    };
                    drop(slot);
                    let data = bin_scopes(&frame, &what.kinds, what.mode, matrix);
                    lock.lock().unwrap_or_else(|e| e.into_inner()).done = Some((what, data));
                    done();
                }
            })
            .ok();
        ScopeBinner { shared, worker }
    }

    /// Replaces the frame that waits, if any.
    pub fn submit(
        &self,
        frame: crate::video::ScopeFrame,
        what: BinFor,
        matrix: anyplay_scopes::Matrix,
    ) {
        let (lock, cv) = &*self.shared;
        if self.worker.is_none() {
            // No thread could start: bin here, so the scopes still work.
            let data = bin_scopes(&frame, &what.kinds, what.mode, matrix);
            lock.lock().unwrap_or_else(|e| e.into_inner()).done = Some((what, data));
            return;
        }
        lock.lock().unwrap_or_else(|e| e.into_inner()).job = Some((frame, what, matrix));
        cv.notify_one();
    }

    /// Drops the frame that waits and the bins not yet taken, so a scope shown again later never
    /// gets bins of an older picture.
    pub fn clear(&self) {
        let mut slot = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.job = None;
        slot.done = None;
    }

    /// The bins made since the last call, if they are for `what`.
    pub fn take(&self, what: &BinFor) -> Option<Vec<anyplay_scopes::ScopeData>> {
        let mut slot = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        match slot.done.take() {
            Some((w, data)) if w == *what => Some(data),
            _ => None,
        }
    }
}

impl Drop for ScopeBinner {
    fn drop(&mut self) {
        let (lock, cv) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        cv.notify_one();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// How soon the window looks again at a live input that is not open yet.
fn opening_repaint(state: &State, stream: Option<&StreamStatus>) -> Option<Duration> {
    match (state, stream) {
        // No deadline, and mpv's events wake the window when the sender comes.
        (State::Live(LiveState::Opening), Some(StreamStatus::WaitingForSender)) => {
            Some(Duration::from_secs(1))
        }
        // The open deadline of a camera is a timer: nothing else wakes the window if it hangs.
        // The answer to the system prompt arrives on another thread, with no way to wake egui.
        (State::Live(LiveState::Opening | LiveState::WaitingForAccess), _) => {
            Some(Duration::from_millis(100))
        }
        _ => None,
    }
}

/// The view model for the session as it is now. Public so that the long tests can read it.
pub fn view_model(session: &mut Session, settings_open: bool) -> ViewModel {
    view_model_for(session, settings_open, &Settings::default(), &[])
}

/// As `view_model`, with the settings that the sheet shows and the color tab reads.
pub fn view_model_for(
    session: &mut Session,
    settings_open: bool,
    settings: &Settings,
    devices: &[AudioDevice],
) -> ViewModel {
    let mut vm = view_model_base(session, settings_open, settings, devices);
    faults::apply_target(&mut vm, settings.loudness_target, settings.target());
    vm
}

fn view_model_base(
    session: &mut Session,
    settings_open: bool,
    settings: &Settings,
    devices: &[AudioDevice],
) -> ViewModel {
    let mut vm = ViewModel {
        open_count: session.open_count(),
        settings_open,
        // Closed, the panels read only the plain values, so the device lists are left out.
        settings: if settings_open {
            settings.view(devices)
        } else {
            settings.view(&[])
        },
        shortcuts: if settings_open {
            crate::keys::shortcut_rows()
        } else {
            Vec::new()
        },
        // The meters take the limit of the target, so the true peak events use it too.
        audio: anyplay_ui::model::Audio {
            true_peak_limit_dbtp: settings.target().map_or(
                anyplay_ui::model::Audio::default().true_peak_limit_dbtp,
                |t| t.true_peak_dbtp as f32,
            ),
            ..anyplay_ui::model::Audio::default()
        },
        top_bar: TopBar {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build: build(option_env!("ANYPLAY_COMMIT")),
            // ONE FILE ONLY is a notice about the drop, so it is not a fault of the sidebar.
            notice: session
                .transient_faults(std::time::Instant::now())
                .first()
                .map(|f| f.label().to_string()),
            ..TopBar::default()
        },
        recent_streams: settings.recent_streams.clone(),
        recent_files: settings.recent_files.iter().map(PathBuf::from).collect(),
        ..ViewModel::default()
    };
    let (path, failure) = match session.state() {
        State::Empty => return vm,
        State::Live(phase) => {
            let phase = phase.clone();
            return live_view_model(session, vm, &phase);
        }
        State::Opening { path } | State::Ready { path } => (path.clone(), None),
        State::Failed { path, failure } => (path.clone(), Some(failure.clone())),
    };
    vm.session = UiSession::File;
    vm.top_bar.name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    vm.top_bar.path = path.display().to_string();
    let file = session.file_view();
    vm.top_bar.summary = file.summary;
    vm.top_bar.file_length = file_length(session);
    vm.top_bar.range_length = range_length(session);
    vm.analyzed_range = file.analyzed_range;
    vm.analyzed_track = file.analyzed_track;
    vm.tabs = file.tabs;
    vm.job = file.job;
    let mut picture = Picture::default();
    if let Some(info) = session.picture() {
        picture.aspect = info.aspect;
    }
    if let Some(f) = &failure {
        let kind = match f.kind {
            FailKind::NotFound => FaultKind::FileNotFound,
            FailKind::CannotRead => FaultKind::CannotReadFile,
            FailKind::CannotPlay => FaultKind::CannotPlayThisFile,
        };
        picture.error = Some((Fault::new(kind.clone()), f.reason.clone()));
        picture.error_help = f.help.map(str::to_owned);
        vm.faults.push(Fault::new(kind));
    }
    picture.alpha = session.has_alpha();
    vm.fact_strip = file.fact_strip;
    if picture.alpha
        && let Some(codec) = vm
            .fact_strip
            .cells
            .iter_mut()
            .find(|c| c.id == FactId::Codec)
    {
        codec.tags.push(FactTag::new(labels::ALPHA));
    }
    vm.picture = picture;
    vm.faults.extend(file.faults);
    vm.slow_decode = file.slow_decode;
    vm.marks = file.marks;
    vm.events = file.events;
    fill_playback(session, &mut vm);
    fill_captions(session, &mut vm);
    vm
}

/// The CAPTIONS section and the CC tag. Cue times are container seconds; the file timecode
/// counts from the container start.
fn fill_captions(session: &mut Session, vm: &mut ViewModel) {
    let start = session
        .media()
        .and_then(|m| m.container.start_time_secs)
        .unwrap_or(0.0);
    let transport = vm.transport.clone();
    let tc = move |secs: f64| {
        anyplay_ui::panels::timeline::timecode_at(&transport, (secs - start).max(0.0))
    };
    let (view, tag) = session.caption_view(&tc);
    vm.tabs.video.captions = view;
    if let Some(tag) = tag
        && let Some(codec) = vm
            .fact_strip
            .cells
            .iter_mut()
            .find(|c| c.id == FactId::Codec)
    {
        codec.tags.push(tag);
    }
}

/// The file length as timecode from zero, for the ANALYZE FILE row. Without a frame rate it is
/// unknown, and the row shows no length.
fn file_length(session: &Session) -> Option<String> {
    length_text(session, session.transport().duration)
}

/// The length of IN to OUT, for the ANALYZE RANGE row. `None` with no range.
fn range_length(session: &Session) -> Option<String> {
    let range = session.range();
    let duration = session.transport().duration;
    let length = range.end(duration) - range.start();
    if !range.is_set() || length <= 0.0 {
        return None;
    }
    // With no frame rate the row still works, and shows the length in seconds.
    length_text(session, length).or_else(|| {
        Some(anyplay_ui::clock::hms_millis(
            (length * 1000.0).round() as u64
        ))
    })
}

fn length_text(session: &Session, duration: f64) -> Option<String> {
    let rate = session.time.rate?;
    let tcr = anyplay_probe::TimecodeRate::new(rate)?;
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let frames = (duration * f64::from(rate.num) / f64::from(rate.den)).round() as u64;
    Some(tcr.frame_to_timecode(frames, false).to_string())
}

/// The meters and the timecode readout, which a file and a camera show the same way.
fn fill_playback(session: &mut Session, vm: &mut ViewModel) {
    let av = session.audio_view(vm.audio.true_peak_limit_dbtp);
    vm.audio = av.audio;
    vm.loudness = av.loudness;
    vm.faults.extend(av.faults);
    vm.marks
        .extend(av.cleared_clips.iter().map(|&seconds| Mark {
            seconds,
            level: Level::Warning,
        }));
    vm.marks.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    vm.marks
        .dedup_by(|a, b| a.seconds == b.seconds && a.level == b.level);
    let file_events = std::mem::take(&mut vm.events);
    vm.events = faults::join_events(file_events, av.events);
    vm.occurrences = anyplay_ui::model::group_occurrences(&vm.events);
    faults::count_uncounted(&mut vm.occurrences, &av.uncounted);
    let st = session.transport();
    let mut r = readout(&session.time, st.position);
    if session.is_live() {
        // Seconds since open, which need no frame rate: a stream does not give one.
        r.timecode = anyplay_ui::clock::hms(st.position.max(0.0) as u64);
    }
    vm.range = session.range();
    // The image demuxer gives a still a duration of one frame. A still has no length.
    let still = session.is_still();
    vm.transport = UiTransport {
        playing: st.playing && !still,
        speed: st.speed,
        position: if still { 0.0 } else { st.position },
        duration: if still { 0.0 } else { st.duration },
        timecode: r.timecode,
        drop_frame: r.drop_frame,
        frame_number: r.frame_number,
        frame_approximate: r.frame_approximate,
        frame_rate: r.frame_rate,
        first_frame: session.time.first_frame_secs,
        timecode_not_set: session.time.start.is_none(),
        clock_time: session.is_live(),
        still,
    };
}

/// The view of a camera session: the live bar, the device rows, no file jobs.
fn live_view_model(session: &mut Session, mut vm: ViewModel, phase: &LiveState) -> ViewModel {
    vm.session = UiSession::Live;
    vm.sources = session.sources();
    let names = session.live_names();
    let failed_names = names.clone();
    if let Some((camera, mode, _)) = &names {
        vm.top_bar.name = camera.clone();
        vm.top_bar.summary = mode.clone();
    }
    let file = session.file_view();
    vm.tabs = file.tabs;
    if let Some((camera, mode, audio)) = names {
        let text = |v: Option<String>| v.map_or(Field::NotSet, Field::Header);
        vm.tabs.file.rows = vec![
            Row::new(labels::VIDEO_IN, Field::Header(camera)),
            Row::new(labels::MODE, text(mode)),
            Row::new(
                labels::AUDIO_IN,
                Field::Header(audio.unwrap_or_else(|| labels::NO_AUDIO.to_owned())),
            ),
        ];
    }
    let mut picture = Picture::default();
    if let Some(info) = session.picture() {
        picture.aspect = info.aspect;
    }
    vm.live_wait = session.waiting_for().map(|m| match m {
        anyplay_capture::Media::Camera => AccessWait::Camera,
        anyplay_capture::Media::Microphone => AccessWait::Microphone,
    });
    let ndi_failed = session.ndi().and_then(|n| n.error.clone());
    let shown = match phase {
        // The NDI reason has its own line below.
        _ if ndi_failed.is_some() => None,
        LiveState::Failed(e) => Some(e),
        _ => session.live_video_fault(),
    };
    if let Some(e) = shown {
        let camera = failed_names
            .as_ref()
            .map_or("", |(camera, _, _)| camera.as_str());
        let mode = failed_names
            .as_ref()
            .and_then(|(_, mode, _)| mode.as_deref());
        let (kind, reason) = crate::live::fault(e, camera, mode);
        picture.error = Some((Fault::new(kind.clone()), reason));
        vm.faults.push(Fault::new(kind));
    }
    let color = {
        let report = session.video_report();
        let none = anyplay_probe::PlayerColor::default();
        crate::live_color::live_color(&crate::live_color::LiveColorInput {
            player: report.map_or(&none, |r| &r.color),
            pixel_format: report.and_then(|r| r.pixel_format.as_deref()),
            height: report
                .map(|r| r.height)
                .or_else(|| session.live_mode().map(|m| m.height)),
            overrides: session.color_overrides(),
        })
    };
    vm.tabs.color = color.tab;
    vm.fact_strip = crate::info::live_fact_strip(session.live_mode());
    vm.fact_strip.cells.push(color.cell);
    vm.picture = picture;
    vm.faults.extend(file.faults);
    vm.marks = file.marks;
    vm.events = file.events;
    if let Some(ndi) = session.ndi() {
        vm.no_decode = true;
        let error = match ndi_failed {
            Some(reason) => Some((FaultKind::CannotOpenMode(labels::NDI_SOURCE.into()), reason)),
            None => ndi.is_lost().then(|| (FaultKind::NoSignal, String::new())),
        };
        if let Some((kind, reason)) = error {
            vm.picture.error = Some((Fault::new(kind.clone()), reason));
            vm.faults.push(Fault::new(kind));
        }
        if let Some(f) = ndi.format {
            let text = labels::ndi_format(
                f.codec == anyplay_ndi_client::protocol::Codec::Hx,
                f.fps(),
                !f.progressive,
                f.bandwidth == anyplay_ndi_client::protocol::Bandwidth::Lowest,
            );
            vm.fact_strip.cells.push(FactCell {
                id: FactId::Codec,
                value: FactValue::Text(text),
                tags: Vec::new(),
            });
        }
        vm.events.extend(ndi.events());
        vm.events.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    if let Some(stream) = session.stream() {
        let clock = session.live_clock_now();
        vm.stream = Some(stream.view(std::time::Instant::now()));
        vm.top_bar.name = stream.spec().display_url();
        vm.top_bar.summary = None;
        vm.tabs.file.rows = stream.rows(clock);
        vm.fact_strip.cells.push(stream.fact_cell(clock));
        vm.events.extend(stream.events());
        vm.events.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    fill_playback(session, &mut vm);
    vm
}

/// `--play` runs with no sound device: the tap still meters, and a screenshot run stays quiet.
pub fn core_options(
    settings: &settings::Settings,
    devices: &[settings::AudioDevice],
    play: bool,
) -> anyplay_player::Options {
    let mut o = settings.options(devices);
    if play {
        o.audio_out = anyplay_player::AudioOut::Null;
    }
    o
}

/// Puts this window in the registry of ADR 0007. A QUIT from another window closes this one the
/// same way that its close button does, so the release steps run.
fn register_window(ctx: &egui::Context) -> Option<crate::ipc::Instance> {
    let ctx = ctx.clone();
    match crate::ipc::Registry::user().register(&crate::ipc::Registry::own_id(), move || {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }) {
        Ok(instance) => Some(instance),
        Err(e) => {
            // Cmd+Q then closes only this window. Nothing else depends on the registry.
            eprintln!("anyplay: no window registry: {e}");
            None
        }
    }
}

impl AnyPlay {
    pub fn new(cc: &eframe::CreationContext<'_>, cli: Cli, exit: Arc<Mutex<Option<i32>>>) -> Self {
        fonts::install(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        let loader = cc.get_proc_address.clone();
        // A test reads this to tell a VM with software GL from the reference machine.
        if std::env::var_os("ANYPLAY_TRACE").is_some_and(|v| !v.is_empty() && v != "0")
            && let Some(gl) = &cc.gl
        {
            use eframe::glow::HasContext;
            // SAFETY: the context is current on this thread inside the creation callback.
            let name = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
            eprintln!("anyplay-trace gl-renderer=\"{name}\"");
        }
        let surface = Surface::new(
            cc.egui_ctx.clone(),
            loader.unwrap_or_else(|| Arc::new(|_| std::ptr::null())),
        );
        let (s, ctx) = (surface.clone(), cc.egui_ctx.clone());
        let wake_ctx = cc.egui_ctx.clone();
        let (ls, lctx) = (surface.clone(), cc.egui_ctx.clone());
        let (ss, sctx) = (surface.clone(), cc.egui_ctx.clone());
        // The test flags run on the defaults and leave the user's file alone.
        let testing = cli.exit_after_first_frame
            || cli.exit_after_ms.is_some()
            || cli.screenshot.is_some()
            || cli.check_play
            || cli.play
            || cli.tab.is_some()
            || cli.release_cycles.is_some();
        let store = if testing {
            None
        } else {
            Store::default_path().map(Store::new)
        };
        let (persist, memory) = Persist::new(store);
        let exe = std::env::current_exe().ok();
        let persist = persist.with_portable(settings::portable_target(exe.as_deref(), |k| {
            std::env::var_os(k)
        }));
        theme::apply_setting(&cc.egui_ctx, persist.settings.theme);
        let audio_devices = if persist.settings.audio_output.is_some() {
            settings::audio_devices()
        } else {
            Vec::new()
        };
        let options = Arc::new(Mutex::new(core_options(
            &persist.settings,
            &audio_devices,
            cli.play,
        )));
        let mut session = Session::with_tools(
            settings::factory(options.clone(), move |o| {
                MpvPlayer::windowed(o, &s, &ctx).map(|p| Box::new(p) as Box<dyn Player>)
            }),
            Arc::new(RealTools::locate(None)),
            // Runs on a job thread: it only asks egui to repaint.
            Some(Arc::new(move || wake_ctx.request_repaint())),
        )
        .with_access(Arc::new(anyplay_capture::SystemRequester))
        .with_live(Arc::new(crate::live::SystemCapture), {
            let options = options.clone();
            Box::new(move |request, perms| {
                let base = options.lock().unwrap_or_else(|e| e.into_inner()).clone();
                MpvPlayer::windowed_live(request, perms, &base, &ls, &lctx)
                    .map(|p| Box::new(p) as Box<dyn Player>)
            })
        })
        .with_streams({
            let options = options.clone();
            Box::new(move |spec| {
                let base = options.lock().unwrap_or_else(|e| e.into_inner()).clone();
                MpvPlayer::windowed_stream(spec, &base, &ss, &sctx)
                    .map(|p| Box::new(p) as Box<dyn Player>)
            })
        });
        *session.memory_mut() = memory;
        session.set_ballistics(persist.settings.meter_ballistics());
        let mut shell = Shell::default();
        shell.view.right_width = persist.settings.right_width();
        shell.view.meter_height = persist.settings.meter_height();
        shell.view.workspace = crate::workspace::from_json(persist.settings.workspace.as_ref());
        shell.view.floats.icon = Some(Arc::new(window_icon()));
        // A test run stays out of the registry, so an operator's Cmd+Q never ends it.
        let ipc = (!cli.is_test_run())
            .then(|| register_window(&cc.egui_ctx))
            .flatten();
        let mut lut = crate::lut::Lut::default();
        lut.set_slots(persist.lut_slots());
        let mut app = Self {
            ndi_list: None,
            ndi_runtime_missing: false,
            ndi_plugin_failed: None,
            session,
            shell,
            surface,
            cli,
            started: Instant::now(),
            frames: 0,
            settled_frames: 0,
            trace: std::env::var_os("ANYPLAY_TRACE").is_some_and(|v| !v.is_empty() && v != "0"),
            drop_trace: crate::drop::DropTrace::default(),
            trace_printed: false,
            allocations: 0,
            was_fullscreen: None,
            alpha_view: persist.settings.alpha_view,
            framing: anyplay_ui::panels::picture::Framing::default(),
            guides: false,
            aids: Default::default(),
            scopes: anyplay_ui::model::ScopesView::default(),
            binned: Vec::new(),
            binner: {
                let ctx = cc.egui_ctx.clone();
                ScopeBinner::new(move || ctx.request_repaint())
            },
            persist,
            lost_windows: Default::default(),
            cues_shown: false,
            options,
            audio_devices,
            seek_at: None,
            play_check: PlayCheck::default(),
            cycles: None,
            meters_moving: false,
            hidden: false,
            ready_since: None,
            shot_asked: false,
            shot: Arc::default(),
            open_dialog: Default::default(),
            lut_dialog: Default::default(),
            captions_dialog: Default::default(),
            lut,
            lut_library: Vec::new(),
            color_unsaved: None,
            exit,
            _ipc: ipc,
        };
        if let (Some(total), Some(path)) = (app.cli.release_cycles, app.cli.open.clone()) {
            let (tx, ack) = std::sync::mpsc::channel();
            let wake = cc.egui_ctx.clone();
            // One line on stdin is the test's answer that it has measured.
            std::thread::spawn(move || {
                let mut line = String::new();
                while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
                    line.clear();
                    if tx.send(()).is_err() {
                        break;
                    }
                    wake.request_repaint();
                }
            });
            app.cycles = Some(Cycles {
                total,
                done: 0,
                phase: CyclePhase::Showing,
                frames_shown: 0,
                ack,
            });
            app.session.open(&path);
        } else if let Some(path) = app.cli.open.clone() {
            app.session.open(&path);
        } else if app.cli.camera {
            app.session.open_camera();
        }
        app
    }

    fn finish(&self, ctx: &egui::Context, code: i32) {
        let mut e = self.exit.lock().unwrap_or_else(|e| e.into_inner());
        if e.is_none() {
            *e = Some(code);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn send(&mut self, cmd: Cmd) {
        let now = self.started.elapsed().as_secs_f64();
        if matches!(cmd, Cmd::SeekTo(_) | Cmd::Scrub(_)) {
            self.seek_at = Some(Instant::now());
        }
        self.session.command(cmd, now);
    }

    /// The next player starts with the settings and the LUT, so a new file keeps the LUT.
    fn refresh_options(&mut self) {
        let mut o = core_options(&self.persist.settings, &self.audio_devices, self.cli.play);
        o.lut = self.lut.path().map(std::path::Path::to_path_buf);
        *self.options.lock().unwrap_or_else(|e| e.into_inner()) = o;
    }

    /// The running player takes the LUT now, and the next one at its start.
    fn lut_changed(&mut self) {
        self.refresh_options();
        self.session.set_lut(self.lut.path());
        self.surface.request_redraw();
    }

    /// A track picked while the CAPTIONS unit shows asks for its cues.
    fn caption_picked(&mut self) {
        if self.shell.view.shows(Unit::Tab(Tab::Captions), false) {
            self.session.ask_cues();
        }
    }

    /// Once per opening of SETTINGS, so a file copied in, or a slot that another window replaced,
    /// shows at the next one.
    fn read_luts(&mut self) {
        self.persist.reload_lut_slots();
        self.lut.set_slots(self.persist.lut_slots());
        self.lut_library = self
            .persist
            .luts_dir()
            .map(|d| crate::lut::library(&d))
            .unwrap_or_default();
    }

    fn act(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::OpenFileDialog => {
                self.open_dialog.open();
            }
            Action::OpenFile(path) => self.session.open(&path),
            Action::Close => self.session.close(),
            a @ (Action::Pause
            | Action::PlayPause
            | Action::PlayBackward
            | Action::ShuttleForward) => {
                if let Some(cmd) = crate::transport::cmd_for(&a) {
                    self.send(cmd);
                }
            }
            Action::SetFullscreen(on) => {
                for cmd in fullscreen_commands(on) {
                    ctx.send_viewport_cmd(cmd);
                }
            }
            // The window close frees the session first (SPEC 10.2), so this serves EXIT and Cmd+W.
            Action::Exit => self.finish(ctx, 0),
            Action::NewWindow => {
                if let Err(e) = crate::spawn::new_empty_window() {
                    eprintln!("new window: {e}");
                }
            }
            Action::QuitAll => {
                let registry = crate::ipc::Registry::user();
                registry.quit_others(&crate::ipc::Registry::own_id());
                self.finish(ctx, 0);
            }
            // Fullscreen has no place for these two panels.
            Action::OpenSettings | Action::ToggleShortcuts if self.shell.view.was_fullscreen => {}
            Action::OpenSettings => {
                self.shell.view.settings_open = true;
                self.read_luts();
            }
            Action::MakePortable => {
                if let Err(e) = self.persist.make_portable(self.session.memory()) {
                    eprintln!("settings: cannot make the portable folder: {e}");
                }
                self.read_luts();
            }
            Action::ToggleShortcuts => {
                self.shell.view.shortcuts_open = !self.shell.view.shortcuts_open;
            }
            Action::OpenHelp => crate::help::open(ctx),
            Action::SetSpeed(s) => self.send(Cmd::SetSpeed(s)),
            Action::StepForward => self.send(Cmd::StepForward),
            Action::StepBack => self.send(Cmd::StepBack),
            Action::GoToStart => self.send(Cmd::GoToStart),
            Action::GoToEnd => self.send(Cmd::GoToEnd),
            Action::SeekTo(t) => self.send(Cmd::SeekTo(t)),
            Action::Scrub(t) => {
                self.send(Cmd::SetScrub(scrub_mode(self.persist.settings.scrub)));
                self.send(Cmd::Scrub(t));
            }
            a @ (Action::MarkIn
            | Action::MarkOut
            | Action::SetIn(_)
            | Action::SetOut(_)
            | Action::ClearIn
            | Action::ClearOut
            | Action::ClearRange
            | Action::ToggleLoop) => {
                self.session.range_action(&a);
            }
            Action::ToggleSolo(n) => self.session.toggle_solo(n),
            Action::ToggleMute(n) => self.session.toggle_mute(n),
            Action::CycleRoute(n) => self.session.cycle_route(n),
            Action::ResetMeters => self.session.reset_meters(),
            Action::ClearClip(ch) => self.session.clear_clip(ch),
            Action::SetVolume(db) => self.session.set_volume(db),
            Action::AnalyzeFile => self.session.measure_file(),
            Action::AnalyzeRange => self.session.measure_range(),
            Action::CancelJob => self.session.cancel_measure(),
            Action::CopyText(text) => copy_text(ctx, &text),
            Action::OpenInNewWindow(path) => {
                if let Err(e) = crate::spawn::new_window(&path) {
                    eprintln!("new window: {e}");
                }
            }
            Action::Fault(kind) => self.session.note_fault(kind, std::time::Instant::now()),
            // The panel opens with the default filled in, so Enter opens it.
            Action::OpenCamera => {
                self.session.refresh_devices();
                self.shell.view.settings_open = false;
                self.shell.view.source.show();
            }
            Action::OpenStream(spec) => {
                self.persist.stream_opened(&spec, self.session.memory());
                self.session.open_stream(spec);
            }
            Action::OpenSource { id, mode, audio } => {
                self.session.open_source(&id, mode, audio.as_deref());
                self.persist.pairing_changed(self.session.memory());
            }
            Action::RefreshDevices => self.session.refresh_devices(),
            Action::RefreshAudioOutputs => self.audio_devices = settings::audio_devices(),
            // The paint reads the view from here, and the file keeps it for the next window.
            Action::SetAlphaView(v) => {
                self.alpha_view = v;
                change_setting(
                    &mut self.persist,
                    Setting::AlphaView(v),
                    &self.audio_devices,
                    self.session.memory(),
                );
            }
            Action::SetGuides(on) => self.guides = on,
            Action::SetAids(aids) => self.aids = aids,
            Action::ToggleScopeKind(kind) => self.scopes.kinds = self.scopes.toggled(kind),
            Action::SetScopeMode(mode) => {
                // MONO bins carry no color, so the frame bins again.
                self.scopes.mode = mode;
                self.scopes.data.clear();
                self.surface.read_scope_again();
            }
            Action::SetScopeOverlay(on) => self.scopes.overlay = on,
            Action::SetSetting(s) => {
                if let anyplay_ui::action::Setting::InstallNdi(on) = s {
                    self.ndi_plugin_failed = (!on).then(crate::ndi::remove_plugin).flatten();
                }
                if let anyplay_ui::action::Setting::Theme(t) = s {
                    theme::apply_setting(ctx, t);
                }
                change_setting(
                    &mut self.persist,
                    s,
                    &self.audio_devices,
                    self.session.memory(),
                );
                self.session
                    .set_ballistics(self.persist.settings.meter_ballistics());
                if let anyplay_ui::action::Setting::Captions(c) = s {
                    self.set_caption_style(&c);
                }
                self.refresh_options();
            }
            Action::OverrideColor(tag, n) => {
                self.session
                    .override_color(crate::color::field(tag), crate::color::choice(tag, n));
                self.surface.read_scope_again();
            }
            Action::ColorAuto => {
                self.session.color_auto();
                self.surface.read_scope_again();
            }
            Action::LoadLut => {
                let start = self.persist.luts_dir();
                self.lut_dialog.open_with(move || crate::lut::pick(start));
            }
            Action::LoadLutFile(path) => {
                self.lut.load(&path);
                self.lut_changed();
            }
            Action::ToggleCaptions => self.session.toggle_captions(),
            Action::NextCaptionTrack => {
                self.session.next_caption_track();
                self.caption_picked();
            }
            // A refused change (live, a job running, one track) leaves everything as it is.
            Action::PickAudioTrack(pick) => {
                let _ = self.session.pick_audio_track(pick);
            }
            Action::NextAudioTrack => {
                let _ = self.session.next_audio_track();
            }
            Action::ShowCaptions(on) => self.session.show_captions(on),
            Action::SelectCaptionTrack(sid) => {
                self.session.select_caption_track(sid);
                self.caption_picked();
            }
            Action::ShowTab(Tab::Captions) | Action::ReadCues => self.session.ask_cues(),
            Action::CancelCues => self.session.cancel_cues(),
            Action::OpenCaptionsDialog => self.captions_dialog.open_with(crate::captions::pick),
            Action::ClearLut => {
                self.lut.clear();
                self.lut_changed();
            }
            Action::SetLutSlot(i) => {
                self.lut.select_slot(i);
                self.lut_changed();
            }
            Action::PickColor => {
                crate::color_picker::open(ctx, self.persist.settings.captions.hex);
            }
            Action::LoadFactoryLut(i) => {
                self.lut.load_factory(i);
                self.lut_changed();
            }
            // The picture keeps its LUT, so only the file changes.
            Action::ReplaceLutSlot(i) => {
                self.lut.replace_slot(i);
                self.persist
                    .set_lut_slots(self.lut.slots(), self.session.memory());
            }
            Action::ResetLutSlots => {
                self.lut.reset_slots();
                self.persist
                    .set_lut_slots(self.lut.slots(), self.session.memory());
            }
            Action::SetRightWidth(w) => self.persist.set_right_width(w, self.session.memory()),
            Action::WorkspaceChanged => self.save_workspace(),
            Action::SetMeterHeight(h) => self.persist.set_meter_height(h, self.session.memory()),
            // Other actions belong to the tickets that wire them.
            _ => {}
        }
    }

    fn set_caption_style(&mut self, c: &CaptionSettings) {
        let fonts = crate::captions::fonts_dir();
        self.session
            .set_caption_style(&crate::captions::mpv_options(c, fonts.as_deref()));
    }

    /// A drag in the color picker gives a color each frame, so the file is written when it rests.
    fn take_picked_color(&mut self, ctx: &egui::Context) {
        if let Some(hex) = crate::color_picker::take() {
            let captions = CaptionSettings {
                text: CaptionColor::Hex,
                hex,
                ..self.persist.settings.captions
            };
            let setting = anyplay_ui::action::Setting::Captions(captions);
            self.persist.set(setting, &self.audio_devices);
            self.set_caption_style(&captions);
            self.refresh_options();
            self.color_unsaved = Some(Instant::now());
        }
        match self.color_unsaved.map(|at| at.elapsed()) {
            Some(rest) if rest >= COLOR_REST => {
                self.persist.sheet_closed(self.session.memory());
                self.color_unsaved = None;
            }
            Some(rest) => ctx.request_repaint_after(COLOR_REST - rest),
            None => {}
        }
    }

    fn save_workspace(&mut self) {
        self.persist
            .set_workspace(&self.shell.view.workspace, self.session.memory());
    }

    /// A unit whose window is on no monitor comes back to the main window.
    fn dock_lost_windows(&mut self, ctx: &egui::Context) {
        let windows = ctx.input(|i| i.raw.viewports.clone());
        let out = |w: &anyplay_ui::workspace::Workspace, k| !w.in_scopes_tab(k);
        let was_out: Vec<_> = anyplay_scopes::ScopeKind::ALL
            .into_iter()
            .filter(|k| out(&self.shell.view.workspace, *k))
            .collect();
        let (docked, wait) =
            self.lost_windows
                .check(&mut self.shell.view, Instant::now(), |unit| {
                    let info = windows.get(&anyplay_ui::dock::viewport_id(unit))?;
                    crate::workspace::on_monitor(info)
                });
        if docked {
            // A scope that is off would go back to the tab and not show.
            for k in was_out {
                if !out(&self.shell.view.workspace, k) && !self.scopes.is_on(k) {
                    self.scopes.kinds = self.scopes.toggled(k);
                }
            }
            self.save_workspace();
            ctx.request_repaint();
        } else if wait {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn run_cycles(&mut self, ctx: &egui::Context) {
        let Some(c) = self.cycles.as_mut() else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(20));
        match c.phase {
            CyclePhase::Showing => {
                if matches!(
                    self.session.state(),
                    State::Ready { .. } | State::Failed { .. }
                ) {
                    c.frames_shown += 1;
                    // A few frames, so that the picture was drawn through the render context.
                    if c.frames_shown >= 5 {
                        c.frames_shown = 0;
                        if self.cli.play_backward {
                            if let Some(p) = self.session.player_mut() {
                                p.run_ring_always();
                            }
                            let now = self.started.elapsed().as_secs_f64();
                            self.session.command(Cmd::SeekTo(CYCLE_BACK_FROM_S), now);
                            c.phase = CyclePhase::Backward {
                                since: Instant::now(),
                                frames: 0,
                            };
                        } else {
                            self.session.close();
                            c.phase = CyclePhase::Releasing;
                        }
                    }
                }
            }
            CyclePhase::Backward {
                since,
                ref mut frames,
            } => {
                // The press waits for the seek, as the operator's does.
                let t = self.session.transport();
                if !t.playing && (t.position - CYCLE_BACK_FROM_S).abs() < 0.1 {
                    let now = self.started.elapsed().as_secs_f64();
                    self.session.command(Cmd::PlayBackward, now);
                }
                *frames += u32::from(self.session.player_ref().is_some_and(|p| p.ring_play()));
                if *frames >= 5 {
                    self.session.close();
                    c.phase = CyclePhase::Releasing;
                } else if since.elapsed() > Duration::from_secs(20) {
                    eprintln!("anyplay: no kept pictures in 20 s of backward play");
                    self.cycles = None;
                    self.finish(ctx, 1);
                }
            }
            CyclePhase::Releasing => {
                // The render context frees in a paint callback, so the loop must keep painting.
                if !self.session.release_pending() {
                    c.done += 1;
                    println!("cycle-closed {}", c.done);
                    use std::io::Write;
                    let _ = std::io::stdout().flush();
                    c.phase = CyclePhase::Waiting;
                }
            }
            CyclePhase::Waiting => {
                if c.ack.try_recv().is_ok() {
                    if c.done >= c.total {
                        self.cycles = None;
                        self.finish(ctx, 0);
                    } else if let Some(path) = self.cli.open.clone() {
                        c.phase = CyclePhase::Showing;
                        self.session.open(&path);
                    }
                }
            }
        }
    }

    fn run_play_check(&mut self, ctx: &egui::Context) {
        if !self.cli.check_play {
            return;
        }
        let press = |ctx: &egui::Context| {
            ctx.input_mut(|i| {
                i.events.push(egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: Some(egui::Key::Space),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
            })
        };
        let ready = matches!(self.session.state(), State::Ready { .. });
        let c = &mut self.play_check;
        match c.stage {
            0 if ready => {
                press(ctx);
                c.stage = 1;
                c.since = Some(Instant::now());
            }
            1 if c
                .since
                .is_some_and(|t| t.elapsed() > Duration::from_millis(700)) =>
            {
                press(ctx);
                c.stage = 2;
                c.since = Some(Instant::now());
            }
            2 if c
                .since
                .is_some_and(|t| t.elapsed() > Duration::from_millis(300)) =>
            {
                let st = self.session.transport();
                let ok = st.position > 0.0 && !st.playing;
                println!(
                    "play check: position {:.3} s, playing {}",
                    st.position, st.playing
                );
                c.stage = 3;
                self.finish(ctx, if ok { 0 } else { 1 });
            }
            _ => {}
        }
        if self.play_check.stage < 3 {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// The backward shuttle moves on ticks, and a rate limited seek waits for one, so the window
    /// repaints for them. Forward play repaints on mpv's frame callback.
    fn keep_awake(&self, ctx: &egui::Context, vm: &ViewModel) {
        let backward = vm.transport.playing && vm.transport.speed < 0.0;
        let seeking = self
            .seek_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(400));
        // A transient fault must leave the strip with no other event to wake the window.
        if self.session.has_transient() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let stream = vm.stream.as_ref().map(|s| &s.status);
        if let Some(wait) = opening_repaint(self.session.state(), stream) {
            ctx.request_repaint_after(wait);
        }
        // An NDI source changes its state on its own thread.
        if self.session.ndi().is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if backward || seeking || self.meters_moving {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    /// `--screenshot`: asks for the window once the picture has had a few frames, then saves it.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.cli.screenshot.clone() else {
            return;
        };
        let shot = self.shot.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(img) = shot {
            let code = match save_ppm(&path, &img) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("screenshot: {e}");
                    1
                }
            };
            self.finish(ctx, code);
            return;
        }
        match self.session.state() {
            State::Ready { .. }
            | State::Failed { .. }
            | State::Live(LiveState::Ready | LiveState::Failed(_) | LiveState::NoCamera) => {
                let since = *self.ready_since.get_or_insert_with(Instant::now);
                // The meters need time to move once playback starts.
                let wait = if self.cli.play { 1500 } else { 600 };
                if since.elapsed() > Duration::from_millis(wait) {
                    if !self.shot_asked {
                        self.shot_asked = true;
                        let (slot, c) = (self.shot.clone(), ctx.clone());
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::ScreenshotCallback::new(move |img| {
                                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(img);
                                c.request_repaint();
                            }),
                        ));
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            _ => {}
        }
    }

    /// The flags that tests use to end a run.
    fn check_exit(&mut self, ctx: &egui::Context) {
        if let Some(ms) = self.cli.exit_after_ms {
            let end = Duration::from_millis(ms);
            match end.checked_sub(self.started.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => {
                    if self.trace && self.exit.lock().is_ok_and(|e| e.is_none()) {
                        // The frame that ends the run is the deadline timer, not a repaint cause.
                        // A hidden window draws no such frame.
                        eprintln!(
                            "anyplay-trace frames={} settled-frames={} dropped={}",
                            self.frames,
                            self.settled_frames.saturating_sub(u64::from(!self.hidden)),
                            self.session.dropped_frames()
                        );
                    }
                    self.finish(ctx, 0);
                }
            }
        }
        if !self.cli.exit_after_first_frame {
            return;
        }
        match self.session.state() {
            State::Ready { .. } => {
                if let Some(info) = self.session.picture() {
                    self.surface
                        .set_native_size(info.width as i32, info.height as i32);
                    self.surface.arm_check();
                }
                if self.surface.check_read() == Some(0) {
                    if self.exit.lock().is_ok_and(|e| e.is_none()) {
                        println!("frame 0 on screen: ok");
                    }
                    self.finish(ctx, 0);
                    return;
                }
            }
            State::Failed { failure, .. } => {
                eprintln!("open failed: {}", failure.reason);
                self.finish(ctx, 1);
                return;
            }
            _ => {}
        }
        if self.started.elapsed() > FIRST_FRAME_TIMEOUT {
            eprintln!("frame 0 expected, read {:?}", self.surface.check_read());
            self.finish(ctx, 1);
        } else {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
    }

    /// Reads what the player, the probe and the jobs did, and frees what has closed.
    fn poll_session(&mut self, ctx: &egui::Context) {
        let was_opening = matches!(self.session.state(), State::Opening { .. });
        self.session.poll();
        if was_opening && let State::Ready { path } = self.session.state() {
            let path = path.clone();
            self.persist.file_opened(&path, self.session.memory());
        }
        if let Some(left) = self.session.opening_deadline(Instant::now()) {
            ctx.request_repaint_after(left);
        }
        self.session.poll_stream(Instant::now());
        self.session.reap();
        self.list_ndi(ctx);
        if was_opening
            && matches!(self.session.state(), State::Ready { .. })
            && (self.persist.settings.play_on_open || self.cli.play)
        {
            self.send(Cmd::Play);
        }
        // `--tab`: as a press on the tab, once the file is open.
        if was_opening
            && matches!(self.session.state(), State::Ready { .. })
            && let Some(tab) = self.cli.tab
        {
            self.shell.view.tab = tab;
            self.act(ctx, Action::ShowTab(tab));
        }
        if was_opening
            && !self.trace_printed
            && let Some(t) = self.session.first_frame_time()
        {
            self.trace_printed = true;
            if self.trace {
                eprintln!("anyplay-trace first-frame-ms={}", t.as_millis());
            }
        }
    }

    /// NDI discovery runs while VIDEO IN or AUDIO IN shows its list, and only then.
    fn list_ndi(&mut self, ctx: &egui::Context) {
        if !self.shell.view.source.open {
            self.ndi_list = None;
            return;
        }
        if self.ndi_list.is_none()
            && let Some(program) = crate::ndi::helper_program()
        {
            let ctx = ctx.clone();
            self.ndi_list = Some(crate::ndi::Discovery::start(&program, move || {
                ctx.request_repaint()
            }));
        }
        if let Some(list) = &self.ndi_list {
            self.ndi_runtime_missing = list.runtime_missing();
            if let Some(sources) = list.take() {
                self.session.set_ndi_sources(sources);
            }
        }
    }

    fn tick(&mut self) {
        self.meters_moving = self.session.tick(self.started.elapsed().as_secs_f64());
    }

    fn take_open_with(&mut self, ctx: &egui::Context) {
        for a in crate::open_with::take(ctx, self.session.state()) {
            self.act(ctx, a);
        }
    }

    fn poll_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.open_dialog.poll(ctx) {
            self.session.open(&path);
        }
        if let Some(path) = self.lut_dialog.poll(ctx) {
            self.lut.load(&path);
            self.lut_changed();
        }
        if let Some(path) = self.captions_dialog.poll(ctx) {
            match self.session.add_captions(&path) {
                Ok(()) => self.caption_picked(),
                Err(e) => eprintln!("open captions: {e}"),
            }
        }
    }

    /// The part of a frame that goes on with no picture. The input of `ctx` is that of the last
    /// frame on screen, so nothing here reads keys or drops.
    fn work_hidden(&mut self, ctx: &egui::Context) {
        self.take_open_with(ctx);
        self.tick();
        // The first time over the limit, the range and the drops are noted when the view is built.
        view_model_for(
            &mut self.session,
            false,
            &self.persist.settings,
            &self.audio_devices,
        );
        self.poll_dialogs(ctx);
        self.check_exit(ctx);
        // The render context is made and freed in a paint callback.
        if self.surface.has_pending() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        if !matches!(self.session.state(), State::Empty) || self.session.release_pending() {
            ctx.request_repaint_after(HIDDEN_PACE);
        }
        // The next trace line counts the allocations of its own frame.
        if self.trace {
            self.allocations = crate::alloc_count::count();
        }
    }
}

impl eframe::App for AnyPlay {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let down = ctx.input(|i| i.keys_down.clone());
        release_keys_on_fullscreen_change(&mut self.was_fullscreen, raw_input, down);
        if raw_input.viewport_id == egui::ViewportId::ROOT {
            raw_input.events.extend(self.shell.view.floats.take_keys());
        }
    }

    /// Runs before each `ui`, and alone while the window is hidden.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        self.session.set_hidden(self.hidden);
        self.poll_session(ctx);
        self.take_picked_color(ctx);
        if self.hidden {
            self.work_hidden(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        if self.trace {
            let allocations = crate::alloc_count::count().saturating_sub(self.allocations);
            // `causes` and `events` tell an OS-driven redraw (a VM runner) from an app repaint.
            let events = ctx.input(|i| {
                i.raw
                    .events
                    .iter()
                    .map(|e| {
                        let d = format!("{e:?}");
                        d.split(|c: char| !c.is_alphanumeric())
                            .next()
                            .unwrap_or("")
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
            });
            eprintln!(
                "anyplay-trace frame={} at-ms={} causes={:?} events={events:?} focused={:?} allocations={allocations}",
                self.frames,
                self.started.elapsed().as_millis(),
                ctx.repaint_causes(),
                ctx.input(|i| i.raw.focused),
            );
            if let Some((renders, reads)) = self.surface.take_counts() {
                eprintln!("anyplay-trace renders-per-s={renders} scope-reads-per-s={reads}");
            }
            let frame = ctx.input(|i| crate::drop::DropFrame {
                at: self.started.elapsed(),
                hovered: i.raw.hovered_files.len(),
                dropped: i.raw.dropped_files.len(),
                focused: i.focused,
                dialog: self.open_dialog.is_pending() || self.lut_dialog.is_pending(),
            });
            for line in self.drop_trace.observe(frame) {
                eprintln!("{line}");
            }
            self.allocations = crate::alloc_count::count();
        }
        if self.started.elapsed() > SETTLE {
            self.settled_frames += 1;
        }
        self.run_play_check(&ctx);
        self.run_cycles(&ctx);
        for b in keys::poll(&ctx) {
            match b {
                Binding::Action(a) => self.act(&ctx, a),
                // The arrows and Space belong to the panel while it is open.
                Binding::Transport(c) if !self.shell.view.source.open => self.send(c),
                Binding::Transport(_) => {}
                Binding::Jump(n) => {
                    let duration = self.session.transport().duration;
                    if let Some(c) = keys::jump_cmd(n, duration, self.session.is_live()) {
                        self.send(c);
                    }
                }
                Binding::Channel(_)
                | Binding::ResetZoom
                | Binding::AlphaView
                | Binding::Fullscreen
                | Binding::MeterOverlay
                | Binding::Guides
                | Binding::ScopeOverlay
                | Binding::FalseColor
                | Binding::Peaking => {}
            }
        }
        self.take_open_with(&ctx);
        // After the keys, so a seek of this frame counts from this frame. A hidden window had its
        // tick in `logic`.
        if !self.hidden {
            self.tick();
        }

        let panels_open = (
            self.shell.view.settings_open,
            self.shell.view.shortcuts_open,
        );
        let mut vm = view_model_for(
            &mut self.session,
            panels_open.0,
            &self.persist.settings,
            &self.audio_devices,
        );
        if panels_open.1 && vm.shortcuts.is_empty() {
            vm.shortcuts = crate::keys::shortcut_rows();
        }
        if self.shell.view.source.open {
            self.session.watch_devices();
            ctx.request_repaint_after(HIDDEN_PACE * 10);
            vm.sources = self.session.sources();
        }
        vm.drop = crate::drop::hover(&ctx, || crate::drop::native_pointer(&ctx));
        vm.picture.alpha_view = self.alpha_view;
        vm.settings.lut = self.lut.view();
        vm.settings.lut.library = self.lut_library.clone();
        vm.settings.color_picker = crate::color_picker::AVAILABLE;
        vm.settings.lut.status = self.session.lut_status();
        vm.settings.portable = self.persist.portable_view();
        if panels_open.0 {
            vm.settings.ndi = crate::ndi::plugin_view(
                self.ndi_runtime_missing,
                self.ndi_plugin_failed.as_deref(),
            );
        }
        vm.tabs.color.lut = self.lut.name();
        vm.tabs.color.lut_status = vm.settings.lut.status.clone();
        vm.tabs.color.lut_fault = vm.settings.lut.fault.clone();
        vm.fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        vm.picture.guides = self.guides;
        vm.picture.aids = self.aids;
        let captions = Unit::Tab(Tab::Captions);
        let cue_tab = self.shell.view.shows(captions, vm.fullscreen);
        vm.tabs.captions = self.session.cue_list(cue_tab);
        let (matrix, range) = self.session.signal();
        vm.scopes = scopes_view(&self.scopes, matrix, range);
        let video_layer = ctx.layer_painter(anyplay_ui::panels::picture::video_layer());
        // The place of the video, under what the shell paints in this layer.
        let video_slot = video_layer.add(egui::Shape::Noop);
        let out = self.shell.show(ui, &vm);
        // The SETTINGS button opens the panel in the shell and sends no action.
        if self.shell.view.settings_open && !panels_open.0 {
            self.read_luts();
        }
        if panels_open
            != (
                self.shell.view.settings_open,
                self.shell.view.shortcuts_open,
            )
        {
            // A panel opened in this frame drew from the closed view; the next frame fills it.
            ctx.request_repaint();
        }
        self.surface.set_scopes_wanted(out.scopes_wanted);
        // A scope that came on screen needs a read, also on a paused frame.
        // Also when the set shrinks: the bins on the way are for the old set and are dropped.
        if out.scope_kinds != self.binned {
            self.surface.read_scope_again();
        }
        self.scopes
            .data
            .retain(|d| out.scope_kinds.contains(&d.kind()));
        self.binned = out.scope_kinds.clone();
        if !out.scopes_wanted {
            self.scopes.data.clear();
            self.binner.clear();
        } else {
            let what = BinFor {
                kinds: out.scope_kinds,
                mode: self.scopes.mode,
            };
            if let Some(frame) = self.surface.take_scope_frame() {
                self.binner.submit(frame, what.clone(), vm.scopes.matrix);
            }
            // The worker wakes the UI when the bins are made; they show on that frame.
            if let Some(data) = self.binner.take(&what) {
                self.scopes.data = data.into_iter().map(Arc::new).collect();
            }
        }
        if out.framing != self.framing {
            self.framing = out.framing;
            let c = out.framing.center;
            self.session.set_framing(
                f64::from(out.framing.zoom),
                (f64::from(c.x), f64::from(c.y)),
            );
            self.surface.request_redraw();
        }
        self.surface
            .set_aids(self.aids, vm.scopes.matrix, out.framing.zoom);
        let picture = if vm.picture.alpha && vm.picture.error.is_none() {
            let parts = crate::video::alpha_parts(
                out.picture_rect,
                vm.picture.aspect,
                self.alpha_view,
                self.persist.settings.alpha_background,
                ctx.pixels_per_point(),
            );
            self.surface.alpha_callback(out.picture_rect, parts)
        } else {
            self.surface.paint_callback(out.video_rect)
        };
        video_layer
            .with_clip_rect(out.picture_rect)
            .set(video_slot, picture);

        wake_after_actions(&ctx, out.actions.len());
        for action in out.actions {
            self.act(&ctx, action);
        }
        // A unit that a drag, a hide or a window brought into view did not send ShowTab.
        let cues_shown = self.shell.view.shows(captions, vm.fullscreen);
        if cues_shown && !self.cues_shown {
            self.session.ask_cues();
            ctx.request_repaint();
        }
        self.cues_shown = cues_shown;
        self.dock_lost_windows(&ctx);
        if self.persist.take_save_failed() {
            self.session
                .note_fault(FaultKind::SettingsNotSaved, Instant::now());
            ctx.request_repaint();
        }
        self.poll_dialogs(&ctx);
        self.check_exit(&ctx);
        self.screenshot(&ctx);
        self.keep_awake(&ctx, &vm);
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        // A window that moved in the last second is not in the file yet.
        if self.shell.view.floats.unsaved() {
            self.save_workspace();
        }
        // The GL context is current here: the render context frees now, then the core.
        crate::color_picker::close();
        if self.color_unsaved.is_some() {
            self.persist.sheet_closed(self.session.memory());
        }
        self.session.close();
        if let Some(gl) = gl {
            self.surface.flush(gl);
        }
        if let Some(list) = self.ndi_list.take() {
            list.finish();
        }
        self.session.wait_released(EXIT_RELEASE_WAIT);
    }
}

/// 256 px is enough for the title bar, taskbar and Dock; the master is 1024 px.
const WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../packaging/brand/anyplay-256.png");

/// The smallest window in a window. Fullscreen has no minimum.
const MIN_WINDOW: [f32; 2] = [1280.0, 720.0];

/// The viewport commands that enter or leave fullscreen, in the order they are sent: the
/// minimum size goes first when entering and last when leaving, so the OS never sees a window
/// that is both fullscreen and under its own minimum.
pub fn fullscreen_commands(on: bool) -> Vec<egui::ViewportCommand> {
    let min = |v: [f32; 2]| egui::ViewportCommand::MinInnerSize(egui::vec2(v[0], v[1]));
    if on {
        vec![min([0.0, 0.0]), egui::ViewportCommand::Fullscreen(true)]
    } else {
        vec![egui::ViewportCommand::Fullscreen(false), min(MIN_WINDOW)]
    }
}

/// macOS drops the key-up of a key held as the fullscreen animation starts, and egui then reads
/// the next press of that key as a repeat, which the toggle ignores. So a fullscreen change
/// releases every key egui holds down, before this pass's own key events.
pub fn release_keys_on_fullscreen_change(
    was: &mut Option<bool>,
    raw_input: &mut egui::RawInput,
    down: impl IntoIterator<Item = egui::Key>,
) {
    let now = raw_input
        .viewports
        .get(&raw_input.viewport_id)
        .and_then(|v| v.fullscreen);
    let changed = was.is_some() && now.is_some() && *was != now;
    if now.is_some() {
        *was = now;
    }
    if !changed {
        return;
    }
    let releases = down.into_iter().map(|key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    raw_input.events.splice(0..0, releases);
}

/// The size when the operator restores the maximized window, and the size of a quiet run.
const RESTORED_WINDOW: [f32; 2] = [1440.0, 900.0];

/// Without an icon eframe shows its own egui logo.
fn window_icon() -> egui::IconData {
    // A build-time asset: the tests decode it, so this cannot fail in a tested build.
    eframe::icon_data::from_png_bytes(WINDOW_ICON_PNG).expect("window icon PNG")
}

fn native_options(maximized: bool) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AnyPlay")
            .with_icon(window_icon())
            .with_inner_size(RESTORED_WINDOW)
            .with_maximized(maximized)
            .with_min_inner_size(MIN_WINDOW),
        ..Default::default()
    }
}

pub fn run(cli: Cli) -> i32 {
    let exit = Arc::new(Mutex::new(None));
    let exit2 = exit.clone();
    // A quiet run keeps one size, so captures and memory figures do not follow the display.
    let options = native_options(!crate::dialog::is_quiet(&cli));
    let quiet_cli = cli.clone();
    crate::open_with::install();
    let result = eframe::run_native(
        "anyplay",
        options,
        Box::new(move |cc| Ok(Box::new(AnyPlay::new(cc, cli, exit2)))),
    );
    if let Err(e) = result {
        eprintln!("anyplay: cannot open the window: {e}");
        crate::dialog::window_failed(&e.to_string(), &quiet_cli);
        return 1;
    }
    exit.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(0)
}

/// Binary PPM: no image crate and no child process for a dev aid.
fn save_ppm(path: &Path, img: &egui::ColorImage) -> Result<(), String> {
    let [w, h] = img.resolution();
    let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in img.pixels() {
        data.extend_from_slice(&[p.r(), p.g(), p.b()]);
    }
    std::fs::write(path, data).map_err(|e| e.to_string())
}

/// Actions run after the frame is drawn, so what they change shows only on the next frame. A
/// paused window with settled meters asks for no repaint, and the old picture would stay up.
fn wake_after_actions(ctx: &egui::Context, count: usize) {
    if count > 0 {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listener_with_no_sender_paints_slowly() {
        let opening = State::Live(LiveState::Opening);
        let tenth = Some(Duration::from_millis(100));
        assert_eq!(opening_repaint(&opening, None), tenth);
        assert_eq!(
            opening_repaint(&opening, Some(&StreamStatus::Connecting)),
            tenth
        );
        assert_eq!(
            opening_repaint(&opening, Some(&StreamStatus::WaitingForSender)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            opening_repaint(&State::Live(LiveState::WaitingForAccess), None),
            tenth
        );
        assert_eq!(opening_repaint(&State::Live(LiveState::Ready), None), None);
        assert_eq!(opening_repaint(&State::Empty, None), None);
    }

    fn gray_frame(w: usize, h: usize) -> crate::video::ScopeFrame {
        crate::video::ScopeFrame {
            width: w,
            height: h,
            rgb: vec![128; w * h * 3],
        }
    }

    #[test]
    fn scope_binning_off_the_ui_thread() {
        use anyplay_scopes::{Matrix, ScopeKind, TraceMode};
        let (tx, rx) = std::sync::mpsc::channel();
        let binner = ScopeBinner::new(move || {
            let _ = tx.send(std::thread::current().id());
        });
        let what = BinFor {
            kinds: vec![ScopeKind::Waveform, ScopeKind::Vectorscope],
            mode: TraceMode::default(),
        };
        binner.submit(gray_frame(64, 8), what.clone(), Matrix::Bt709);
        let on = rx.recv_timeout(Duration::from_secs(5)).expect("binned");
        assert_ne!(on, std::thread::current().id(), "bins on the worker");
        let data = binner.take(&what).expect("a result");
        assert_eq!(
            data,
            bin_scopes(&gray_frame(64, 8), &what.kinds, what.mode, Matrix::Bt709)
        );
        assert_eq!(data.len(), 2, "one set of bins for each scope that is on");
        assert_eq!(binner.take(&what), None, "taken once");
        // Bins for other scopes than the ones on screen are dropped.
        let other = BinFor {
            kinds: vec![ScopeKind::Histogram],
            mode: what.mode,
        };
        binner.submit(gray_frame(64, 8), other, Matrix::Bt709);
        rx.recv_timeout(Duration::from_secs(5)).expect("binned");
        assert_eq!(binner.take(&what), None);
        // Bins not taken when the scopes go off are dropped.
        binner.submit(gray_frame(64, 8), what.clone(), Matrix::Bt709);
        rx.recv_timeout(Duration::from_secs(5)).expect("binned");
        binner.clear();
        assert_eq!(binner.take(&what), None);
        // The drop ends the worker.
        drop(binner);
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn scope_data_is_shared_not_copied() {
        use anyplay_scopes::{Matrix, ScopeKind, TraceMode};
        let state = anyplay_ui::model::ScopesView {
            kinds: vec![ScopeKind::Parade],
            data: bin_scopes(
                &gray_frame(64, 8),
                &[ScopeKind::Parade],
                TraceMode::Mono,
                Matrix::Bt709,
            )
            .into_iter()
            .map(Arc::new)
            .collect(),
            ..Default::default()
        };
        // Each frame's view model takes the bins of the state, and copies none.
        let a = scopes_view(&state, Some("bt709"), Some("tv"));
        let b = scopes_view(&state, None, None);
        assert_eq!(a.data.len(), 1);
        assert!(Arc::ptr_eq(&a.data[0], &state.data[0]));
        assert!(Arc::ptr_eq(&b.data[0], &state.data[0]));
    }

    #[test]
    fn settings_view_builds_only_while_open() {
        let devices = [crate::settings::AudioDevice {
            name: "coreaudio/desk".into(),
            description: "Desk speakers".into(),
        }];
        let settings = Settings {
            hardware_decode: false,
            ..Settings::default()
        };
        let mut session = Session::new(Box::new(|| Err("no player".into())));
        let closed = view_model_for(&mut session, false, &settings, &devices);
        assert!(closed.shortcuts.is_empty());
        let has_device = |vm: &ViewModel| format!("{:?}", vm.settings).contains("Desk speakers");
        assert!(!has_device(&closed));
        // The values other panels read stay, such as the drop hint's.
        assert!(!closed.settings.hardware_decode);
        let open = view_model_for(&mut session, true, &settings, &devices);
        assert!(!open.shortcuts.is_empty());
        assert!(has_device(&open));
        assert!(!open.settings.hardware_decode);
    }

    #[test]
    fn action_wakes_a_paused_window() {
        let ctx = egui::Context::default();
        // The first passes lay out fonts and ask for repaints; a few frames settle it.
        for _ in 0..5 {
            let mut out = ctx.run_ui(Default::default(), |_| {});
            out.textures_delta.clear();
        }
        assert!(!ctx.has_requested_repaint());
        wake_after_actions(&ctx, 0);
        assert!(!ctx.has_requested_repaint(), "no action, no repaint");
        wake_after_actions(&ctx, 1);
        assert!(ctx.has_requested_repaint(), "a route press while paused");
    }

    /// The text that one frame paints.
    fn painted_text(out: &egui::FullOutput) -> Vec<String> {
        fn walk(shape: &egui::Shape, into: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => into.push(t.galley.text().to_owned()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                _ => {}
            }
        }
        let mut text = Vec::new();
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut text));
        text
    }

    #[test]
    fn paused_press_shows_the_new_route_on_the_next_frame() {
        use crate::audio::{AudioSnapshot, AudioState, TrackInfo};
        use anyplay_meters::model::ChannelMeter;
        use anyplay_meters::parse::LoudnessSource;
        use anyplay_ui::action::Action;
        use anyplay_ui::panels::meters;
        use anyplay_ui::shell::{Cx, Regions, ViewState};
        use anyplay_ui::{labels, testing};

        let quiet = ChannelMeter {
            bar_db: -20.0,
            rms_db: -23.0,
            hold_db: -18.0,
            highest_db: -18.0,
            no_signal: false,
            clip_pts: None,
            no_signal_pts: None,
        };
        let snap = AudioSnapshot {
            tracks: vec![
                TrackInfo {
                    channels: 1,
                    layout: "mono".into(),
                };
                2
            ],
            channels: vec![quiet; 2],
            channels_not_shown: 0,
            events: Vec::new(),
            uncounted_events: Vec::new(),
            loudness: None,
            source: LoudnessSource::Pair,
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        let rect = Regions::of(screen).meters;
        let ctx = egui::Context::default();
        let mut audio = AudioState::default();
        let mut view = ViewState::default();
        // One frame of the app: draw, then run the actions, then ask for a repaint as `update` does.
        let mut frame = |events: Vec<egui::Event>| {
            let mut vm = testing::normal_file();
            vm.audio = audio.view(&snap, -1.0, 0.0).audio;
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                meters::show(ui, &mut Cx::new(&vm, &mut view, &mut actions), rect);
            });
            out.textures_delta.clear();
            let text = painted_text(&out);
            wake_after_actions(&ctx, actions.len());
            for a in &actions {
                if let Action::CycleRoute(n) = a {
                    audio.cycle_route(*n);
                }
            }
            (actions, text)
        };
        let cell = meters::layout(rect, 2).channels[1].monitor.center();
        let button = |pressed| egui::Event::PointerButton {
            pos: cell,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        // Settle: the first passes lay out fonts and ask for repaints.
        for _ in 0..10 {
            frame(Vec::new());
        }
        assert!(!ctx.has_requested_repaint(), "the paused window is idle");
        // Channel 2 starts on R.
        let (_, text) = frame(Vec::new());
        assert!(text.contains(&labels::ROUTE_RIGHT.to_owned()), "{text:?}");
        frame(vec![egui::Event::PointerMoved(cell), button(true)]);
        let (actions, _) = frame(vec![button(false)]);
        assert_eq!(actions, [Action::CycleRoute(2)]);
        assert!(
            ctx.has_requested_repaint(),
            "the press asks for the next frame"
        );
        // The next frame draws the new route: M, and no R is left for channel 2.
        let (_, text) = frame(Vec::new());
        assert!(text.contains(&labels::ROUTE_MONO.to_owned()), "{text:?}");
        assert_eq!(
            text.iter().filter(|t| *t == labels::ROUTE_RIGHT).count(),
            0,
            "{text:?}"
        );
    }

    // The meter bars are cyan glass, a gradient, so a bar pixel is any opaque pixel well bluer
    // than it is red. The dark tile is not.
    fn is_bar(p: &[u8]) -> bool {
        p[3] == 255 && u16::from(p[2]) > u16::from(p[0]) + 60
    }

    #[test]
    fn window_opens_maximized_and_not_fullscreen() {
        let viewport = native_options(true).viewport;
        assert_eq!(viewport.maximized, Some(true));
        assert_eq!(viewport.fullscreen, None);
        assert_eq!(viewport.inner_size, Some(RESTORED_WINDOW.into()));
    }

    #[test]
    fn quiet_run_opens_at_the_restored_size() {
        let viewport = native_options(false).viewport;
        assert_ne!(viewport.maximized, Some(true));
        assert_eq!(viewport.inner_size, Some(RESTORED_WINDOW.into()));
    }

    const MASTER_PNG: &[u8] = include_bytes!("../../../packaging/brand/anyplay.png");

    fn icon() -> Arc<egui::IconData> {
        native_options(false)
            .viewport
            .icon
            .expect("the window sets an icon")
    }

    /// RMS per channel (0..255) between `icon` and the master reduced to the icon's side by
    /// area average. The same measure as the xtask check of the .ico and .icns.
    fn distance_from_master(icon: &egui::IconData) -> f64 {
        let master = eframe::icon_data::from_png_bytes(MASTER_PNG).unwrap();
        let (m, s) = (master.width as usize, icon.width as usize);
        assert_eq!(master.height as usize, m);
        assert_eq!(icon.height as usize, s);
        let span = |i: usize| (i * m / s)..((i + 1) * m / s).max(i * m / s + 1);
        let mut total = 0.0;
        for y in 0..s {
            for x in 0..s {
                let mut sum = [0u64; 4];
                let mut n = 0;
                for my in span(y) {
                    for mx in span(x) {
                        let p = 4 * (my * m + mx);
                        for (c, v) in sum.iter_mut().enumerate() {
                            *v += u64::from(master.rgba[p + c]);
                        }
                        n += 1;
                    }
                }
                for (c, v) in sum.iter().enumerate() {
                    let e = *v as f64 / f64::from(n) - f64::from(icon.rgba[4 * (y * s + x) + c]);
                    total += e * e;
                }
            }
        }
        (total / (4 * s * s) as f64).sqrt()
    }

    #[test]
    fn window_icon_is_anyplay() {
        let icon = icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 4 * 256 * 256);
        let d = distance_from_master(&icon);
        assert!(d <= 8.0, "the window icon is {d:.2} from the master");
        // The centre falls on the second meter bar.
        let centre = 4 * (128 * 256 + 128);
        let p = &icon.rgba[centre..centre + 4];
        assert!(is_bar(p), "centre pixel {p:?}");
    }

    #[test]
    fn window_icon_is_not_eframe_default() {
        let icon = icon();
        // eframe replaces an empty icon with the egui logo.
        assert_ne!(*icon, egui::IconData::default());
        assert!(icon.width > 0 && icon.height > 0 && !icon.rgba.is_empty());
        // The egui logo is a white hexagon. The AnyPlay icon's only near-white pixels are the
        // glass rim highlights, well under 1% of the icon.
        let pixels = icon.rgba.len() / 4;
        let white = icon
            .rgba
            .chunks(4)
            .filter(|p| p[3] > 128 && p[..3].iter().all(|&v| v > 200))
            .count();
        assert!(white < pixels / 100, "{white} white pixels");
        let bars = icon.rgba.chunks(4).filter(|p| is_bar(p)).count();
        assert!(bars > pixels / 20, "only {bars} bar pixels");
    }
}
