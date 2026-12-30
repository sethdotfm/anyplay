//! The real player of a session: one mpv core, its transport, and the audio tap. With a window
//! it draws through the shared `Surface`; headless (`vo=null`) it needs none, which the long
//! tests and the release loop use.

use crate::audio::{AudioCmd, AudioSnapshot, MeterSink, TrackInfo, step_meters};
use crate::faults::{PlayerFault, PlayerFaultKind};
use crate::live::Watch;
use crate::lut_picture::LutPicture;
use crate::ndi::NdiNow;
use crate::session::{PictureInfo, Player, PlayerEvent};
use crate::transport::{self, Cmd, TransportState};
use crate::video::Surface;
use anyplay_meters::parse::LoudnessSource;
use anyplay_player::live::{LiveRequest, OPEN_TIMEOUT, Permissions};
use anyplay_player::ndi::NdiInput;
use anyplay_player::srt::SrtReceiver;
use anyplay_player::stream::StreamRequest;
use anyplay_player::video_info::{
    DropCounter, Fault as LogFault, FaultTracker, LiveRate, PropertySource, RateMeter, ShownRate,
    VideoReport, read_video_info,
};
use anyplay_player::{
    Core, Event, Options, TapSession, TrackKind, Transport, VideoOut, Watched, watch_for_display,
    watched_audio_position,
};
use anyplay_probe::ColorOverrides;
use anyplay_stream::{Protocol, StreamSpec};
use anyplay_ui::model::LutStatus;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A render context that does not free in this time leaves its core to be destroyed later.
const DETACH_WAIT: Duration = Duration::from_secs(2);

struct Window {
    surface: Surface,
    attach_id: u64,
}

/// A camera session: no timeline, no transport, and the sound is always on.
struct Live {
    watch: Watch,
    first_frame_at: Option<Instant>,
    silence: anyplay_player::stream::Silence,
}

impl Live {
    /// Seconds since the first frame: the position of a live source.
    fn since_first_frame(&self) -> f64 {
        self.first_frame_at
            .map_or(0.0, |t| t.elapsed().as_secs_f64())
    }
}

/// The drop counters of mpv, with the pictures that an NDI source sent and mpv never got.
struct Drops<'a>(&'a Core, Option<&'a NdiInput>);

impl PropertySource for Drops<'_> {
    fn prop_string(&self, name: &str) -> Option<String> {
        Watched(self.0).prop_string(name)
    }

    fn prop_f64(&self, name: &str) -> Option<f64> {
        Watched(self.0).prop_f64(name)
    }

    fn prop_i64(&self, name: &str) -> Option<i64> {
        let mpv = Watched(self.0).prop_i64(name);
        match self.1 {
            Some(ndi) if name == "decoder-frame-drop-count" => {
                Some(mpv.unwrap_or(0).saturating_add(ndi.status().skipped as i64))
            }
            _ => mpv,
        }
    }
}

pub struct MpvPlayer {
    core: Arc<Core>,
    window: Option<Window>,
    first_frame_sent: bool,
    /// `time-pos` of the first picture, read before the start of the meters can move mpv.
    first_position: Option<f64>,
    tap_due: bool,
    /// Open from the tap start until mpv has settled after the seek that follows it.
    tap_settle: Option<TapSettle>,
    ballistics: anyplay_meters::model::Ballistics,
    /// The meters moved at the last tick, so a stop still gets its last values.
    meters_ran: bool,
    loaded_due: bool,
    /// Held until the render context exists.
    pending_load: Option<PathBuf>,
    transport: Transport,
    /// `None` until mpv has the track list, and for a file with no audio.
    tap: Option<TapSession>,
    /// `None` until mpv has the track list. Empty for a file with no audio.
    tracks: Option<Vec<TrackInfo>>,
    /// The active audio track from the session. `None` taps every track, as before the probe.
    pick: Option<anyplay_ui::model::ActiveTrack>,
    /// The tracks the running tap measures, so a pick of the same set keeps it running.
    tapped: Vec<anyplay_meters::graph::AudioTrack>,
    report: Option<VideoReport>,
    report_reads: ReportReads,
    drops: DropCounter,
    /// The window draws no picture now.
    hidden: bool,
    rate: RateMeter,
    shown: ShownRate,
    tracker: FaultTracker,
    /// Capped: a file that fails on every frame must not grow this without bound.
    faults: Vec<PlayerFault>,
    t0: Instant,
    /// Seconds that the clock of the last tick is ahead of `t0`.
    tick_ahead: f64,
    live: Option<Live>,
    /// A network stream: its protocol, and for SRT the receiver that feeds the core.
    stream: Option<Protocol>,
    srt: Option<SrtReceiver>,
    /// An NDI source: the helper program and the stream that it feeds to the core.
    ndi: Option<NdiInput>,
    catch_up: anyplay_player::stream::CatchUp,
    /// Deleted once the core is gone, so only a crashed run leaves it.
    mpv_log: Option<crate::crash::MpvLog>,
    /// The develop of an open photo (SPEC 4.1). Its failure is reported once.
    photo: Option<anyplay_player::photo::PhotoLoad>,
    lut: Option<LutPicture>,
    color: ColorOverrides,
    photo_failed: bool,
    /// Caption files next to the open file, added as tracks once mpv has loaded it.
    sidecars: Vec<PathBuf>,
    /// From mpv's `track-list` events: a read of the property waits for the core thread.
    captions: Vec<anyplay_probe::CaptionTrack>,
    /// The track that OPEN CAPTION FILE added, until an event lists it.
    caption_added: Option<u32>,
    caption_sid: Option<u32>,
    captions_shown: bool,
    /// The selected track is new, and nothing has read its cue under the playhead yet.
    captions_unread: bool,
    /// Faults from this index came during a seek, and if mpv has ended that seek.
    seek_faults: Option<(usize, bool)>,
    null_audio_wanted: bool,
}

const MAX_FAULTS: usize = 200;

/// No seek or restart event for this long (seconds) ends the settle window.
const SETTLE_QUIET: f64 = 0.15;
/// The window never stays open longer than this, so a real fault is not hidden for good.
const SETTLE_MAX: f64 = 2.0;

/// The time of the tap start and of the last event that mpv sent while it reselected the track.
#[derive(Clone, Copy)]
struct TapSettle {
    started: f64,
    last: f64,
    seek_seen: bool,
}

/// Reads of the video report after the first frame. mpv can say `auto` for a moment, so it is
/// read again until it is complete, until two reads agree, or for 2 s: some files keep a tag at
/// `auto` for good, and each read asks mpv for about 25 properties.
#[derive(Debug, Default)]
struct ReportReads {
    since: Option<f64>,
    settled: bool,
}

/// How long after the first frame the report is read again at most, in seconds.
const REPORT_SETTLE_S: f64 = 2.0;

impl ReportReads {
    fn update(
        &mut self,
        now: f64,
        report: &mut Option<VideoReport>,
        read: impl FnOnce() -> Option<VideoReport>,
    ) {
        if self.settled || report.as_ref().is_some_and(complete) {
            return;
        }
        let since = *self.since.get_or_insert(now);
        let new = read();
        let agree = new.is_some() && new == *report;
        if new.is_some() {
            *report = new;
        }
        self.settled = agree || now - since >= REPORT_SETTLE_S;
    }
}

