//! Meters and the mode row: the monitor mix state, the view of the meter model, and the faults
//! that the meters raise (SPEC 6 and 9). The tap itself lives in `anyplay-player`; this module
//! holds the parts that need no libmpv.

use anyplay_meters::graph::{Monitor, Route};
use anyplay_meters::model::{Ballistics, ChannelMeter, MeterEvent, MeterEventKind};
use anyplay_meters::parse::{
    Loudness as TapLoudness, LoudnessSource, integrated_reading, window_reading,
};
use anyplay_ui::labels;
use anyplay_ui::model::{
    ActiveTrack, Audio, Channel, EventData, EventKind, Fault, FaultEvent, FaultKind, Loudness,
    Side, Track as UiTrack,
};

#[derive(Clone, Debug, PartialEq)]
pub struct TrackInfo {
    pub channels: u32,
    /// mpv's layout name (`stereo`, `5.1`), or text such as `unknown16`.
    pub layout: String,
}

/// What the player can say about the audio now. `None` from the player means the tap has not
/// started yet. No tracks means the file has no audio.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSnapshot {
    pub tracks: Vec<TrackInfo>,
    /// The channels that the meters show, at most 32.
    pub channels: Vec<ChannelMeter>,
    pub channels_not_shown: u32,
    /// Clip and no-signal ranges of the meters since the last reset.
    pub events: Vec<MeterEvent>,
    /// Events past the model's cap, as (kind, channel from 1, count). The count goes on.
    pub uncounted_events: Vec<(MeterEventKind, u32, u64)>,
    pub loudness: Option<TapLoudness>,
    pub source: LoudnessSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AudioCmd {
    SetMonitor(Monitor),
    /// The listening volume in dB, at most 0. `VOLUME_OFF_DB` and below is silence.
    SetVolume(f32),
    /// How the bars move. The player keeps it for the next file too.
    SetBallistics(Ballistics),
    /// RESET: peaks, clips and fault times.
    Reset,
    /// Clears the clip latch of one channel from 1, or of all for `None`. Nothing else resets.
    ClearClip(Option<u32>),
    /// INTEGRATED and TRUE PEAK count from here, with no gap in the sound. A seek does it already,
    /// so only RESET, a point move and a pass through IN by play ask for it.
    RestartLoudness,
    /// The active track: the tap starts again on it, or on all tracks (SPEC 6.1).
    SetTrack(ActiveTrack),
}

/// Momentary loudness needs this much playback after a change of track (its window).
pub const MOMENTARY_WINDOW_S: f64 = 0.4;
/// Short-term loudness needs this much.
pub const SHORT_TERM_WINDOW_S: f64 = 3.0;

/// mpv's `volume` in percent for a gain in dB. mpv applies `(volume / 100)^3` as amplitude, so
/// the percent that gives `db` is `100 * 10^(db / 60)`. 100 is no gain and the fader never goes above it.
pub fn volume_percent(db: f32) -> f64 {
    if db <= anyplay_ui::model::VOLUME_OFF_DB {
        return 0.0;
    }
    100.0 * 10f64.powf(f64::from(db.min(0.0)) / 60.0)
}

/// What the view model takes from the audio.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioView {
    pub audio: Audio,
    pub loudness: Loudness,
    /// Faults of the audio, in order of first occurrence.
    pub faults: Vec<Fault>,
    /// The same faults with their ranges, and the true peak.
    pub events: Vec<FaultEvent>,
    /// Events that the meter model did not keep: (kind, channel, count), for the count of an entry.
    pub uncounted: Vec<(EventKind, usize, u64)>,
    /// Times of clips that the operator cleared by a click. Their timeline marks stay until RESET.
    pub cleared_clips: Vec<f64>,
}

impl AudioView {
    pub fn none() -> Self {
        Self {
            audio: Audio::default(),
            loudness: Loudness::default(),
            faults: Vec::new(),
            events: Vec::new(),
            uncounted: Vec::new(),
            cleared_clips: Vec::new(),
        }
    }
}

