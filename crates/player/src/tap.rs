//! The audio tap of a session (ADR 0004): readers on loopback UDP, the filter graph in mpv, the
//! meter model, and the alignment of frames to `audio-pts`.
//!
//! Order matters: the readers bind first, because the graph names their ports. The graph goes to
//! mpv at run time through argument-array commands (`mpv_command`), never the command-string
//! parser, which treats backslashes itself. Only frames of the levels stream go to
//! `MeterModel::push_frame`. Loudness frames wait in their own queues and apply at the same
//! `audio-pts`.
//!
//! A seek: mpv says when it begins and when it has settled. By then the first values of the new
//! place are here already, so each stream keeps its newest values and gives them again to the
//! filter of the new place.

use crate::core::{Core, Error};
use anyplay_meters::graph::{
    AudioTrack, Monitor, TapGraph, TapTarget, TapTargets, af_string, build_lavfi_complex,
    monitor_source,
};
use anyplay_meters::model::MeterModel;
use anyplay_meters::parse::{GATED_FLOOR_LUFS, Loudness, LoudnessSource, TapFrame};
use anyplay_meters::pipe::{ReaderStats, TapReader};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io;

/// Label under the integrated value. A file counts from its last seek or reset.
pub const INTEGRATED_LABEL_PLAYBACK: &str = "INTEGRATED since last seek or reset";
/// A camera cannot seek, so its integrated value counts from open or reset.
pub const INTEGRATED_LABEL_LIVE: &str = "INTEGRATED since open or reset";

pub fn integrated_label(live: bool) -> &'static str {
    if live {
        INTEGRATED_LABEL_LIVE
    } else {
        INTEGRATED_LABEL_PLAYBACK
    }
}

#[derive(Debug)]
pub enum TapError {
    Bind(io::Error),
    Graph(anyplay_meters::graph::GraphError),
    Mpv(Error),
}

impl fmt::Display for TapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TapError::Bind(e) => write!(f, "cannot open the tap socket: {e}"),
            TapError::Graph(e) => write!(f, "cannot build the tap graph: {e}"),
            TapError::Mpv(e) => write!(f, "mpv refused the tap graph: {e}"),
        }
    }
}

impl std::error::Error for TapError {}

impl From<Error> for TapError {
    fn from(e: Error) -> Self {
        TapError::Mpv(e)
    }
}

/// The audio tracks of the loaded file, as the graph builder wants them. A layout that mpv
/// names (`stereo`, `5.1`) is a standard layout. `unknown16` is not. A track with no channel
/// count is left out, because the graph refuses it and then no track has meters.
pub fn audio_tracks(core: &Core) -> Vec<AudioTrack> {
    core.tracks()
        .into_iter()
        .filter(|t| t.kind == crate::core::TrackKind::Audio && t.channels > 0)
        .map(|t| AudioTrack {
            aid: t.id,
            channels: t.channels,
            standard_layout: !t.layout.is_empty() && !t.layout.starts_with("unknown"),
        })
        .collect()
}

/// Drops frames that belong to a position that playback has left. After a seek, frames from
/// before it can still be in flight, and some of them have a pts ahead of the new position.
#[derive(Clone, Copy, Debug, Default)]
pub struct StreamFilter {
    resync: Option<f64>,
    last: Option<f64>,
    /// The first record that passed since the last seek.
    since: Option<f64>,
    /// First and last pts of the refused records that follow each other.
    run: Option<(f64, f64)>,
    /// The last record that passed is behind the one before it: the timestamps went back.
    went_back: bool,
}

impl StreamFilter {
    /// The first frame after a seek is at the target, a little before it at most.
    pub const BEFORE_TARGET: f64 = 0.5;
    /// The tap leads the sound by 0.2 to 0.6 s (ADR 0004), so the first frame is not far ahead.
    pub const AFTER_TARGET: f64 = 1.5;
    /// Lost datagrams make gaps, but not seconds.
    pub const MAX_GAP: f64 = 1.0;
    /// Refused records that follow each other for this long are a jump in the file's timestamps.
    pub const JUMP_AFTER: f64 = 0.3;
    /// Records of an old position can be in flight for about this long after a seek (ADR 0004),
    /// so until then a jump needs a run this long too.
    pub const SETTLE: f64 = 1.0;
    /// The old stage's records near the target span less than this: `BEFORE_TARGET` and the lead.
    pub const BACK_SETTLE: f64 = 2.0;
    /// Records of one stream are at most about 0.1 s apart.
    const RUN_STEP: f64 = 0.25;

    pub fn seek(&mut self, target: f64) {
        self.resync = Some(target);
        self.last = None;
        self.since = None;
        self.run = None;
    }

