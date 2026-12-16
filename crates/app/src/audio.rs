//! Meters and the mode row: the monitor mix state, the view of the meter model, and the faults
//! that the meters raise (SPEC 6 and 9). The tap itself lives in `anyplay-player`; this module
//! holds the parts that need no libmpv.

use anyplay_meters::graph::{Monitor, Route};
use anyplay_meters::model::ChannelMeter;
use anyplay_meters::parse::{
    Loudness as TapLoudness, LoudnessSource, integrated_reading, window_reading,
};
use anyplay_ui::labels;
use anyplay_ui::model::{Audio, Channel, Fault, FaultKind, Loudness, Side, Track as UiTrack};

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
    pub loudness: Option<TapLoudness>,
    pub source: LoudnessSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AudioCmd {
    SetMonitor(Monitor),
    /// RESET: peaks, clips and fault times.
    Reset,
}

/// What the view model takes from the audio.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioView {
    pub audio: Audio,
    pub loudness: Loudness,
    /// Faults of the audio, in order of first occurrence.
    pub faults: Vec<Fault>,
}

impl AudioView {
    pub fn none() -> Self {
        Self {
            audio: Audio::default(),
            loudness: Loudness::default(),
            faults: Vec::new(),
        }
    }
}

/// The monitor mix: solo and mute sets and the route of each channel (SPEC 6.3), and the one
/// fault that the meters latch until RESET.
#[derive(Debug, Default)]
pub struct AudioState {
    monitor: Option<Monitor>,
    channels: u32,
    /// Seconds of the first true peak above 0 dBTP since the last reset.
    true_peak_at: Option<f64>,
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
    }

    /// A new file.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The view of one snapshot. `limit_dbtp` is the true-peak limit setting, `position` the
    /// playhead in seconds.
    pub fn view(&mut self, snap: &AudioSnapshot, limit_dbtp: f32, position: f64) -> AudioView {
        let total: u32 = snap.tracks.iter().map(|t| t.channels).sum();
        let shown = snap.channels.len() as u32;
        self.ensure(shown);
        let mut faults = Vec::new();
        if snap.tracks.is_empty() {
            faults.push(Fault::new(FaultKind::NoAudioInFile));
            return AudioView {
                faults,
                ..AudioView::none()
            };
        }
        if snap.channels_not_shown > 0 || total > shown {
            faults.push(Fault::new(FaultKind::MoreThan32Channels));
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
                // One route per channel, so the tag and the pan string cannot disagree.
                c.route = match monitor.route(n) {
                    Route::Left => Some(Side::Left),
                    Route::Right => Some(Side::Right),
                    Route::Mono => Some(Side::Mono),
                    Route::Off => None,
                };
                if let Some(t) = m.clip_pts {
                    faults.push(Fault::at(FaultKind::ChClip(n as usize), t));
                }
                if m.no_signal {
                    let f = match m.no_signal_pts {
                        Some(t) => Fault::at(FaultKind::ChNoSignal(n as usize), t),
                        None => Fault::new(FaultKind::ChNoSignal(n as usize)),
                    };
                    faults.push(f);
                }
                c
            })
            .collect();

        let l = snap.loudness;
        let value = |v: f32| (v.is_finite()).then_some(v);
        let loudness = Loudness {
            source: source_caption(snap, &monitor),
            momentary_lufs: l.and_then(|l| window_reading(l.momentary_lufs)),
            short_term_lufs: l.and_then(|l| window_reading(l.short_term_lufs)),
            integrated_lufs: l.and_then(|l| integrated_reading(l.integrated_lufs)),
            true_peak_dbtp: l.and_then(|l| value(l.true_peak_dbtp)),
        };
        if l.is_some_and(|l| l.true_peak_dbtp > 0.0) && self.true_peak_at.is_none() {
            self.true_peak_at = Some(position);
        }
        if let Some(t) = self.true_peak_at {
            faults.push(Fault::at(FaultKind::TruePeak, t));
        }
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
                    number: i + 1,
                    channel_count: t.channels as usize,
                    layout: t.layout.clone(),
                }
            })
            .collect();
        AudioView {
            audio: Audio {
                channels,
                tracks,
                true_peak_limit_dbtp: limit_dbtp,
            },
            loudness,
            faults,
        }
    }
}

/// Names the loudness source: the whole track, a plain pair, one channel on M, or the mix (SPEC 6.2).
fn source_caption(snap: &AudioSnapshot, monitor: &Monitor) -> String {
    match snap.source {
        LoudnessSource::Track(i) => {
            let name = snap.tracks.get(i as usize).map_or_else(
                || labels::layout_name("", 0),
                |t| labels::layout_name(&t.layout, t.channels as usize),
            );
            labels::track(i as usize + 1, &name)
        }
        LoudnessSource::Pair => match monitor.pair() {
            Some((l, r)) if l == r => labels::ch_mono(l as usize),
            Some((l, r)) => labels::ch_pair(l as usize, r as usize),
            None => labels::MONITOR_MIX.to_owned(),
        },
    }
}

/// Where the meters move. `TapSession` is one; tests use a counter.
pub trait MeterSink {
    fn update(&mut self, now: f64, audio_pts: Option<f64>);
}

/// One UI update of the meters. Only playing audio moves them: a stopped file has no signal
/// and no repaint is asked for. Returns true when the window should repaint soon.
pub fn step_meters(sink: &mut impl MeterSink, playing: bool, now: f64, pts: Option<f64>) -> bool {
    if !playing {
        return false;
    }
    sink.update(now, pts);
    true
}