/// The mode row's state: solo and mute sets and the monitor pair (SPEC 6.3), and the one
/// fault that the meters latch until RESET.
#[derive(Debug, Default)]
pub struct AudioState {
    monitor: Option<Monitor>,
    channels: u32,
    /// Seconds of the first true peak above 0 dBTP since the last reset.
    true_peak_at: Option<f64>,
    /// Highest true peak since that time. The tool reports a running maximum, so the range stays
    /// open until RESET.
    true_peak_max: f32,
    /// The clip time of each channel in the last view, so a clear can keep its timeline mark.
    clip_times: Vec<Option<f64>>,
    cleared_clips: Vec<f64>,
    /// The active track. `None` shows every track, as with ALL TRACKS.
    pick: Option<ActiveTrack>,
    /// The playhead at the last change of track: the loudness windows fill again from there.
    changed_at: Option<f64>,
    /// Meter events of the tracks played before a change: history of this session until RESET.
    kept_events: Vec<FaultEvent>,
    /// Meter events of the last view, kept by a change.
    last_events: Vec<FaultEvent>,
}

impl AudioState {
    /// The mix for `channels` channels. A new file or a new channel count starts from the default.
    fn ensure(&mut self, channels: u32) {
        if self.channels != channels || self.monitor.is_none() {
            self.channels = channels;
            self.monitor = (channels > 0).then(|| Monitor::default_for(channels));
        }
    }

    pub fn monitor(&self) -> Option<&Monitor> {
        self.monitor.as_ref()
    }

    fn in_range(&self, n: usize) -> bool {
        n >= 1 && n <= self.channels as usize
    }

    /// Each change returns the mix to send to the player, or `None` for a channel that is not in the file.
    pub fn toggle_solo(&mut self, n: usize) -> Option<Monitor> {
        if !self.in_range(n) {
            return None;
        }
        let m = self.monitor.as_mut()?;
        if !m.solo.remove(&(n as u32)) {
            m.solo.insert(n as u32);
        }
        Some(m.clone())
    }

    pub fn toggle_mute(&mut self, n: usize) -> Option<Monitor> {
        if !self.in_range(n) {
            return None;
        }
        let m = self.monitor.as_mut()?;
        if !m.mute.remove(&(n as u32)) {
            m.mute.insert(n as u32);
        }
        Some(m.clone())
    }

    /// A press on the route tag: L, R, M, X and back to L.
    pub fn cycle_route(&mut self, n: usize) -> Option<Monitor> {
        if !self.in_range(n) {
            return None;
        }
        let m = self.monitor.as_mut()?;
        m.cycle(n as u32).then(|| m.clone())
    }

    /// RESET clears the latched fault. The meter model clears its own clips and fault times.
    pub fn reset(&mut self) {
        self.true_peak_at = None;
        self.true_peak_max = 0.0;
        self.cleared_clips.clear();
        self.kept_events.clear();
        self.last_events.clear();
    }

    /// The active track at open. No reset: nothing was measured yet.
    pub fn set_active(&mut self, pick: Option<ActiveTrack>) {
        self.pick = pick;
    }

    pub fn active(&self) -> Option<ActiveTrack> {
        self.pick
    }

    /// A change of the active track at playhead `position`: the channels are a new set, so the
    /// meters, the latched true peak and the monitor patching start again (as RESET), and the
    /// loudness counts from here. Clip and no-signal events stay in the record.
    pub fn change_track(&mut self, pick: ActiveTrack, position: f64) {
        let kept = std::mem::take(&mut self.last_events);
        self.reset();
        self.kept_events = kept;
        self.pick = Some(pick);
        self.monitor = None;
        self.clip_times.clear();
        self.changed_at = Some(position);
    }

    /// A click on a latched channel (`Some(n)` from 1), or Shift+click (`None`). The latch and
    /// the alarm go, the timeline mark of the clip stays, and no other state moves.
    pub fn clear_clip(&mut self, channel: Option<usize>) {
        for (i, t) in self.clip_times.iter().enumerate() {
            if channel.is_none_or(|n| n == i + 1)
                && let Some(t) = t
                && !self.cleared_clips.contains(t)
            {
                self.cleared_clips.push(*t);
            }
        }
    }

    /// RESET also puts the monitor patching back to the state at open: no solo, no mute and the
    /// default routes. Returns the mix to send to the player, or `None` with no audio.
    pub fn reset_monitor(&mut self) -> Option<Monitor> {
        self.monitor = (self.channels > 0).then(|| Monitor::default_for(self.channels));
        self.monitor.clone()
    }