    pub fn accept(&mut self, pts: f64) -> bool {
        let ok = match (self.last, self.resync) {
            (Some(l), _) => pts >= l - 0.001 && pts <= l + Self::MAX_GAP,
            (None, Some(t)) => pts >= t - Self::BEFORE_TARGET && pts <= t + Self::AFTER_TARGET,
            (None, None) => true,
        };
        let ok = ok || self.jumped(pts);
        if ok {
            self.went_back = self.last.is_some_and(|l| pts < l - 0.001);
            self.last = Some(pts);
            self.since.get_or_insert(pts);
            self.run = None;
        }
        ok
    }

    /// True when the refused record `pts` ends a run that shows a jump in the timestamps, forward
    /// or back (a sender that starts again behind the same connection). Before the first record of a seek passes, a run is the old position.
    fn jumped(&mut self, pts: f64) -> bool {
        let (Some(last), Some(since)) = (self.last, self.since) else {
            return false;
        };
        let first = match self.run {
            Some((first, end)) if pts >= end - 0.001 && pts <= end + Self::RUN_STEP => first,
            _ => pts,
        };
        self.run = Some((first, pts));
        // After a seek the last records of the old stage can pass and then come again, from behind.
        let settle = if pts < last {
            Self::BACK_SETTLE
        } else {
            Self::SETTLE
        };
        let settled = self.resync.is_none() || last - since >= settle;
        let need = if settled {
            Self::JUMP_AFTER
        } else {
            Self::SETTLE
        };
        pts - first >= need - 1e-6
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TapStats {
    pub levels: ReaderStats,
    /// Levels frames that went to the model.
    pub pushed: u64,
    /// Levels frames dropped as stale or while audio was off.
    pub discarded: u64,
    /// The lowest pts that reached the model since the last seek.
    pub min_pts_since_seek: Option<f64>,
}

/// The newest frames of one stage since mpv built it. A seek builds each stage again, and its
/// frame counter then starts at 0.
#[derive(Default)]
struct Recent {
    frames: VecDeque<TapFrame>,
    /// Frames up to this counter value belong to the stage that a new `af` replaced.
    replaced: Option<u64>,
}

impl Recent {
    /// About 5 s of levels: far more than the 0.2 to 0.6 s that the tap leads the sound by.
    const KEEP: usize = 256;

    /// False for a frame of a replaced stage.
    fn push(&mut self, f: &TapFrame) -> bool {
        if self.replaced.is_some_and(|last| f.frame > last) {
            self.replaced = Some(f.frame);
            return false;
        }
        self.replaced = None;
        if self.frames.back().is_some_and(|b| f.frame <= b.frame) {
            self.frames.clear();
        }
        if self.frames.len() >= Self::KEEP {
            self.frames.pop_front();
        }
        self.frames.push_back(*f);
        true
    }

    /// The stage is replaced now: what it still sends is of the old mix.
    fn replace(&mut self) {
        self.replaced = self.frames.back().map(|f| f.frame).or(self.replaced);
        self.frames.clear();
    }
}

/// Integrated loudness and true peak from a start that can move without a restart of the stage.
/// The momentary loudness of a record is the loudness of one gating block of ITU-R BS.1770: 400 ms,
/// a new one each 100 ms.
struct Count {
    /// Seconds of the stream. `None` counts everything.
    from: Option<f64>,
    /// The last record that counts, so that a record that comes again does not count twice.
    to: Option<f64>,
    /// Blocks for each `BIN_LU` above the absolute gate.
    blocks: Vec<u32>,
    integrated_lufs: f32,
    true_peak_dbtp: f32,
}

impl Count {
    const BIN_LU: f64 = 0.01;
    const TOP_LUFS: f64 = 20.0;
    const RELATIVE_GATE_LU: f64 = -10.0;
    /// Seconds in a record.
    const RECORD_S: f64 = 0.1;
    /// A record gives the block that ends with it, so the block starts this long before it.
    const BLOCK_BEFORE_S: f64 = 0.3;

    fn new(from: Option<f64>) -> Self {
        Count {
            from,
            to: None,
            blocks: Vec::new(),
            integrated_lufs: f32::NEG_INFINITY,
            true_peak_dbtp: f32::NEG_INFINITY,
        }
    }

    /// The timestamps go on from `pts`, behind the records that count already.
    fn went_back(&mut self, pts: f64) {
        self.to = None;
        self.from = self.from.map(|f| f.min(pts));
    }

    fn add(&mut self, pts: f64, momentary_lufs: f32, peak_db: f32) {
        // The nearest record: the start can be anywhere in one.
        let half = Self::RECORD_S / 2.0;
        if self.to.is_some_and(|to| pts < to + half) {
            return;
        }
        self.to = Some(pts);
        let from = self.from.unwrap_or(f64::NEG_INFINITY);
        if pts >= from - half {
            self.true_peak_dbtp = self.true_peak_dbtp.max(peak_db);
        }
        let gate = f64::from(GATED_FLOOR_LUFS);
        let m = f64::from(momentary_lufs);
        if pts - Self::BLOCK_BEFORE_S < from - half || m.is_nan() || m < gate {
            return;
        }
        let bins = ((Self::TOP_LUFS - gate) / Self::BIN_LU) as usize;
        self.blocks.resize(bins, 0);
        self.blocks[(((m - gate) / Self::BIN_LU) as usize).min(bins - 1)] += 1;
        let level = |i: usize| gate + (i as f64 + 0.5) * Self::BIN_LU;
        let mean = |first: usize| {
            let (mut n, mut sum) = (0.0, 0.0);
            for (i, &c) in self
                .blocks
                .iter()
                .enumerate()
                .skip(first)
                .filter(|b| *b.1 > 0)
            {
                n += f64::from(c);
                sum += f64::from(c) * 10f64.powf(level(i) / 10.0);
            }
            10.0 * (sum / n).log10()
        };
        let relative = ((mean(0) + Self::RELATIVE_GATE_LU - gate) / Self::BIN_LU).max(0.0);
        self.integrated_lufs = mean(relative as usize) as f32;
    }
}

struct LoudnessLane {
    filter: StreamFilter,
    recent: Recent,
    queue: VecDeque<(f64, Loudness)>,
    shown: Option<Loudness>,
    /// Pts of the reading in `shown`.
    shown_pts: f64,
    count: Count,
}

impl Default for LoudnessLane {
    fn default() -> Self {
        LoudnessLane {
            filter: StreamFilter::default(),
            recent: Recent::default(),
            queue: VecDeque::new(),
            shown: None,
            shown_pts: f64::NEG_INFINITY,
            count: Count::new(None),
        }
    }
}

impl LoudnessLane {
    /// After the last record of a sound, its windows are empty at these times. The rest of 0.1 s is
    /// for records that come late.
    const MOMENTARY_ENDS_S: f64 = 0.6;
    const SHORT_TERM_ENDS_S: f64 = 3.2;

    fn clear(&mut self) {
        self.queue.clear();
        self.shown = None;
    }

    fn count_from(&mut self, pts: f64) {
        self.count = Count::new(Some(pts));
        if let Some(l) = self.shown.as_mut() {
            l.integrated_lufs = f32::NEG_INFINITY;
            l.true_peak_dbtp = f32::NEG_INFINITY;
        }
    }

    /// Takes a record that passed `recent`, when its time belongs to this place.
    fn take(&mut self, f: &TapFrame) {
        let Some(mut l) = f.loudness else { return };
        if self.filter.accept(f.pts_time) {
            if self.filter.went_back {
                self.apply(f64::INFINITY);
                self.count.went_back(f.pts_time);
            }
            // The stage has true peaks of this record alone, as levels at four times the rate.
            l.true_peak_dbtp = f
                .channels()
                .iter()
                .fold(f32::NEG_INFINITY, |p, c| p.max(c.peak_db));
            self.queue.push_back((f.pts_time, l));
        }
    }

    fn apply(&mut self, pts: f64) {
        while self.queue.front().is_some_and(|(p, _)| *p <= pts) {
            let Some((p, mut l)) = self.queue.pop_front() else {
                break;
            };
            self.count.add(p, l.momentary_lufs, l.true_peak_dbtp);
            l.integrated_lufs = self.count.integrated_lufs;
            l.true_peak_dbtp = self.count.true_peak_dbtp;
            self.shown = Some(l);
            self.shown_pts = p;
        }
        // Infinity asks for all records at the end of the file, and is not a time.
        if let Some(l) = self.shown.as_mut().filter(|_| pts.is_finite()) {
            if pts > self.shown_pts + Self::MOMENTARY_ENDS_S {
                l.momentary_lufs = f32::NEG_INFINITY;
            }
            if pts > self.shown_pts + Self::SHORT_TERM_ENDS_S {
                l.short_term_lufs = f32::NEG_INFINITY;
            }
        }
    }
}

/// The place that playback has now, for the streams of the tap.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    target: f64,
    /// Monotonic seconds of the first update here.
    since: Option<f64>,
    /// Where the sound was when the last seek began.
    left: Option<f64>,
    /// The file is stopped, so no bar of the old place falls by itself.
    stopped: bool,
    /// The sound is where it was before the seek, or its new position is not here yet.
    same: bool,
}

impl Place {
    /// The position can come from mpv after its event for the end of a seek.
    const LATE_POSITION_S: f64 = 0.5;

