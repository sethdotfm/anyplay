//! The audio tap of a session (ADR 0004): readers on loopback UDP, the filter graph in mpv, the
//! meter model, and the alignment of frames to `audio-pts`.
//!
//! Order matters: the readers bind first, because the graph names their ports. The graph goes to
//! mpv at run time through argument-array commands (`mpv_command`), never the command-string
//! parser, which treats backslashes itself. Only frames of the levels stream go to
//! `MeterModel::push_frame`. Loudness frames wait in their own queues and apply at the same
//! `audio-pts`.

use crate::core::{Core, Error};
use anyplay_meters::graph::{
    AudioTrack, Monitor, TapGraph, TapTarget, TapTargets, af_string, build_lavfi_complex,
    monitor_source,
};
use anyplay_meters::model::MeterModel;
use anyplay_meters::parse::{Loudness, LoudnessSource, TapFrame};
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
    /// First and last pts of the refused records ahead that follow each other.
    run: Option<(f64, f64)>,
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
            self.last = Some(pts);
            self.since.get_or_insert(pts);
            self.run = None;
        }
        ok
    }

    /// True when the refused record `pts` ends a run that shows a jump forward in the timestamps.
    /// Before the first record of a seek passes, a run is the old position.
    fn jumped(&mut self, pts: f64) -> bool {
        let (Some(last), Some(since)) = (self.last, self.since) else {
            return false;
        };
        if pts < last {
            self.run = None;
            return false;
        }
        let first = match self.run {
            Some((first, end)) if pts >= end - 0.001 && pts <= end + Self::RUN_STEP => first,
            _ => pts,
        };
        self.run = Some((first, pts));
        let settled = self.resync.is_none() || last - since >= Self::SETTLE;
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

#[derive(Default)]
struct LoudnessLane {
    filter: StreamFilter,
    queue: VecDeque<(f64, Loudness)>,
    shown: Option<Loudness>,
}

impl LoudnessLane {
    fn clear_queue(&mut self, target: f64) {
        self.queue.clear();
        // The graph restarts on a seek, so the old reading is not the new position's.
        self.shown = None;
        self.filter.seek(target);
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
    audio_on: bool,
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
        let session = TapSession {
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
            audio_on: true,
            scratch: Vec::with_capacity(256),
            queued_pts: VecDeque::new(),
            displayed_pts: None,
            pushed: 0,
            discarded: 0,
            min_pts_since_seek: None,
        };
        core.set_property("lavfi-complex", &session.graph.lavfi_complex)?;
        session.apply_monitor(core)?;
        Ok(session)
    }

    fn pair_target(&self) -> Option<TapTarget> {
        (self.source == LoudnessSource::Pair).then(|| self.pair_reader.target())
    }

    fn apply_monitor(&self, core: &Core) -> Result<(), Error> {
        let af = af_string(
            &self.monitor,
            self.graph.channels,
            self.pair_target().as_ref(),
        );
        core.command(&["af", "set", &af])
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
    /// counting. The loudness of the monitor mix counts again from this change.
    pub fn set_monitor(&mut self, core: &Core, monitor: Monitor) -> Result<(), TapError> {
        let new_source = monitor_source(&monitor, &self.tracks);
        let to_pair = new_source == LoudnessSource::Pair;
        self.monitor = monitor;
        self.source = new_source;
        if to_pair {
            self.lanes.remove(&LoudnessSource::Pair);
        }
        self.apply_monitor(core)?;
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

    /// Audio is on or off (transport: off above 2x, backward, frame step). With it off the
    /// meters show no level, so frames are dropped. It resumes from the position `audio_pts`.
    pub fn set_audio_on(&mut self, on: bool, audio_pts: f64) {
        if on == self.audio_on {
            return;
        }
        self.audio_on = on;
        self.seek(audio_pts);
    }

    pub fn audio_on(&self) -> bool {
        self.audio_on
    }

    /// Call on every seek, with the target in the same time base as `audio-pts`. Frames that were
    /// queued for the old position go, and frames of the old position that still arrive are
    /// dropped. Held peaks and clips stay.
    pub fn seek(&mut self, target_pts: f64) {
        self.model.seek();
        self.queued_pts.clear();
        self.displayed_pts = None;
        self.min_pts_since_seek = None;
        self.levels_filter.seek(target_pts);
        self.scratch.clear();
        self.levels.drain(&mut self.scratch);
        self.scratch.clear();
        for lane in self.lanes.values_mut() {
            lane.clear_queue(target_pts);
        }
        for (i, r) in self
            .track_readers
            .iter()
            .map(|(i, r)| (LoudnessSource::Track(*i as u8), r))
            .chain([(LoudnessSource::Pair, &self.pair_reader)])
        {
            r.drain(&mut self.scratch);
            self.scratch.clear();
            self.lanes.entry(i).or_default().clear_queue(target_pts);
        }
    }

    /// Restarts every loudness stage by setting the same graph again (the sound drops out for a
    /// moment). Live sources cannot seek, so there this is the only way to count from RESET.
    pub fn restart_loudness(&mut self, core: &Core, audio_pts: f64) -> Result<(), Error> {
        core.set_property("lavfi-complex", &self.graph.lavfi_complex)?;
        self.apply_monitor(core)?;
        self.seek(audio_pts);
        self.lanes.clear();
        Ok(())
    }

    /// How the bars move. Hold, clip and the loudness do not change.
    pub fn set_ballistics(&mut self, ballistics: anyplay_meters::model::Ballistics) {
        self.model.set_ballistics(ballistics);
    }

    /// RESET: clears highest peaks, clips and fault times. Bars and holds keep following. The
    /// loudness stages restart only when mpv's graph restarts, which a seek does (checked).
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
        self.scratch.clear();
        self.levels.drain(&mut self.scratch);
        let mut frames = std::mem::take(&mut self.scratch);
        for f in frames.drain(..) {
            if self.audio_on && self.levels_filter.accept(f.pts_time) {
                self.min_pts_since_seek = Some(
                    self.min_pts_since_seek
                        .map_or(f.pts_time, |m| m.min(f.pts_time)),
                );
                self.queued_pts.push_back(f.pts_time);
                self.model.push_frame(f);
                self.pushed += 1;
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
                if let Some(l) = f.loudness
                    && self.audio_on
                    && lane.filter.accept(f.pts_time)
                {
                    lane.queue.push_back((f.pts_time, l));
                }
            }
        }
        self.scratch = frames;

        let pts = audio_pts.unwrap_or(f64::NEG_INFINITY);
        self.model.update(now, pts);
        // The model applies frames in order, so the ones that left its queue are the oldest.
        while self.queued_pts.len() > self.model.queued() {
            self.displayed_pts = self.queued_pts.pop_front();
        }
        for lane in self.lanes.values_mut() {
            while lane.queue.front().is_some_and(|(p, _)| *p <= pts) {
                lane.shown = lane.queue.pop_front().map(|(_, l)| l);
            }
        }
    }

    /// Stops the readers and clears the graph in mpv. Dropping the session stops the readers
    /// only: use this when the core goes on to play another file.
    pub fn detach(self, core: &Core) -> Result<(), Error> {
        core.set_property("lavfi-complex", "")?;
        core.command(&["af", "clr", ""])
    }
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