    /// A new file.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The view of one snapshot. `limit_dbtp` is the true-peak limit setting, `position` the
    /// playhead in seconds.
    pub fn view(&mut self, snap: &AudioSnapshot, limit_dbtp: f32, position: f64) -> AudioView {
        // The tap measures the active track only: its channels count from 1.
        let (snap, numbers) = &self.active_snapshot(snap);
        let total: u32 = snap.tracks.iter().map(|t| t.channels).sum();
        let shown = snap.channels.len() as u32;
        self.ensure(shown);
        // No audio is a normal state: the meters show a grey note, not an alarm.
        if snap.tracks.is_empty() {
            return AudioView::none();
        }
        self.clip_times = snap.channels.iter().map(|m| m.clip_pts).collect();
        let mut faults = Vec::new();
        let not_shown = snap.channels_not_shown.max(total.saturating_sub(shown));
        if not_shown > 0 {
            faults.push(Fault::new(FaultKind::MoreThan32Channels(not_shown)));
        }
        let monitor = self
            .monitor
            .clone()
            .unwrap_or_else(|| Monitor::default_for(1));
        let channels: Vec<Channel> = snap
            .channels
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let n = i as u32 + 1;
                let mut c = Channel::new(n as usize);
                c.peak_dbfs = m.bar_db;
                c.rms_dbfs = m.rms_db;
                c.hold_dbfs = m.hold_db;
                c.highest_dbfs = m.highest_db;
                c.silent = m.no_signal;
                c.clipped = m.clip();
                c.muted = monitor.mute.contains(&n);
                c.soloed = monitor.solo.contains(&n);
                // One route per channel, so the marker and the pan string cannot disagree.
                c.route = match monitor.route(n) {
                    Route::Left => Some(Side::Left),
                    Route::Right => Some(Side::Right),
                    Route::Mono => Some(Side::Mono),
                    Route::Off => None,
                };
                if let Some(t) = m.clip_pts {
                    faults.push(Fault::at(FaultKind::ChClip(n as usize), t));
                }
                c
            })
            .collect();

        let mut l = snap.loudness;
        // A track change never shows a value of the old track: each window fills again first.
        let since = self.changed_at.map(|at| position - at);
        if since.is_some_and(|s| s < 0.0) {
            self.changed_at = None;
        }
        let since = since.filter(|s| *s >= 0.0);
        if let (Some(s), Some(v)) = (since, l.as_mut()) {
            if s < MOMENTARY_WINDOW_S {
                v.momentary_lufs = f32::NEG_INFINITY;
                v.integrated_lufs = f32::NEG_INFINITY;
                v.true_peak_dbtp = f32::NEG_INFINITY;
            }
            if s < SHORT_TERM_WINDOW_S {
                v.short_term_lufs = f32::NEG_INFINITY;
            }
        }
        let value = |v: f32| (v.is_finite()).then_some(v);
        let loudness = Loudness {
            source: source_caption(snap, &monitor, numbers),
            momentary_lufs: l.and_then(|l| window_reading(l.momentary_lufs)),
            short_term_lufs: l.and_then(|l| window_reading(l.short_term_lufs)),
            integrated_lufs: l.and_then(|l| integrated_reading(l.integrated_lufs)),
            true_peak_dbtp: l.and_then(|l| value(l.true_peak_dbtp)),
            // The session knows the range and the seeks, so it fills this in.
            counted_from: None,
        };
        if let Some(tp) = l.map(|l| l.true_peak_dbtp).filter(|&tp| tp > 0.0) {
            self.true_peak_at.get_or_insert(position);
            self.true_peak_max = self.true_peak_max.max(tp);
        }
        if let Some(t) = self.true_peak_at {
            faults.push(Fault::at(FaultKind::TruePeak, t));
        }
        let mut events =
            crate::faults::merge_replays(snap.events.iter().filter_map(crate::faults::meter_event));
        self.last_events = events.clone();
        // Not merged with the new events: the same channel number is another track's channel.
        self.last_events.extend(self.kept_events.iter().cloned());
        events.extend(self.kept_events.iter().cloned());
        if let Some(t) = self.true_peak_at {
            events.push(FaultEvent {
                kind: EventKind::TruePeak,
                data: EventData {
                    channels: source_channels(snap, &monitor),
                    peak_db: Some(self.true_peak_max),
                    frames: None,
                },
                start: t,
                end: None,
            });
        }
        events.sort_by(|a, b| a.start.total_cmp(&b.start));
        // In order of first occurrence. States without a time (set from now on) go last.
        faults.sort_by(|a, b| {
            let key = |f: &Fault| f.first_time.unwrap_or(f64::INFINITY);
            key(a).total_cmp(&key(b))
        });

        let mut first = 1;
        let tracks = snap
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let _ = first;
                first += t.channels;
                UiTrack {
                    number: numbers.get(i).copied().unwrap_or(i + 1),
                    channel_count: t.channels as usize,
                    layout: t.layout.clone(),
                }
            })
            // A track with no channel count has no meters, so no bracket either.
            .filter(|t| t.channel_count > 0)
            .collect();
        AudioView {
            audio: Audio {
                channels,
                tracks,
                active_track: self.pick,
                // The session knows the file's tracks and fills the list in.
                track_choices: Vec::new(),
                true_peak_limit_dbtp: limit_dbtp,
                // The session owns the fader and fills it in.
                volume_db: 0.0,
            },
            loudness,
            faults,
            events,
            uncounted: snap
                .uncounted_events
                .iter()
                .filter(|&&(kind, ..)| kind == MeterEventKind::Clip)
                .map(|&(_, channel, n)| (EventKind::Clip, channel as usize, n))
                .collect(),
            cleared_clips: self.cleared_clips.clone(),
        }
    }
}