    /// A stopped file that seems to be where it was can still get its new position.
    fn unsure(&self, now: f64) -> bool {
        self.stopped && self.same && (self.since).is_none_or(|s| now - s < Self::LATE_POSITION_S)
    }
}

pub struct TapSession {
    graph: TapGraph,
    tracks: Vec<AudioTrack>,
    levels: TapReader,
    /// Readers of the track loudness stages, by position in `tracks`.
    track_readers: Vec<(usize, TapReader)>,
    pair_reader: TapReader,
    model: MeterModel,
    monitor: Monitor,
    source: LoudnessSource,
    lanes: HashMap<LoudnessSource, LoudnessLane>,
    levels_filter: StreamFilter,
    levels_recent: Recent,
    audio_on: bool,
    /// mpv seeks: values wait in `Recent` until it says where playback goes on.
    seeking: bool,
    place: Place,
    /// The sound position of the last update.
    at: Option<f64>,
    /// The `af` that mpv has.
    af: String,
    scratch: Vec<TapFrame>,
    /// Pts of the frames in the model's queue, in step with it.
    queued_pts: VecDeque<f64>,
    displayed_pts: Option<f64>,
    pushed: u64,
    discarded: u64,
    min_pts_since_seek: Option<f64>,
}

impl fmt::Debug for TapSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TapSession")
            .field("channels", &self.graph.channels)
            .field("source", &self.source)
            .finish()
    }
}