/// The NDI name of a request that `live::request` made for a source.
fn ndi_source(request: &LiveRequest) -> Option<&str> {
    request.url.strip_prefix(anyplay_capture::ndi::ID_PREFIX)
}

/// The matrix that the LUT meets: the operator's, else the decoder's.
fn matrix_in_use(core: &Core, overrides: &ColorOverrides) -> Option<String> {
    let decoded = core.watched_string("video-params/colormatrix");
    let over = overrides.for_picture(decoded.as_deref()).matrix;
    over.map(str::to_owned).or(decoded)
}

/// The mpv properties that `read_video_info` reads.
fn in_video_report(property: &str) -> bool {
    property.starts_with("video-params/")
        || matches!(
            property,
            "video-out-params/w" | "video-out-params/h" | "hwdec-current" | "video-codec"
        )
}

fn complete(r: &VideoReport) -> bool {
    let c = &r.color;
    c.primaries.is_some() && c.transfer.is_some() && c.matrix.is_some() && c.range.is_some()
}

impl MpvPlayer {
    pub fn windowed(
        options: &Options,
        surface: &Surface,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        let c = ctx.clone();
        // Runs on an mpv thread: it only asks egui to repaint.
        let mut p = Self::create(options, Some(Arc::new(move || c.request_repaint())))?;
        p.transport.set_ring_link(surface.new_ring());
        let attach_id = surface.attach(&p.core);
        p.window = Some(Window {
            surface: surface.clone(),
            attach_id,
        });
        Ok(p)
    }

    /// A camera in the window. The request's options carry the low-latency profile, and `base`
    /// the settings of the next player.
    pub fn windowed_live(
        request: &LiveRequest,
        perms: Permissions,
        base: &Options,
        surface: &Surface,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        if let Some(source) = ndi_source(request) {
            let program = crate::ndi::helper_program().ok_or("No NDI plugin is installed.")?;
            let mut p = Self::windowed(&Self::ndi_options(request, base), surface, ctx)?;
            p.set_ndi(request, &program, source)?;
            return Ok(p);
        }
        let mut p = Self::windowed(&Self::live_options(request.options(), base), surface, ctx)?;
        p.set_live(request, perms);
        Ok(p)
    }

    /// A camera's options with those of the NDI stream.
    fn ndi_options(request: &LiveRequest, base: &Options) -> Options {
        let mut o = Self::live_options(request.options(), base);
        o.extra.extend(anyplay_player::ndi::options());
        o
    }

    /// An NDI source with no window, with the caller's outputs and the helper at `program`.
    pub fn headless_ndi(
        base: &Options,
        request: &LiveRequest,
        program: &Path,
    ) -> Result<Self, String> {
        let source = ndi_source(request).ok_or("not an NDI source")?;
        let mut p = Self::create(&Self::ndi_options(request, base), None)?;
        p.set_ndi(request, program, source)?;
        Ok(p)
    }

    fn set_ndi(
        &mut self,
        request: &LiveRequest,
        program: &Path,
        source: &str,
    ) -> Result<(), String> {
        NdiInput::prepare(&self.core).map_err(|e| e.to_string())?;
        self.ndi = Some(NdiInput::start(program, source, request.wanted.audio));
        let granted = Permissions {
            camera: anyplay_capture::Permission::Granted,
            audio: anyplay_capture::Permission::Granted,
        };
        // No deadline: a source that is away shows NO SIGNAL and may come.
        self.live = Some(Live {
            watch: Watch::new(
                request.wanted,
                granted,
                Instant::now(),
                anyplay_player::stream::LISTENER_OPEN_TIMEOUT,
            ),
            first_frame_at: None,
            silence: Default::default(),
        });
        Ok(())
    }

    /// The settings of `base` (audio device, LUT, decode, color, captions), then the options of
    /// the live source: mpv takes the last value, so no setting can undo the low-latency profile.
    fn live_options(live: Options, base: &Options) -> Options {
        let mut options = base.clone();
        // An audio input alone has no picture.
        if live.video_out == VideoOut::Null {
            options.video_out = VideoOut::Null;
        }
        options.extra.extend(live.extra);
        options
    }

    /// A live source with no window, with the caller's options (`VideoOut::Null`).
    pub fn headless_live(
        options: &Options,
        request: &LiveRequest,
        perms: Permissions,
    ) -> Result<Self, String> {
        let mut p = Self::create(options, None)?;
        p.set_live(request, perms);
        Ok(p)
    }

    fn set_live(&mut self, request: &LiveRequest, perms: Permissions) {
        self.live = Some(Live {
            watch: Watch::new(request.wanted, perms, Instant::now(), OPEN_TIMEOUT),
            first_frame_at: None,
            silence: Default::default(),
        });
    }

    /// A network stream in the window (SPEC 5.8): live mode with the stream's own options.
    /// `base` gives the outputs and the settings; the stream's options go last.
    pub fn windowed_stream(
        spec: &StreamSpec,
        base: &Options,
        surface: &Surface,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        let (srt, request) = Self::stream_request(spec)?;
        let options = Options {
            keep_log: spec.protocol == Protocol::Srt,
            ..Self::live_options(request.options(), base)
        };
        let mut p = Self::windowed(&options, surface, ctx)?;
        p.set_stream(spec, srt, &request)?;
        Ok(p)
    }

    /// A network stream with no window, with the caller's outputs (`VideoOut::Null`).
    pub fn headless_stream(spec: &StreamSpec, base: &Options) -> Result<Self, String> {
        let (srt, request) = Self::stream_request(spec)?;
        let options = Options {
            keep_log: spec.protocol == Protocol::Srt,
            ..Self::live_options(request.options(), base)
        };
        let mut p = Self::create(&options, None)?;
        p.set_stream(spec, srt, &request)?;
        Ok(p)
    }

    fn stream_request(spec: &StreamSpec) -> Result<(Option<SrtReceiver>, StreamRequest), String> {
        let srt = match spec.protocol {
            Protocol::Srt => Some(SrtReceiver::start(spec)?),
            _ => None,
        };
        let request = StreamRequest::new(spec, srt.as_ref().map(|r| r.url()).as_deref());
        Ok((srt, request))
    }

    fn set_stream(
        &mut self,
        spec: &StreamSpec,
        srt: Option<SrtReceiver>,
        request: &StreamRequest,
    ) -> Result<(), String> {
        anyplay_player::stream::prepare(&self.core, spec.protocol).map_err(|e| e.to_string())?;
        let granted = Permissions {
            camera: anyplay_capture::Permission::Granted,
            audio: anyplay_capture::Permission::Granted,
        };
        self.live = Some(Live {
            watch: Watch::new(
                request.live.wanted,
                granted,
                Instant::now(),
                request.open_timeout(),
            ),
            first_frame_at: None,
            silence: Default::default(),
        });
        self.stream = Some(spec.protocol);
        self.srt = srt;
        // The crash report names the stream without its password.
        crate::crash::set_open_file(Some(Path::new(&spec.display_url())));
        self.pending_load = Some(PathBuf::from(&request.live.url));
        self.start_pending_load()
    }