impl AudioState {
    /// The snapshot with the tracks of the active track only, and their numbers in the file.
    fn active_snapshot(&self, snap: &AudioSnapshot) -> (AudioSnapshot, Vec<usize>) {
        match self.pick {
            Some(ActiveTrack::Track(n)) if n >= 1 && n <= snap.tracks.len() => {
                let mut one = snap.clone();
                one.tracks = vec![snap.tracks[n - 1].clone()];
                (one, vec![n])
            }
            _ => (snap.clone(), (1..=snap.tracks.len()).collect()),
        }
    }
}

/// The channels that the loudness source covers: the whole track, or the monitor pair.
fn source_channels(snap: &AudioSnapshot, monitor: &Monitor) -> Vec<usize> {
    match snap.source {
        LoudnessSource::Pair => (1..=monitor.routes.len() as u32)
            .filter(|&c| monitor.route(c) != Route::Off)
            .map(|c| c as usize)
            .collect(),
        LoudnessSource::Track(i) => {
            let first: u32 = snap
                .tracks
                .iter()
                .take(i as usize)
                .map(|t| t.channels)
                .sum();
            let count = snap.tracks.get(i as usize).map_or(0, |t| t.channels);
            (first + 1..=first + count).map(|c| c as usize).collect()
        }
    }
}

/// Names the loudness source: the whole track, a plain pair, one channel on M, or the mix (SPEC 6.2).
fn source_caption(snap: &AudioSnapshot, monitor: &Monitor, numbers: &[usize]) -> String {
    match snap.source {
        LoudnessSource::Track(i) => {
            let name = snap.tracks.get(i as usize).map_or_else(
                || labels::layout_name("", 0),
                |t| labels::layout_name(&t.layout, t.channels as usize),
            );
            let n = numbers.get(i as usize).copied().unwrap_or(i as usize + 1);
            labels::track(n, &name)
        }
        LoudnessSource::Pair => match monitor.pair() {
            Some((l, r)) if l == r => labels::ch_mono(l as usize),
            Some((l, r)) => labels::ch_pair(l as usize, r as usize),
            None => labels::MONITOR_MIX.to_owned(),
        },
    }
}

/// The time of day in seconds since local midnight. A trait so that a test gives a fixed time.
pub trait TimeOfDay {
    fn seconds(&self) -> f64;
}

/// The system clock in local time.
pub struct SystemTimeOfDay;

impl TimeOfDay for SystemTimeOfDay {
    fn seconds(&self) -> f64 {
        local_seconds_of_day()
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn local_seconds_of_day() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as libc::time_t;
    // SAFETY: `tm` is plain data that `localtime_r` fills, and `secs` outlives the call.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return f64::from(now.as_secs() as u32 % 86_400);
        }
        tm
    };
    f64::from(tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) + f64::from(now.subsec_millis()) / 1e3
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn local_seconds_of_day() -> f64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: `SYSTEMTIME` is plain data that `GetLocalTime` fills.
    let t = unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    f64::from(t.wHour) * 3600.0
        + f64::from(t.wMinute) * 60.0
        + f64::from(t.wSecond)
        + f64::from(t.wMilliseconds) / 1e3
}