impl TapSession {
    /// Starts the tap for the loaded file. `Ok(None)` is the no-audio state: nothing is bound,
    /// no thread runs and mpv gets no graph.
    pub fn start_for_core(core: &Core) -> Result<Option<TapSession>, TapError> {
        let tracks = audio_tracks(core);
        if tracks.is_empty() {
            return Ok(None);
        }
        Self::start(core, &tracks).map(Some)
    }

    pub fn start(core: &Core, tracks: &[AudioTrack]) -> Result<TapSession, TapError> {
        let levels = TapReader::bind(None).map_err(TapError::Bind)?;
        // A track with a loudness stage gets its own socket. The others use any target.
        let mut track_readers = Vec::new();
        let mut targets = Vec::with_capacity(tracks.len());
        for (i, t) in tracks.iter().enumerate() {
            if t.has_loudness_source() {
                let r = TapReader::bind(Some(LoudnessSource::Track(i as u8)))
                    .map_err(TapError::Bind)?;
                targets.push(r.target());
                track_readers.push((i, r));
            } else {
                targets.push(levels.target());
            }
        }
        let pair_reader = TapReader::bind(Some(LoudnessSource::Pair)).map_err(TapError::Bind)?;
        let graph = build_lavfi_complex(
            tracks,
            &TapTargets {
                levels: levels.target(),
                tracks: targets,
            },
        )
        .map_err(TapError::Graph)?;
        // The graph cut a track that crossed the channel limit: its reader has no stage.
        track_readers.retain(|(i, _)| graph.sources.iter().any(|s| s.track == *i));

        let monitor = Monitor::default_for(graph.channels);
        let source = monitor_source(&monitor, tracks);
        let mut session = TapSession {
            model: MeterModel::new(graph.channels as usize),
            graph,
            tracks: tracks.to_vec(),
            levels,
            track_readers,
            pair_reader,
            monitor,
            source,
            lanes: HashMap::new(),
            levels_filter: StreamFilter::default(),
            levels_recent: Recent::default(),
            audio_on: true,
            seeking: false,
            place: Place::default(),
            at: None,
            af: String::new(),
            scratch: Vec::with_capacity(256),
            queued_pts: VecDeque::new(),
            displayed_pts: None,
            pushed: 0,
            discarded: 0,
            min_pts_since_seek: None,
        };
        set_graph(core, &session.graph.lavfi_complex)?;
        session.apply_monitor(core)?;
        Ok(session)
    }

    fn pair_target(&self) -> Option<TapTarget> {
        (self.source == LoudnessSource::Pair).then(|| self.pair_reader.target())
    }

    fn apply_monitor(&mut self, core: &Core) -> Result<(), Error> {
        let af = af_string(
            &self.monitor,
            self.graph.channels,
            self.pair_target().as_ref(),
        );
        core.command(&["af", "set", &af])?;
        self.af = af;
        Ok(())
    }

    /// Channels that the meters show.
    pub fn channels(&self) -> u32 {
        self.graph.channels
    }

    pub fn channels_not_shown(&self) -> u32 {
        self.graph.channels_not_shown
    }