    /// No window: use options with `VideoOut::Null`. The caller polls on its own clock.
    pub fn headless(options: &Options) -> Result<Self, String> {
        Self::create(options, None)
    }

    fn create(
        options: &Options,
        waker: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<Self, String> {
        let (options, mpv_log) = crate::crash::mpv_log(options);
        let core = Arc::new(Core::create(&options).map_err(|e| e.to_string())?);
        if let Some(w) = waker {
            core.set_waker(Some(w));
        }
        // Failure to observe only costs the stop at the end of the file.
        let _ = Transport::observe(&core);
        watch_for_display(&core);
        Ok(Self {
            core,
            window: None,
            first_frame_sent: false,
            first_position: None,
            tap_due: false,
            tap_settle: None,
            ballistics: Default::default(),
            meters_ran: false,
            loaded_due: false,
            pending_load: None,
            transport: Transport::new(),
            tap: None,
            tracks: None,
            pick: None,
            tapped: Vec::new(),
            report: None,
            report_reads: ReportReads::default(),
            drops: DropCounter::default(),
            hidden: false,
            rate: RateMeter::default(),
            shown: ShownRate::default(),
            tracker: FaultTracker::default(),
            faults: Vec::new(),
            t0: Instant::now(),
            tick_ahead: 0.0,
            live: None,
            stream: None,
            srt: None,
            ndi: None,
            catch_up: Default::default(),
            mpv_log,
            photo: None,
            lut: options.lut.as_deref().map(LutPicture::started),
            color: ColorOverrides::default(),
            photo_failed: false,
            sidecars: Vec::new(),
            captions: Vec::new(),
            caption_added: None,
            caption_sid: None,
            captions_shown: false,
            captions_unread: false,
            seek_faults: None,
            null_audio_wanted: options.null_audio(),
        })
    }

    /// The limits of the picture ring of a backward play. The app keeps the default ones.
    pub fn set_ring_rule(&mut self, rule: anyplay_player::RingRule) {
        self.transport.set_ring_rule(rule);
    }

    /// What the gate measured last: seconds of the slowest of three seeks, and of a picture.
    pub fn ring_pace(&self) -> (f64, f64) {
        self.transport.ring_pace()
    }

    fn start_pending_load(&mut self) -> Result<(), String> {
        if self
            .window
            .as_ref()
            .is_some_and(|w| !w.surface.attached(w.attach_id))
        {
            return Ok(());
        }
        match self.pending_load.take() {
            // A photo is developed here and read by mpv as one picture; ffprobe has no part.
            Some(p) if anyplay_photo::kind(&p).ok().flatten().is_some() => {
                // mpv cannot read a developed photo again, so no filter change would show.
                if let Some(l) = self.lut.take() {
                    self.lut = Some(l.again(&self.core, false));
                }
                self.photo = Some(
                    anyplay_player::photo::PhotoLoad::start(&self.core, &p)
                        .map_err(|e| e.to_string())?,
                );
                Ok(())
            }
            Some(p) => self.core.load(&p).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    /// The track list is known at FileLoaded: the tap starts then (SPEC 4.1).
    fn start_tap(&mut self) {
        self.tracks = Some(
            self.core
                .tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Audio)
                .map(|t| TrackInfo {
                    channels: t.channels,
                    layout: t.layout,
                })
                .collect(),
        );
        let tracks =
            crate::audio_track::tracks_for(&anyplay_player::audio_tracks(&self.core), self.pick);
        self.start_tap_on(&tracks);
    }

    fn start_tap_on(&mut self, tracks: &[anyplay_meters::graph::AudioTrack]) {
        self.tap = if tracks.is_empty() {
            None
        } else {
            match TapSession::start(&self.core, tracks) {
                Ok(t) => Some(t),
                Err(e) => {
                    eprintln!("audio tap: {e}");
                    None
                }
            }
        };
        if let Some(t) = self.tap.as_mut() {
            t.set_ballistics(self.ballistics);
        }
        self.tapped = tracks.to_vec();
        // The new graph selected the caption track again.
        self.captions_unread |= self.caption_sid.is_some();
        self.sync_audio();
        self.restart_decoding();
    }

    /// Setting `lavfi-complex` makes mpv reselect the audio track. mpv's Matroska demuxer then
    /// does a refresh seek, and the video decoder gets frames without their keyframe: a file
    /// with one keyframe loses every frame. A seek to the current position restarts decoding
    /// at the keyframe. The decode warnings of the lost frames are not the file's fault, so
    /// `poll` drops them while `tap_settle` is open. They reach `poll` after the events that
    /// follow them in time, so the window closes on quiet, not on the first restart.
    fn restart_decoding(&mut self) {
        if self.tap.is_none() || self.live.is_some() {
            return;
        }
        let Some(pos) = self.core.property_f64("time-pos") else {
            return;
        };
        let now = self.t0.elapsed().as_secs_f64();
        let seek = format!("{:.6}", pos.max(0.0));
        if self
            .core
            .command(&["seek", &seek, "absolute+exact"])
            .is_ok()
        {
            self.tap_settle = Some(TapSettle {
                started: now,
                last: now,
                seek_seen: false,
            });
        }
    }

    /// During a seek `time-pos` is the target, which can be past the end of a cut file. The first
    /// position after the seek is the frame on screen: a fault from the seek is not after it.
    fn place_seek_faults(&mut self, ev: &Event) {
        match (ev, self.seek_faults) {
            (Event::Seek, _) => self.seek_faults = Some((self.faults.len(), false)),
            (Event::PlaybackRestart, Some((first, _))) => self.seek_faults = Some((first, true)),
            (Event::Property { name, value }, Some((first, true))) if name == "time-pos" => {
                if let Some(pos) = value.as_f64() {
                    for f in self.faults.iter_mut().skip(first) {
                        f.time = f.time.min(pos.max(0.0));
                    }
                    self.seek_faults = None;
                }
            }
            _ => {}
        }
    }

    /// Shows the cue under the playhead of a new track. Play reads it by itself.
    fn refill_captions(&mut self) {
        // During a seek the position is not the final one: the next poll tries again.
        if !self.captions_unread
            || !self.captions_shown
            || !self.first_frame_sent
            || self.transport.seeking()
        {
            return;
        }
        self.captions_unread = false;
        if !Player::transport(self).playing {
            let _ = anyplay_player::captions::refill(&self.core);
        }
    }

    /// A change of the active track. Before the track list the pick waits for the tap's start.
    fn set_track(&mut self, pick: anyplay_ui::model::ActiveTrack) {
        if self.pick == Some(pick) {
            return;
        }
        self.pick = Some(pick);
        if self.tracks.is_none() || self.live.is_some() {
            return;
        }
        let all = anyplay_player::audio_tracks(&self.core);
        // The default pick at open is often the set the tap started with: nothing to restart.
        if self.tap.is_some() && crate::audio_track::tracks_for(&all, Some(pick)) == self.tapped {
            return;
        }
        let paused = !Player::transport(self).playing;
        let plan = crate::audio_track::plan_switch(self.tap.is_some(), &all, pick, paused);
        let mut aid = plan.aid;
        if let Some(tracks) = plan.restart_tap {
            // The old readers drop here, so the old tap sockets are free before the new bind.
            if let Some(old) = self.tap.take()
                && let Err(e) = old.detach(&self.core)
            {
                eprintln!("audio tap: {e}");
            }
            self.start_tap_on(&tracks);
            // A tap that did not start (its error is printed) leaves mpv's `aid` to play the pick.
            if self.tap.is_none() {
                aid = Some(crate::audio_track::aid_for(pick));
            }
        }
        if let Some(aid) = aid
            && let Err(e) = self.core.set_property("aid", &aid)
        {
            eprintln!("audio track: {e}");
        }
        if plan.refill_seek
            && let Err(e) = self.core.command(&crate::audio_track::REFILL_SEEK)
        {
            eprintln!("audio track: {e}");
        }
    }

    fn audio_pts(&self) -> Option<f64> {
        self.tap.as_ref()?;
        // mpv decodes elsewhere for the ring, and the meters belong to the picture on screen.
        if let Some(at) = self.transport.away_from_mpv() {
            return Some(at);
        }
        watched_audio_position(&self.core)
    }

    /// Audio is on only for forward play up to 2x, and the meters follow. A stop keeps them on:
    /// mpv has measured the sound after the playhead and does not measure it again at play.
    fn sync_audio(&mut self) {
        let on = self.live.is_some()
            || !self.transport.shuttle().is_playing()
            || self.transport.audio_on();
        let pts = self.audio_pts().unwrap_or(0.0);
        if let Some(t) = self.tap.as_mut() {
            t.set_audio_on(on, pts);
        }
    }
}

/// The tap counts the tracks that it measures. With all tracks shown, the snapshot has every audio
/// track of the file, also one that the tap left out because its channel count is not known.
fn source_in_file(
    source: LoudnessSource,
    tapped: &[anyplay_meters::graph::AudioTrack],
    pick: Option<anyplay_ui::model::ActiveTrack>,
) -> LoudnessSource {
    match (source, pick) {
        (LoudnessSource::Track(_), Some(anyplay_ui::model::ActiveTrack::Track(_))) => source,
        (LoudnessSource::Track(i), _) => tapped
            .get(i as usize)
            .and_then(|t| u8::try_from(t.aid.checked_sub(1)?).ok())
            .map_or(source, LoudnessSource::Track),
        (LoudnessSource::Pair, _) => source,
    }
}

impl MeterSink for TapSession {
    fn update(&mut self, now: f64, audio_pts: Option<f64>) -> bool {
        // Below the scale floor a bar draws the same, and a falling bar never stops falling.
        let floor = |db: f32| db.max(anyplay_meters::model::SCALE_FLOOR_DB);
        let shown = |t: &TapSession| {
            let m = t.model();
            (0..m.channel_count())
                .filter_map(|i| m.channel(i).copied())
                .map(|c| anyplay_meters::model::ChannelMeter {
                    bar_db: floor(c.bar_db),
                    rms_db: floor(c.rms_db),
                    hold_db: floor(c.hold_db),
                    ..c
                })
                .collect::<Vec<_>>()
        };
        let before = shown(self);
        TapSession::update(self, now, audio_pts);
        self.model().queued() > 0 || shown(self) != before
    }
}

impl Player for MpvPlayer {
    fn load(&mut self, path: &Path) -> Result<(), String> {
        // The crash log names no NDI source.
        if let Some(n) = &self.ndi {
            crate::crash::set_open_file(Some(Path::new("NDI")));
            self.pending_load = Some(PathBuf::from(n.url()));
            return self.start_pending_load();
        }
        crate::crash::set_open_file(Some(path));
        self.sidecars = crate::captions::sidecars(path);
        self.pending_load = Some(path.to_path_buf());
        self.start_pending_load()
    }

    fn poll(&mut self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        if let Err(e) = self.start_pending_load() {
            out.push(PlayerEvent::LoadFailed(e));
        }
        if !self.photo_failed
            && let Some(reason) = self.photo.as_ref().and_then(|p| p.error())
        {
            // mpv only sees a stream that ended: the reason is the develop's.
            self.photo_failed = true;
            out.push(PlayerEvent::LoadFailed(reason));
        }
        let now = self.t0.elapsed().as_secs_f64();
        // The transport times a seek from a tick to an event, so both need one clock.
        let on_ticks = now + self.tick_ahead;
        let mut settled = false;
        while let Some(ev) = self.core.next_event(Duration::ZERO) {
            if self.live.is_none() {
                // FileLoaded reads `container-fps`, which blocks until the first frame is drawn.
                match ev {
                    Event::FileLoaded => self.loaded_due = true,
                    Event::PlaybackRestart if self.loaded_due => {
                        self.loaded_due = false;
                        let _ = self
                            .transport
                            .on_event(&*self.core, &Event::FileLoaded, on_ticks);
                        let _ = self.transport.on_event(&*self.core, &ev, on_ticks);
                        // After the first frame, as `sub-add` waits for the core thread too. A
                        // sidecar that fails to load is left out.
                        for p in std::mem::take(&mut self.sidecars) {
                            let _ = anyplay_player::captions::add(&self.core, &p);
                        }
                    }
                    _ => {
                        let _ = self.transport.on_event(&*self.core, &ev, on_ticks);
                    }
                }
            }
            if let Some(l) = self.live.as_mut() {
                let core = &self.core;
                if let Some(e) = l.watch.event(&ev, Instant::now(), &|| core.log_tail()) {
                    out.push(PlayerEvent::LiveFailed(e));
                }
            }
            if let Some(s) = self.tap_settle.as_mut()
                && matches!(
                    ev,
                    Event::Seek
                        | Event::PlaybackRestart
                        | Event::AudioReconfig
                        | Event::VideoReconfig
                )
            {
                s.last = now;
                s.seek_seen |= matches!(ev, Event::Seek);
            }
            if let Event::Log(line) = &ev
                && let Some(l) = self.lut.as_mut()
            {
                let before = l.status();
                l.on_log(&self.core, &line.prefix, &line.text);
                if l.status() != before {
                    self.transport.picture_changed();
                }
            }
            if let Event::Log(line) = &ev
                && self.live.is_none()
                && let Some(reason) = crate::faults::decoder_start_failure(&line.prefix, &line.text)
            {
                out.push(PlayerEvent::PlaybackFailed(reason));
            }
            if let Some(f) = self.tracker.observe(&ev)
                && self.faults.len() < MAX_FAULTS
                && !(self.tap_settle.is_some() && matches!(f, LogFault::Decode(_)))
            {
                // A live source counts from its first frame: `time-pos` is the sender's clock.
                let time = match &self.live {
                    Some(l) => l.since_first_frame(),
                    None => self.core.watched_f64("time-pos").unwrap_or(0.0).max(0.0),
                };
                self.faults.push(match f {
                    LogFault::Read(text) => PlayerFault {
                        kind: PlayerFaultKind::Read,
                        time,
                        text,
                    },
                    LogFault::Decode(text) => PlayerFault {
                        kind: PlayerFaultKind::Decode,
                        time,
                        text,
                    },
                });
            }
            if self.live.is_none() {
                self.place_seek_faults(&ev);
            }
            match ev {
                Event::FileLoaded => self.tap_due = true,
                Event::Property {
                    ref name,
                    value: anyplay_player::PropValue::Str(ref json),
                } if name == "track-list" && self.live.is_none() => {
                    let list = anyplay_probe::caption_tracks_from_mpv(json);
                    // An event from before OPEN CAPTION FILE lacks its track and must not drop it.
                    if self
                        .caption_added
                        .is_none_or(|id| list.iter().any(|t| t.id == id))
                    {
                        self.caption_added = None;
                        self.captions = list;
                    }
                }
                // A sender can change its format in one connection. Each value comes on its own, so
                // the read after the last one is the whole new format.
                Event::Property { ref name, .. }
                    if self.live.is_some() && self.first_frame_sent && in_video_report(name) =>
                {
                    self.report = None;
                    self.report_reads = ReportReads::default();
                }
                Event::Seek => {
                    settled = false;
                    if let Some(t) = self.tap.as_mut() {
                        t.seek_begins();
                    }
                }
                Event::PlaybackRestart => {
                    settled = true;
                    if !self.first_frame_sent && self.live.is_none() {
                        self.first_position = self.core.property_f64("time-pos");
                    }
                    // mpv sends it after the first frame of a load that starts paused.
                    if self.tap_due {
                        self.tap_due = false;
                        self.start_tap();
                    }
                    if !self.first_frame_sent {
                        self.first_frame_sent = true;
                        if self
                            .core
                            .property_string("video-params/pixelformat")
                            .as_deref()
                            .is_some_and(anyplay_player::video_info::is_packed_422)
                        {
                            // `pre` keeps the LUT filter and goes before it: after the LUT this
                            // filter would turn its RGB back into 4:2:2.
                            let _ = self.core.command(&[
                                "vf",
                                "pre",
                                &format!("@p422:{}", anyplay_player::video_info::PLANAR_422_FILTER),
                            ]);
                        }
                        // The load itself drops frames while mpv starts up; only later drops count.
                        self.drops.reset(&Drops(&self.core, self.ndi.as_ref()));
                        if let Some(l) = self.live.as_mut() {
                            l.first_frame_at = Some(Instant::now());
                        }
                        out.push(PlayerEvent::FirstFrame);
                    }
                }
                // A camera classifies its failures itself.
                Event::LoadFailed { reason, .. } if self.live.is_none() => {
                    out.push(PlayerEvent::LoadFailed(reason))
                }
                Event::PlaybackFailed { reason, .. } if self.live.is_none() => {
                    out.push(PlayerEvent::PlaybackFailed(reason))
                }
                _ => {}
            }
        }
        if let Some(l) = self.lut.as_mut()
            && let Some(matrix) = matrix_in_use(&self.core, &self.color)
        {
            l.on_matrix(&self.core, &matrix);
        }
        if self.first_frame_sent
            && self.live.is_none()
            && self.lut.as_mut().is_some_and(LutPicture::take_lost_frame)
            && !Player::transport(self).playing
        {
            let _ = self.core.command(&["seek", "0", "absolute+exact"]);
        }
        // After the loop: the new position comes behind the event.
        if settled && let Some(t) = self.tap.as_mut() {
            let pts = watched_audio_position(&self.core).unwrap_or(0.0);
            let moved = t.seek(pts);
            if moved && self.live.is_none() && !self.transport.shuttle().is_playing() {
                t.clear_bars();
            }
        }
        self.refill_captions();
        // The queue is empty here, so the logs of the events above have been read.
        if let Some(s) = self.tap_settle
            && ((s.seek_seen && now - s.last > SETTLE_QUIET) || now - s.started > SETTLE_MAX)
        {
            self.tap_settle = None;
        }
        if let Some(l) = self.live.as_mut() {
            let core = &self.core;
            if let Some(e) = l.watch.poll(Instant::now(), &|| core.log_tail()) {
                out.push(PlayerEvent::LiveFailed(e));
            }
            // mpv has not ended the stream yet, but for the watch it is over.
            if self.stream == Some(Protocol::Rtsp)
                && l.silence
                    .update(core.watched_f64("time-pos"), Instant::now())
                && let Some(e) = l.watch.event(
                    &Event::EndFile(anyplay_player::EndReason::Eof),
                    Instant::now(),
                    &|| core.log_tail(),
                )
            {
                out.push(PlayerEvent::LiveFailed(e));
            }
        }
        out
    }

    fn ndi(&self) -> Option<NdiNow> {
        let n = self.ndi.as_ref()?;
        Some(NdiNow {
            status: n.status(),
            timecode: self
                .core
                .watched_f64("time-pos")
                .filter(|_| self.first_frame_sent)
                .and_then(|pts| n.timecode_at(pts)),
        })
    }

    fn stream_stats(&self) -> Option<crate::stream::StreamStats> {
        self.stream?;
        let rate = |name| self.core.watched_f64(name);
        let bit_rate = match (rate("video-bitrate"), rate("audio-bitrate")) {
            (None, None) => None,
            (v, a) => Some(v.unwrap_or(0.0) + a.unwrap_or(0.0)),
        };
        Some(crate::stream::StreamStats {
            bit_rate,
            srt: self.srt.as_ref().map(SrtReceiver::stats),
        })
    }

    fn keep_alpha(&mut self) {
        let option = self.core.property_string("hwdec");
        let current = self.core.property_string("hwdec-current");
        if crate::video::needs_software(option.as_deref(), current.as_deref()) {
            self.transport.picture_changed();
            // mpv applies it at once and keeps the position.
            let _ = self.core.set_property("hwdec", "no");
        }
    }

    fn set_gop(&mut self, seconds: Option<f64>) {
        self.transport.set_gop(seconds);
    }

    fn set_first_frame(&mut self, seconds: f64) {
        self.transport.set_first_frame(seconds);
    }

    fn start_time(&self) -> Option<f64> {
        self.core.watched_f64("demuxer-start-time")
    }

    fn set_lut(&mut self, path: Option<&std::path::Path>) {
        let matrix = matrix_in_use(&self.core, &self.color);
        let seekable = self.photo.is_none();
        self.transport.picture_changed();
        self.lut = None;
        match path {
            Some(p) => {
                self.lut = Some(LutPicture::set(&self.core, p, matrix.as_deref(), seekable));
            }
            None => anyplay_player::lut::clear(&self.core),
        }
    }

    fn set_color(&mut self, overrides: &ColorOverrides) {
        // mpv cannot read a developed photo again, so no filter change would show.
        if self.photo.is_some() || *overrides == self.color {
            return;
        }
        // The pictures that a backward play keeps have the old color.
        self.transport.picture_changed();
        self.color = *overrides;
        let matrix = matrix_in_use(&self.core, overrides);
        // First the shader when the LUT filter cannot take the new matrix, so mpv never meets
        // that pair and never drops the filter.
        if let (Some(l), Some(m)) = (self.lut.as_mut(), &matrix) {
            l.on_matrix(&self.core, m);
        }
        let _ = anyplay_player::color::apply(&self.core, overrides);
        if let (Some(l), Some(m)) = (self.lut.as_mut(), &matrix) {
            l.back_to_filter(&self.core, m);
        }
    }

    fn lut_status(&self) -> Option<LutStatus> {
        let lut = self.lut.as_ref()?;
        if !self.first_frame_sent {
            return None;
        }
        if self.core.watched_i64("width").is_none() {
            return Some(LutStatus::NotAvailable);
        }
        Some(lut.status())
    }

    fn set_framing(&mut self, zoom: f64, center: (f64, f64)) {
        let _ = anyplay_player::framing::apply(&self.core, zoom, center);
        self.transport.picture_changed();
    }

    fn caption_tracks(&self) -> Vec<anyplay_probe::CaptionTrack> {
        self.captions.clone()
    }

    fn set_captions(&mut self, sid: Option<u32>, visible: bool) {
        let _ = anyplay_player::captions::select(&self.core, sid, visible);
        self.transport.picture_changed();
        self.captions_unread |= sid != self.caption_sid;
        self.caption_sid = sid;
        self.captions_shown = visible;
        self.refill_captions();
    }

    fn add_captions(&mut self, path: &Path) -> Result<(), String> {
        anyplay_player::captions::add(&self.core, path).map_err(|e| e.to_string())?;
        self.captions = anyplay_player::captions::tracks(&self.core);
        self.caption_added = self.captions.last().map(|t| t.id);
        Ok(())
    }

    fn set_caption_style(&mut self, options: &[(String, String)]) {
        let _ = anyplay_player::captions::apply_style(&self.core, options);
        self.transport.picture_changed();
    }

    fn picture(&self) -> Option<PictureInfo> {
        if !self.first_frame_sent {
            return None;
        }
        let w = self.core.watched_i64("width")?;
        let h = self.core.watched_i64("height")?;
        let (dw, dh) = (
            self.core.watched_i64("dwidth").unwrap_or(w),
            self.core.watched_i64("dheight").unwrap_or(h),
        );
        (w > 0 && h > 0 && dw > 0 && dh > 0).then_some(PictureInfo {
            width: w as u32,
            height: h as u32,
            aspect: dw as f32 / dh as f32,
        })
    }

    fn command(&mut self, cmd: Cmd, now: f64) {
        // A camera has no timeline: the transport keys do nothing.
        if self.live.is_some() {
            return;
        }
        let _ = transport::apply(&mut self.transport, &*self.core, cmd, now);
        self.sync_audio();
    }

    fn run_ring_always(&mut self) {
        self.set_ring_rule(anyplay_player::RingRule::always());
    }

    fn ring_play(&self) -> bool {
        self.transport.ring_play()
    }

    fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.transport.set_hidden(hidden);
    }

    fn tick(&mut self, now: f64) -> bool {
        self.tick_ahead = now - self.t0.elapsed().as_secs_f64();
        let playing = if self.live.is_some() {
            self.drops
                .track(&Drops(&self.core, self.ndi.as_ref()), self.hidden, now);
            if self.stream.is_some() && self.first_frame_sent {
                self.catch_up.update(&self.core);
            }
            true
        } else {
            let _ = self.transport.tick(&*self.core, now);
            // While hidden, and just after, mpv drops the frames that nothing takes.
            let seeking = self.transport.take_seek_seen() || self.transport.seeking();
            let set_aside = seeking || self.hidden;
            self.drops
                .track(&Drops(&self.core, self.ndi.as_ref()), set_aside, now);
            self.sync_audio();
            // Backward shuttle and speeds above 2x skip frames on purpose, so only plain forward play is judged.
            let judged = self.first_frame_sent && self.transport.audio_on() && !set_aside;
            let target = self
                .frame_rate()
                .map(|r| r * f64::from(self.transport.speed().abs()));
            let dropped = u64::from(
                self.drops
                    .read(&Drops(&self.core, self.ndi.as_ref()))
                    .total(),
            );
            let shown = self.shown.update(now, dropped, target, judged);
            self.rate.update(now, shown, target, judged);
            self.transport.shuttle().is_playing()
        };
        let mut pts = self.audio_pts();
        // At the end of the file the position stops at the last frame, before the last values.
        if !playing && self.meters_ran && self.core.watched_bool("eof-reached") == Some(true) {
            pts = Some(f64::INFINITY);
        }
        let ran = std::mem::replace(&mut self.meters_ran, playing);
        match self.tap.as_mut() {
            Some(tap) => {
                let waits = !playing && tap.waits_for_place(now);
                step_meters(tap, playing || ran || waits, now, pts) && (playing || waits)
            }
            None => false,
        }
    }

    fn transport(&self) -> TransportState {
        if let Some(l) = &self.live {
            // The readout counts the time since the first frame.
            return TransportState {
                position: l.since_first_frame(),
                ..TransportState::default()
            };
        }
        transport::state_of(
            &self.transport,
            self.transport
                .position(self.core.watched_f64("time-pos"))
                .unwrap_or(0.0)
                .max(0.0),
            self.core.watched_f64("duration").unwrap_or(0.0).max(0.0),
        )
    }

    fn first_position(&self) -> Option<f64> {
        self.first_position
    }

    fn file_position(&self) -> Option<u64> {
        u64::try_from(self.core.watched_i64("stream-pos")?).ok()
    }

    fn frame_rate(&self) -> Option<f64> {
        if !self.first_frame_sent {
            return None;
        }
        self.core
            .watched_f64("container-fps")
            .or_else(|| self.core.watched_f64("estimated-vf-fps"))
    }

    fn audio_pts(&self) -> Option<f64> {
        self.tap.as_ref()?.displayed_pts()
    }

    fn loudness_from(&self) -> Option<f64> {
        self.tap.as_ref()?.loudness_from()
    }

    fn caption_text(&self) -> Option<String> {
        anyplay_player::captions::text(&self.core)
    }

    fn no_audio_output(&self) -> bool {
        !self.null_audio_wanted && self.core.watched_string("current-ao").as_deref() == Some("null")
    }

    fn audio_filter(&self) -> Option<String> {
        self.core.property_string("af")
    }

    fn audio(&self) -> Option<AudioSnapshot> {
        let tracks = self.tracks.clone()?;
        let Some(tap) = self.tap.as_ref() else {
            return Some(AudioSnapshot {
                tracks,
                channels: Vec::new(),
                channels_not_shown: 0,
                events: Vec::new(),
                uncounted_events: Vec::new(),
                loudness: None,
                source: LoudnessSource::Pair,
            });
        };
        let model = tap.model();
        Some(AudioSnapshot {
            tracks,
            channels: (0..model.channel_count())
                .filter_map(|i| model.channel(i).copied())
                .collect(),
            channels_not_shown: tap.channels_not_shown(),
            events: model.events(),
            uncounted_events: model.uncounted_events(),
            loudness: tap.loudness(),
            source: source_in_file(tap.source(), &self.tapped, self.pick),
        })
    }

    fn video_report(&mut self) -> Option<VideoReport> {
        if self.first_frame_sent {
            let now = self.t0.elapsed().as_secs_f64();
            let core = &self.core;
            self.report_reads
                .update(now, &mut self.report, || read_video_info(&Watched(core)));
        }
        self.report.clone()
    }

    fn dropped_frames(&self) -> u64 {
        if !self.first_frame_sent {
            return 0;
        }
        u64::from(
            self.drops
                .read(&Drops(&self.core, self.ndi.as_ref()))
                .total(),
        )
    }

    fn live_rate(&self) -> Option<LiveRate> {
        self.rate.read()
    }

    fn faults(&self) -> Vec<PlayerFault> {
        self.faults.clone()
    }

    fn audio_command(&mut self, cmd: AudioCmd) {
        if cmd == AudioCmd::Reset {
            self.drops.reset(&Drops(&self.core, self.ndi.as_ref()));
        }
        // The player keeps the choice, because the tap starts after the file loads.
        if let AudioCmd::SetBallistics(b) = cmd {
            self.ballistics = b;
        }
        // mpv applies `volume` in its output stage, after `lavfi-complex` (the tap) and `af`, so
        // the meters and the loudness numbers read the signal before the fader.
        if let AudioCmd::SetVolume(db) = cmd {
            let percent = crate::audio::volume_percent(db);
            if let Err(e) = self.core.set_property("volume", &percent.to_string()) {
                eprintln!("volume: {e}");
            }
            return;
        }
        if let AudioCmd::SetTrack(pick) = cmd {
            self.set_track(pick);
            return;
        }
        let pts = watched_audio_position(&self.core).unwrap_or(0.0);
        let Some(tap) = self.tap.as_mut() else { return };
        match cmd {
            AudioCmd::SetMonitor(m) => {
                if let Err(e) = tap.set_monitor(&self.core, m, pts) {
                    eprintln!("monitor: {e}");
                }
            }
            AudioCmd::SetVolume(_) | AudioCmd::SetTrack(_) => {}
            AudioCmd::SetBallistics(b) => tap.set_ballistics(b),
            AudioCmd::Reset => tap.reset(),
            AudioCmd::ClearClip(ch) => tap.clear_clip(ch),
            AudioCmd::RestartLoudness => tap.restart_loudness(pts),
        }
    }

    fn release(mut self: Box<Self>) -> Option<JoinHandle<()>> {
        // Readers first: nothing then waits on a core that is going away. The SRT receiver ends
        // the stream callback's read, so mpv's demuxer thread is not left waiting on it. Its
        // thread can sit in a connect for 3 s, so the release thread waits for it.
        self.tap = None;
        let mut srt = self.srt.take();
        if let Some(srt) = srt.as_mut() {
            srt.signal_stop();
        }
        // Ends mpv's read, which waits for the next picture.
        let ndi = self.ndi.take();
        if let Some(n) = &ndi {
            n.stop();
        }
        let _ = self.core.unload();
        crate::crash::set_open_file(None);
        let this = *self;
        let freed = this.window.as_ref().map(|w| w.surface.detach());
        let log = this.mpv_log;
        let core = this.core;
        let photo = this.photo;
        // The last Arc of the core drops after the render context is free.
        crate::release::destroy_on_release_thread(freed, DETACH_WAIT, move || {
            // The develop thread can hold the core for a moment: it ends first.
            drop(photo);
            // A core that someone still holds keeps its log open: leave the file then.
            let destroyed = Arc::into_inner(core).map(drop).is_some();
            if destroyed && let Some(l) = log {
                l.remove();
            }
            // Joins the receiver thread. Last, as nothing else needs it to end first.
            drop(srt);
            // Waits for the helper to exit.
            drop(ndi);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyplay_player::video_info::Decoder;

    #[test]
    #[ignore = "long"]
    fn mpv_player_passes_gop_to_transport() {
        let mut p = MpvPlayer::headless(&Options::null()).expect("libmpv");
        assert_eq!(p.transport.gop(), None);
        p.set_gop(Some(2.0));
        assert_eq!(p.transport.gop(), Some(2.0));
        if let Some(h) = Box::new(p).release() {
            h.join().unwrap();
        }
    }

    #[test]
    fn loudness_source_counts_the_tracks_of_the_file() {
        use anyplay_ui::model::ActiveTrack;
        let track = |aid| anyplay_meters::graph::AudioTrack {
            aid,
            channels: 2,
            standard_layout: true,
        };
        // Track 1 of the file has no channel count, so the tap has tracks 2 and 3.
        let tapped = [track(2), track(3)];
        let first = LoudnessSource::Track(0);
        for pick in [None, Some(ActiveTrack::All)] {
            assert_eq!(
                source_in_file(first, &tapped, pick),
                LoudnessSource::Track(1)
            );
        }
        // One active track: the view has that track only.
        let one = Some(ActiveTrack::Track(3));
        assert_eq!(source_in_file(first, &tapped[1..], one), first);
        let pair = LoudnessSource::Pair;
        assert_eq!(source_in_file(pair, &tapped, None), pair);
    }

    fn report(range: Option<&str>) -> VideoReport {
        VideoReport {
            color: anyplay_probe::PlayerColor {
                primaries: Some("bt.709".into()),
                transfer: Some("bt.1886".into()),
                matrix: Some("bt.709".into()),
                range: range.map(Into::into),
            },
            mastering_display: None,
            content_light_level: None,
            tone_mapped: false,
            decoder: Decoder {
                name: "h264".into(),
                hardware: false,
            },
            pixel_format: Some("yuv420p".into()),
            width: 1920,
            height: 1080,
        }
    }

    /// The options of the next player with a LUT in use, as `AnyPlay::refresh_options` makes them.
    fn with_lut(path: &Path) -> Options {
        let mut lut = crate::lut::Lut::default();
        lut.load(path);
        Options {
            lut: lut.path().map(Path::to_path_buf),
            ..Options::null()
        }
    }

    fn cube(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("anyplay-{tag}-{}.cube", std::process::id()));
        let rows = (0..8).map(|i| format!("{} {} {}\n", i & 1, i >> 1 & 1, i >> 2 & 1));
        std::fs::write(&p, format!("LUT_3D_SIZE 2\n{}", rows.collect::<String>())).unwrap();
        p
    }

    #[test]
    #[ignore = "long"]
    fn a_cube_with_odd_keywords_reaches_the_picture() {
        let path = cube("odd-lut");
        let rows = std::fs::read_to_string(&path).unwrap();
        let odd = rows.replace(
            "LUT_3D_SIZE 2\n",
            "LUT_3D_SIZE 2\nLUT_3D_INPUT_RANGE 0 1\nVENDOR abc\n",
        );
        std::fs::write(&path, format!("\u{feff}{odd}")).unwrap();
        let clip = std::env::temp_dir().join(format!("anyplay-odd-lut-{}.avi", std::process::id()));
        let made = std::process::Command::new(
            std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
        )
        .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
        .args(["testsrc=size=64x64:duration=1", "-c:v", "mjpeg"])
        .arg(&clip)
        .status()
        .unwrap();
        assert!(made.success());

        let mut p = MpvPlayer::headless(&Options::null()).expect("libmpv");
        p.load(&clip).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while !p.first_frame_sent {
            assert!(Instant::now() < end, "no first frame");
            p.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut lut = crate::lut::Lut::default();
        lut.load(&path);
        // mpv builds the filter now, so a file that lut3d refuses leaves no filter.
        p.set_lut(lut.path());
        let vf = p.core.property_string("vf").unwrap_or_default();
        assert!(vf.contains("@lut:"), "{vf:?}");
        let _ = Box::new(p).release().map(JoinHandle::join);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&clip);
    }

    #[test]
    #[ignore = "long"]
    fn a_stream_starts_with_the_lut() {
        let path = cube("stream-lut");
        // Port 9 never answers: the filter chain is there before a picture is.
        let spec = StreamSpec::parse("rtmp://127.0.0.1:9/live/x").unwrap();
        let p = MpvPlayer::headless_stream(&spec, &with_lut(&path)).unwrap();
        let vf = p.core.property_string("vf").unwrap_or_default();
        assert!(vf.contains("@lut:"), "{vf:?}");
        let _ = Box::new(p).release().map(JoinHandle::join);
        let _ = std::fs::remove_file(&path);
    }

    /// A camera request for a source that no machine has: the core is there without a picture.
    fn camera() -> LiveRequest {
        LiveRequest {
            url: "av://none:0".into(),
            lavf_options: Vec::new(),
            wanted: anyplay_player::live::Wanted {
                video: true,
                audio: false,
            },
        }
    }

    #[test]
    #[ignore = "long"]
    fn a_camera_starts_with_the_lut() {
        let path = cube("camera-lut");
        let request = camera();
        let options = Options {
            audio_out: anyplay_player::AudioOut::Null,
            ..MpvPlayer::live_options(request.options(), &with_lut(&path))
        };
        let granted = Permissions {
            camera: anyplay_capture::Permission::Granted,
            audio: anyplay_capture::Permission::Granted,
        };
        let p = MpvPlayer::headless_live(&options, &request, granted).unwrap();
        let vf = p.core.property_string("vf").unwrap_or_default();
        assert!(vf.contains("@lut:"), "{vf:?}");
        let _ = Box::new(p).release().map(JoinHandle::join);
        let _ = std::fs::remove_file(&path);
    }

    /// The options of the next player with every setting that a live source takes.
    fn settings_base() -> Options {
        let device = crate::settings::AudioDevice {
            name: "coreaudio/desk".into(),
            description: "Desk".into(),
        };
        let settings = crate::settings::Settings {
            audio_output: Some(device.name.clone()),
            hardware_decode: true,
            ..Default::default()
        };
        let mut base = settings.options(&[device]);
        base.extra
            .push(("vf".into(), "@lut:lavfi=graph=null".into()));
        base
    }

    #[test]
    fn a_live_source_takes_the_settings_and_keeps_its_own_options_last() {
        let base = settings_base();
        let spec = StreamSpec::parse("rtsp://10.0.0.3/live").unwrap();
        let stream = StreamRequest::new(&spec, None).options();
        for live in [camera().options(), stream] {
            let o = MpvPlayer::live_options(live.clone(), &base);
            assert!(o.hwdec);
            let has = |k: &str| o.extra.iter().any(|(n, _)| n == k);
            assert!(has("audio-device") && has("vf"), "{:?}", o.extra);
            assert!(o.extra.ends_with(&live.extra), "{:?}", o.extra);
            // No setting writes a value that the live options or their profile set.
            for (k, _) in &base.extra {
                assert!(
                    k == "audio-device" || k == "vf" || k.starts_with("sub-"),
                    "check {k} against the low-latency profile"
                );
            }
        }
        let mut sound = camera();
        sound.wanted.video = false;
        let o = MpvPlayer::live_options(sound.options(), &base);
        assert_eq!(o.video_out, VideoOut::Null);
    }

    /// mpv itself: the live values hold, the settings are in, and the captions stay off.
    #[test]
    #[ignore = "long"]
    fn a_live_core_has_the_settings_and_the_low_latency_values() {
        let options = Options {
            video_out: VideoOut::Null,
            audio_out: anyplay_player::AudioOut::Null,
            ..MpvPlayer::live_options(camera().options(), &settings_base())
        };
        let core = Core::create(&options).unwrap();
        for (name, want) in [
            ("audio-device", "coreaudio/desk"),
            ("hwdec", "auto-copy"),
            ("icc-profile-auto", "no"),
            ("video-sync", "desync"),
            ("cache", "no"),
            ("video-latency-hacks", "yes"),
            ("pause", "no"),
            ("sid", "no"),
            ("sub-create-cc-track", "no"),
        ] {
            assert_eq!(core.property_string(name).as_deref(), Some(want), "{name}");
        }
    }

    /// SPEC 10.2: the wait for the connect timeout is on the release thread, which still joins it.
    #[test]
    #[ignore = "long"]
    fn close_does_not_wait_for_an_srt_connect() {
        // A bound socket that never answers: the caller stays in its 3 s connect.
        let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let url = format!("srt://{}", silent.local_addr().unwrap());
        let spec = StreamSpec::parse(&url).unwrap();
        let p = MpvPlayer::headless_stream(&spec, &Options::null()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        let release = Box::new(p).release().unwrap();
        let took = t.elapsed();
        assert!(took < Duration::from_millis(200), "close took {took:?}");
        release.join().unwrap();
        let took = t.elapsed();
        assert!(took > Duration::from_secs(1), "not joined: {took:?}");
    }

    #[test]
    fn color_tags_stop_reading_after_they_settle() {
        // The range stays `auto` for good: two reads that agree end the reads.
        let mut r = ReportReads::default();
        let mut current = None;
        let mut reads = 0;
        for i in 0..600 {
            r.update(f64::from(i) / 60.0, &mut current, || {
                reads += 1;
                Some(report(None))
            });
        }
        assert_eq!(reads, 2);
        assert_eq!(current, Some(report(None)));

        // mpv answers differently each time: the reads end 2 s after the first frame.
        let mut r = ReportReads::default();
        let mut current = None;
        let mut reads = 0;
        for i in 0..600 {
            r.update(f64::from(i) / 60.0, &mut current, || {
                reads += 1;
                let mut rep = report(None);
                rep.width = reads;
                Some(rep)
            });
        }
        assert_eq!(reads, 121, "every frame of the first 2 s at 60 fps");

        // A complete report is not read again, and a first `None` waits for mpv.
        let mut r = ReportReads::default();
        let mut current = None;
        let mut reads = 0;
        r.update(0.0, &mut current, || {
            reads += 1;
            None
        });
        r.update(0.1, &mut current, || {
            reads += 1;
            Some(report(Some("limited")))
        });
        r.update(0.2, &mut current, || {
            reads += 1;
            None
        });
        assert_eq!(reads, 2);
        assert_eq!(current, Some(report(Some("limited"))));
    }
}