/// One clock for every time that live mode shows: the sidebar FROM and TO, the CLIP time, the
/// TRUE PEAK time and the loudness FROM. Its value is the time of day, or the timecode that the
/// source carries. Two time bases feed it, and neither may reach a panel unconverted: the player
/// position counts seconds since the first frame, and the meters stamp frames with the stream
/// time of the device, which is far from both.
pub struct LiveClock {
    day: Box<dyn TimeOfDay>,
    /// Clock seconds at the first frame.
    origin: Option<f64>,
    /// The stream times that match the first frame, each from a stream time on. The stream time
    /// stands still while a source is away and the position does not, so a return adds one.
    stream_zero: Vec<(f64, f64)>,
    /// The stream time of the last `anchor`.
    stream_seen: f64,
}

impl LiveClock {
    pub fn new(day: Box<dyn TimeOfDay>) -> Self {
        Self {
            day,
            origin: None,
            stream_zero: Vec::new(),
            stream_seen: 0.0,
        }
    }

    pub fn system() -> Self {
        Self::new(Box::new(SystemTimeOfDay))
    }

    /// Starts the clock at the first frame. `embedded` is the timecode of that frame in seconds,
    /// when the source carries one. Without it the time of day is the clock.
    pub fn start(&mut self, embedded: Option<f64>) {
        self.origin = Some(embedded.unwrap_or_else(|| self.day.seconds()));
        self.stream_zero.clear();
    }

    /// A source timecode at `since_open`: the clock follows the sender.
    pub fn follow(&mut self, timecode: f64, since_open: f64) {
        if let Some(origin) = self.origin.as_mut() {
            // A millisecond over, so a rounding step never shows the frame before.
            *origin = timecode - since_open + 0.001;
        }
    }

    pub fn stop(&mut self) {
        self.origin = None;
        self.stream_zero.clear();
    }

    pub fn is_running(&self) -> bool {
        self.origin.is_some()
    }

    /// The time of day with no first frame, as when a stream has stopped.
    pub fn time_of_day(&self) -> f64 {
        self.day.seconds()
    }

    /// A time since the first frame (the player position) on the clock.
    pub fn at_position(&self, since_open: f64) -> f64 {
        self.origin.unwrap_or(0.0) + since_open
    }

    /// Ties the stream time to the position at one instant. The first call counts, and then one
    /// where the stream runs again after it stood still: the times before that keep their place.
    pub fn anchor(&mut self, stream_now: f64, since_open: f64) {
        /// Longer than the steps of the values that this reads.
        const STOOD_STILL_S: f64 = 0.5;
        let zero = stream_now - since_open;
        let from = std::mem::replace(&mut self.stream_seen, stream_now);
        match self.stream_zero.last() {
            None => self.stream_zero.push((f64::NEG_INFINITY, zero)),
            Some((_, old)) if stream_now > from && old - zero > STOOD_STILL_S => {
                self.stream_zero.push((from, zero));
            }
            Some(_) => {}
        }
    }

    /// A stream time of the meters on the clock. Before the anchor it is returned unchanged,
    /// and a time before the first frame is held at the first frame.
    pub fn at_stream(&self, stream: f64) -> f64 {
        let zeros = self.stream_zero.iter().rev();
        match zeros.into_iter().find(|(from, _)| stream > *from) {
            Some((_, zero)) => self.at_position((stream - zero).max(0.0)),
            None => stream,
        }
    }

    /// Moves every time in a snapshot of the meters onto the clock.
    pub fn localize(&self, snap: &mut AudioSnapshot) {
        for c in &mut snap.channels {
            c.clip_pts = c.clip_pts.map(|t| self.at_stream(t));
            c.no_signal_pts = c.no_signal_pts.map(|t| self.at_stream(t));
        }
        for e in &mut snap.events {
            e.start = self.at_stream(e.start);
            e.end = e.end.map(|t| self.at_stream(t));
        }
    }
}

/// Where the meters move. `TapSession` is one; tests use a counter.
pub trait MeterSink {
    /// Advances the meters. True when a value on screen changed, or tap frames still wait for
    /// their time, so a later update has work.
    fn update(&mut self, now: f64, audio_pts: Option<f64>) -> bool;
}

/// One UI update of the meters. Only playing audio moves them: a stopped file has no signal
/// and no repaint is asked for. Returns true when the window should repaint soon: a playing
/// file whose meters are at rest with no new tap data asks for none.
pub fn step_meters(sink: &mut impl MeterSink, playing: bool, now: f64, pts: Option<f64>) -> bool {
    if !playing {
        return false;
    }
    sink.update(now, pts)
}