    pub fn model(&self) -> &MeterModel {
        &self.model
    }

    pub fn monitor(&self) -> &Monitor {
        &self.monitor
    }

    /// Where the loudness of the routes comes from.
    pub fn source(&self) -> LoudnessSource {
        self.source
    }

    /// Applies a new monitor mix. Only `af` changes, so the loudness of every track goes on
    /// counting. The loudness of the monitor mix counts again from `audio_pts` when the routes
    /// change. Solo and mute do not touch its filter, and mpv keeps an equal filter running.
    pub fn set_monitor(
        &mut self,
        core: &Core,
        monitor: Monitor,
        audio_pts: f64,
    ) -> Result<(), TapError> {
        let routes = monitor.routes != self.monitor.routes;
        let was = std::mem::replace(&mut self.source, monitor_source(&monitor, &self.tracks));
        self.monitor = monitor;
        self.apply_monitor(core)?;
        if self.source == LoudnessSource::Pair && (routes || was != self.source) {
            let mut late = Vec::new();
            self.pair_reader.drain(&mut late);
            let lane = self.lanes.entry(LoudnessSource::Pair).or_default();
            for f in &late {
                lane.recent.push(f);
            }
            if was == LoudnessSource::Pair {
                lane.recent.replace();
            }
            lane.clear();
            lane.filter.seek(audio_pts);
            lane.count_from(audio_pts);
        }
        Ok(())
    }

    /// Loudness of the routes' source, as of the audio position.
    pub fn loudness(&self) -> Option<Loudness> {
        self.track_or_pair(self.source)
    }

    /// Loudness of one track by position in the track list, if it has a loudness stage.
    pub fn track_loudness(&self, track: usize) -> Option<Loudness> {
        self.track_or_pair(LoudnessSource::Track(track as u8))
    }

    /// Where the integrated loudness and the true peak of the source start, in seconds of the
    /// stream. `None` while they count from the open.
    pub fn loudness_from(&self) -> Option<f64> {
        self.lanes.get(&self.source)?.count.from
    }

    fn track_or_pair(&self, s: LoudnessSource) -> Option<Loudness> {
        self.lanes.get(&s).and_then(|l| l.shown)
    }

    /// The pts of the frame the meters show now.
    pub fn displayed_pts(&self) -> Option<f64> {
        self.displayed_pts
    }

    pub fn stats(&self) -> TapStats {
        TapStats {
            levels: self.levels.stats(),
            pushed: self.pushed,
            discarded: self.discarded,
            min_pts_since_seek: self.min_pts_since_seek,
        }
    }

    /// Frames waiting in the readers, for the lead check.
    pub fn queued(&self) -> usize {
        self.levels.queued() + self.model.queued()
    }

    /// Audio is on or off (transport: off above 2x and backward). With it off the meters show no
    /// level. It resumes from the position `audio_pts`.
    pub fn set_audio_on(&mut self, on: bool, audio_pts: f64) {
        if on == self.audio_on {
            return;
        }
        self.audio_on = on;
        self.place.left = None;
        self.place.stopped = false;
        self.go_to(audio_pts);
    }

    pub fn audio_on(&self) -> bool {
        self.audio_on
    }

    /// mpv begins a seek. What the meters show is of the old place until `seek`.
    pub fn seek_begins(&mut self) {
        if !self.seeking {
            self.place.left = self.at.filter(|_| self.audio_on);
        }
        self.seeking = true;
        self.model.seek();
        self.queued_pts.clear();
        for lane in self.lanes.values_mut() {
            lane.queue.clear();
        }
    }

    /// Playback goes on at `target_pts`, in the same time base as `audio-pts`. Frames that wait for
    /// the old position go, and frames of the old position that still arrive are dropped. Held
    /// peaks and clips stay. When mpv only went back to where it was, the loudness goes on. In a
    /// `stopped` file the bars of the old place go too.
    pub fn seek(&mut self, target_pts: f64, stopped: bool) {
        if !self.seeking {
            self.place.left = None;
        }
        self.place.stopped = stopped;
        self.go_to(target_pts);
    }

    fn go_to(&mut self, target_pts: f64) {
        /// mpv seeks to where it is when it builds a chain again. That is no seek of the operator.
        const SAME_PLACE_S: f64 = 0.1;
        let same = (self.place.left).is_some_and(|l| (l - target_pts).abs() < SAME_PLACE_S);
        self.seeking = false;
        self.place.target = target_pts;
        self.place.since = None;
        self.place.same = same;
        self.model.seek();
        if !same && self.place.stopped {
            self.model.clear_bars();
        }
        self.queued_pts.clear();
        self.displayed_pts = None;
        self.min_pts_since_seek = None;
        self.receive(false);
        self.levels_filter.seek(target_pts);
        for lane in self.lanes.values_mut() {
            lane.filter.seek(target_pts);
            lane.queue.clear();
            if !same {
                lane.clear();
                lane.count_from(target_pts);
            }
        }
        if self.audio_on {
            for f in std::mem::take(&mut self.levels_recent.frames) {
                self.push_level(&f);
                self.levels_recent.frames.push_back(f);
            }
            for lane in self.lanes.values_mut() {
                let recent = std::mem::take(&mut lane.recent.frames);
                recent.iter().for_each(|f| lane.take(f));
                lane.recent.frames = recent;
            }
        }
    }

    fn push_level(&mut self, f: &TapFrame) {
        if self.levels_filter.accept(f.pts_time) {
            if self.levels_filter.went_back {
                // Frames of the old time would wait for a position that does not come again.
                self.model.apply_queue();
                self.model.seek();
                self.queued_pts.clear();
            }
            let min = self.min_pts_since_seek.unwrap_or(f.pts_time);
            self.min_pts_since_seek = Some(min.min(f.pts_time));
            self.queued_pts.push_back(f.pts_time);
            self.model.push_frame(*f);
            self.pushed += 1;
        } else {
            self.discarded += 1;
        }
    }

    /// Takes what the readers have. The frames go on to the meters when `show` is true.
    fn receive(&mut self, show: bool) {
        let mut frames = std::mem::take(&mut self.scratch);
        frames.clear();
        self.levels.drain(&mut frames);
        for f in frames.drain(..) {
            self.levels_recent.push(&f);
            if show {
                self.push_level(&f);
            } else {
                self.discarded += 1;
            }
        }
        for (src, reader) in self
            .track_readers
            .iter()
            .map(|(i, r)| (LoudnessSource::Track(*i as u8), r))
            .chain([(LoudnessSource::Pair, &self.pair_reader)])
        {
            reader.drain(&mut frames);
            let lane = self.lanes.entry(src).or_default();
            for f in frames.drain(..) {
                if lane.recent.push(&f) && show {
                    lane.take(&f);
                }
            }
        }
        self.scratch = frames;
    }

    /// INTEGRATED and TRUE PEAK count from `audio_pts`. The stages in mpv run on, so the sound
    /// has no gap, and values that wait for their time count.
    pub fn restart_loudness(&mut self, audio_pts: f64) {
        for lane in self.lanes.values_mut() {
            lane.count_from(audio_pts);
        }
    }

    /// True for a short time after a seek until the meters show the new place. A paused file needs
    /// updates until then.
    pub fn waits_for_place(&self, now: f64) -> bool {
        const WAIT_S: f64 = 0.5;
        !self.seeking
            && self.audio_on
            && (self.displayed_pts.is_none() || self.place.unsure(now))
            && self.place.since.is_none_or(|s| now - s < WAIT_S)
    }

    /// How the bars move. Hold, clip and the loudness do not change.
    pub fn set_ballistics(&mut self, ballistics: anyplay_meters::model::Ballistics) {
        self.model.set_ballistics(ballistics);
    }

    /// RESET: clears highest peaks, clips and fault times. Bars and holds keep following.
    pub fn reset(&mut self) {
        self.model.reset();
    }

    /// Clears the clip latch of one channel from 1, or of all for `None`.
    pub fn clear_clip(&mut self, channel: Option<u32>) {
        self.model.clear_clip(channel);
    }

    /// Moves the meters to `now` (monotonic seconds) and the audio position. Call it on each
    /// UI update.
    pub fn update(&mut self, now: f64, audio_pts: Option<f64>) {
        let since = *self.place.since.get_or_insert(now);
        if let Some(pts) = audio_pts.filter(|p| p.is_finite())
            && !self.seeking
            && self.place.left.is_some()
            && (self.displayed_pts.is_none() || self.place.unsure(now))
            && now - since < Place::LATE_POSITION_S
            && (pts - self.place.target).abs() > StreamFilter::BEFORE_TARGET
        {
            self.go_to(pts);
            self.place.since = Some(since);
        }
        self.receive(self.audio_on && !self.seeking);
        self.at = audio_pts.filter(|p| p.is_finite()).or(self.at);

        // Another update of the model would let the bars of a stopped file fall.
        if self.displayed_pts.is_some() && self.place.unsure(now) {
            return;
        }
        let pts = audio_pts.unwrap_or(f64::NEG_INFINITY);
        // After a seek the sound output's delay puts a stopped file before its first level.
        let first = (self.queued_pts.front())
            .filter(|_| self.place.stopped && self.displayed_pts.is_none());
        self.model.update(now, first.map_or(pts, |f| pts.max(*f)));
        // The model applies frames in order, so the ones that left its queue are the oldest.
        while self.queued_pts.len() > self.model.queued() {
            self.displayed_pts = self.queued_pts.pop_front();
        }
        for lane in self.lanes.values_mut() {
            lane.apply(pts);
        }
    }

    /// Stops the readers and clears the graph in mpv. Dropping the session stops the readers
    /// only: use this when the core goes on to play another file.
    pub fn detach(self, core: &Core) -> Result<(), Error> {
        set_graph(core, "")?;
        core.command(&["af", "clr", ""])
    }
}

/// mpv stops the read of every caption track when the graph changes, and `sid` keeps its value.
/// Only a change of `sid` starts it again. Async, as mpv can hold a call for 200 ms here.
fn set_graph(core: &Core, graph: &str) -> Result<(), Error> {
    let sid = core.property_string("sid");
    core.set_property("lavfi-complex", graph)?;
    if let Some(sid) = sid.filter(|s| s != "no" && s != "auto") {
        core.command_async(&["set", "sid", "no"])?;
        core.command_async(&["set", "sid", &sid])?;
    }
    Ok(())
}

/// The audio position in the time base of the tap, from mpv.
pub fn audio_position(core: &Core) -> Option<f64> {
    core.property_f64("audio-pts")
        .or_else(|| core.property_f64("time-pos"))
}

/// `audio_position` from the values that `Core::watch_for_display` keeps: it never waits for the
/// mpv core thread.
pub fn watched_audio_position(core: &Core) -> Option<f64> {
    core.watched_f64("audio-pts")
        .or_else(|| core.watched_f64("time-pos"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyplay_meters::parse::ChannelLevel;

    #[test]
    fn count_gates_and_starts_at_its_time() {
        // A loud 2 s, then 4 s at -20 with a pause at -50 in it.
        let feed = |c: &mut Count| {
            for i in 0..60 {
                let (m, peak) = match i {
                    0..20 => (-5.0, 1.0),
                    40..50 => (-50.0, -47.0),
                    _ => (-20.0, -17.0),
                };
                c.add(f64::from(i) * 0.1, m, peak);
            }
        };
        let mut c = Count::new(Some(2.0));
        feed(&mut c);
        assert!(
            (c.integrated_lufs + 20.0).abs() < 0.02,
            "{}",
            c.integrated_lufs
        );
        assert_eq!(c.true_peak_dbtp, -17.0);
        // The same records again, after mpv went back to where it was, change nothing.
        let blocks = c.blocks.clone();
        feed(&mut c);
        assert_eq!(c.blocks, blocks);
        let mut all = Count::new(None);
        feed(&mut all);
        assert_eq!(all.true_peak_dbtp, 1.0);
        assert!(all.integrated_lufs > -12.0, "{}", all.integrated_lufs);
        // Under the absolute gate there is no value.
        let mut silent = Count::new(None);
        silent.add(1.0, -120.7, f32::NEG_INFINITY);
        assert_eq!(silent.integrated_lufs, f32::NEG_INFINITY);
    }

    #[test]
    fn recent_keeps_one_stage_and_drops_a_replaced_one() {
        let f = |n: u64| TapFrame::from_levels(n, n as f64 * 0.1, &[ChannelLevel::SILENT]);
        let mut r = Recent::default();
        for n in 0..5 {
            assert!(r.push(&f(n)));
        }
        // A seek: the counter starts again.
        assert!(r.push(&f(0)) && r.push(&f(1)));
        assert_eq!(r.frames.len(), 2);
        r.replace();
        // Late records of the old mix.
        assert!(!r.push(&f(2)) && !r.push(&f(3)));
        assert!(r.push(&f(0)) && r.push(&f(1)));
        assert_eq!(r.frames.len(), 2);
    }

    #[test]
    fn filter_passes_everything_before_any_seek() {
        let mut f = StreamFilter::default();
        assert!(f.accept(12.0));
        assert!(f.accept(12.02));
    }

    #[test]
    fn filter_drops_old_frames_after_a_backward_seek() {
        let mut f = StreamFilter::default();
        assert!(f.accept(8.0));
        f.seek(2.0);
        // Frames of the old position still arriving.
        assert!(!f.accept(8.02));
        assert!(!f.accept(8.04));
        // The first frame of the new position.
        assert!(f.accept(2.0));
        assert!(f.accept(2.02));
        // A late straggler from the old position is far ahead of the new one.
        assert!(!f.accept(8.06));
        assert!(f.accept(2.04));
    }

    #[test]
    fn filter_drops_old_frames_after_a_forward_seek() {
        let mut f = StreamFilter::default();
        assert!(f.accept(5.0));
        f.seek(20.0);
        assert!(!f.accept(5.3));
        assert!(!f.accept(5.32));
        assert!(f.accept(19.9));
    }

    #[test]
    fn filter_accepts_a_small_seek_ahead() {
        let mut f = StreamFilter::default();
        assert!(f.accept(5.3));
        f.seek(5.1);
        // These frames of the old stream are still true data of the file.
        assert!(f.accept(5.3));
    }

    #[test]
    fn filter_allows_gaps_but_not_jumps() {
        let mut f = StreamFilter::default();
        assert!(f.accept(1.0));
        assert!(f.accept(1.4));
        assert!(!f.accept(9.0));
        assert!(f.accept(1.42));
    }

    /// Feeds records each `step` seconds over `from..to` and gives the times that pass.
    fn feed(f: &mut StreamFilter, from: f64, to: f64, step: f64) -> Vec<f64> {
        let n = ((to - from) / step).round() as usize;
        (0..n)
            .map(|i| from + i as f64 * step)
            .filter(|t| f.accept(*t))
            .collect()
    }

    #[test]
    fn filter_recovers_from_a_jump_in_the_timestamps() {
        // The record steps of the levels and of the loudness stages.
        for step in [0.02, 0.1] {
            let mut f = StreamFilter::default();
            f.seek(2.0);
            feed(&mut f, 2.0, 6.8, step);
            let passed = feed(&mut f, 9.8, 12.0, step);
            let first = *passed.first().expect("the meters come back");
            assert!((10.1 - 1e-6..10.1 + 2.0 * step).contains(&first), "{first}");
            // Every record after that passes, up to the last.
            let want = ((12.0 - first) / step).round() as usize;
            assert_eq!(passed.len(), want, "step {step}");
            // The limit still holds at the new position.
            assert!(!f.accept(20.0));
            assert!(f.accept(12.0));
        }
    }

    #[test]
    fn filter_refuses_a_run_of_old_records_after_a_seek() {
        // Nothing of the new position has come yet.
        let mut f = StreamFilter::default();
        feed(&mut f, 5.0, 8.0, 0.02);
        f.seek(2.0);
        assert!(feed(&mut f, 8.0, 9.5, 0.02).is_empty());
        assert!(f.accept(2.0));
        // Two seeks in a row: a few records near the target, then a burst of the seek between.
        let mut f = StreamFilter::default();
        f.seek(2.0);
        assert_eq!(feed(&mut f, 2.1, 2.5, 0.02).len(), 20);
        assert!(feed(&mut f, 8.0, 8.9, 0.02).is_empty());
        assert!(f.accept(2.5));
    }

    /// A sender that starts again behind the same connection counts from zero again.
    #[test]
    fn filter_recovers_when_the_timestamps_go_back() {
        for step in [0.02, 0.1] {
            let mut f = StreamFilter::default();
            feed(&mut f, 0.0, 9.4, step);
            let passed = feed(&mut f, 1.4, 6.0, step);
            let first = *passed.first().expect("a record");
            assert!(first <= 1.4 + StreamFilter::JUMP_AFTER + step, "{first}");
        }
    }

    /// After a seek the newest records of the old stage pass first when they are near the target,
    /// and the new stage starts behind them.
    #[test]
    fn filter_drops_records_that_come_again_after_a_seek() {
        let mut f = StreamFilter::default();
        f.seek(5.0);
        let last = *feed(&mut f, 4.6, 5.9, 0.02).last().unwrap();
        let again = feed(&mut f, 5.0, 7.0, 0.02);
        assert!(*again.first().unwrap() >= last - 0.001, "{again:?}");
        // The old place behind the new one: a burst that a seek forward left.
        let mut f = StreamFilter::default();
        f.seek(8.0);
        assert_eq!(feed(&mut f, 8.0, 8.4, 0.02).len(), 20);
        assert!(feed(&mut f, 2.0, 2.9, 0.02).is_empty());
        assert!(f.accept(8.4));
    }

    #[test]
    fn filter_does_not_recover_on_scattered_records() {
        let mut f = StreamFilter::default();
        feed(&mut f, 1.0, 4.0, 0.02);
        // Good records between them break the run.
        for i in 0..50 {
            let t = f64::from(i) * 0.02;
            assert!(!f.accept(9.0 + t));
            assert!(f.accept(4.0 + t));
        }
        // Far apart, they are not one stream.
        for t in [20.0, 20.9, 21.8, 22.7] {
            assert!(!f.accept(t), "{t}");
        }
    }
}
