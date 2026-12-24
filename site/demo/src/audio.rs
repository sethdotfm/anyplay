//! The synthetic sound as levels, with no samples: one 5.1 track with two clips and one silent
//! stretch. The meters that read it are the real ones.

use anyplay_meters::graph::{Monitor, Route};
use anyplay_meters::model::{MeterEvent, MeterEventKind, MeterModel};
use anyplay_meters::parse::{ChannelLevel, TapFrame, integrated_reading, window_reading};
use anyplay_meters::range::{Gated, RangeLoudness, Span};
use anyplay_ui::labels;
use anyplay_ui::model::{
    Audio, Channel, EventData, EventKind, FaultEvent, GraphSeries, Loudness, Side, SourceLoudness,
    Track,
};
use std::collections::VecDeque;
use std::f64::consts::TAU;

pub const CHANNELS: usize = 6;
/// Seconds of one tap frame: 1024 samples at 48 kHz.
const TAP_S: f64 = 1024.0 / 48_000.0;
/// CH 2 clips here, in seconds.
pub const CLIPS: [(f64, f64); 2] = [(6.0, 6.2), (43.4, 43.52)];
/// CH 5 has no signal here, in seconds.
pub const SILENCE: (f64, f64) = (12.0, 21.0);
/// Peak above RMS of the synthetic sound, in dB.
const CREST_DB: f32 = 11.0;
/// True peak above the sample peak, in dB.
const OVERSHOOT_DB: f32 = 0.3;
/// Mean peak in dBFS and movement of L, R, C, LFE, Ls and Rs.
const MIX: [(f32, f32); CHANNELS] = [
    (-14.0, 1.0),
    (-14.5, 1.0),
    (-12.5, 1.6),
    (-24.0, 0.5),
    (-24.0, 0.8),
    (-24.5, 0.8),
];

fn within(t: f64, (from, to): (f64, f64)) -> bool {
    (from..to).contains(&t)
}

/// Sample peak in dBFS of a channel, counted from 0.
fn peak_db(channel: usize, t: f64) -> f32 {
    if channel == 1 && CLIPS.iter().any(|c| within(t, *c)) {
        return 0.0;
    }
    if channel == 4 && within(t, SILENCE) {
        return f32::NEG_INFINITY;
    }
    let (mean, depth) = MIX[channel];
    let t = t + channel as f64 * 0.37;
    let wave = |hz: f64, db: f64| (TAU * hz * t).sin() * db;
    let movement = wave(0.11, 2.0) + wave(0.53, 1.8) + wave(1.7, 1.5) + wave(4.3, 1.2);
    mean + depth * movement as f32
}

fn levels(t: f64) -> [ChannelLevel; CHANNELS] {
    std::array::from_fn(|c| {
        let peak = peak_db(c, t);
        ChannelLevel {
            peak_db: peak,
            rms_db: peak - CREST_DB,
            ..ChannelLevel::SILENT
        }
    })
}

fn lufs(power: f64) -> f32 {
    if power > 0.0 {
        (10.0 * power.log10() - 0.691) as f32
    } else {
        f32::NEG_INFINITY
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0), |(s, n), v| (s + v, n + 1));
    if n == 0 { 0.0 } else { sum / f64::from(n) }
}

/// The windows and the gate of EBU R 128 over channel powers, with no K weighting.
#[derive(Clone, Debug, Default)]
struct LoudnessMeter {
    /// (seconds, power) of the last 3 s.
    window: VecDeque<(f64, f64)>,
    /// Power of each 400 ms block, one block each 100 ms.
    blocks: Vec<f64>,
    short_terms: Vec<f32>,
    since_block: f64,
    counted: f64,
    true_peak: Option<f32>,
}

impl LoudnessMeter {
    fn push(&mut self, t: f64, levels: &[ChannelLevel; CHANNELS]) {
        // BS.1770 weights: the surrounds count more and the LFE does not count.
        const WEIGHTS: [f64; CHANNELS] = [1.0, 1.0, 1.0, 0.0, 1.41, 1.41];
        let power = levels
            .iter()
            .zip(WEIGHTS)
            .map(|(l, w)| w * 10f64.powf(f64::from(l.rms_db) / 10.0))
            .sum();
        self.window.push_back((t, power));
        while self.window.front().is_some_and(|(at, _)| *at <= t - 3.0) {
            self.window.pop_front();
        }
        for l in levels.iter().filter(|l| l.peak_db.is_finite()) {
            let tp = l.peak_db + OVERSHOOT_DB;
            self.true_peak = Some(self.true_peak.map_or(tp, |m| m.max(tp)));
        }
        self.counted += TAP_S;
        self.since_block += TAP_S;
        if self.since_block >= 0.1 && self.counted >= 0.4 {
            self.since_block = 0.0;
            self.blocks.push(self.power(0.4));
            if self.counted >= 3.0 {
                self.short_terms.push(lufs(self.power(3.0)));
            }
        }
    }

    /// Mean power of the last `seconds`.
    fn power(&self, seconds: f64) -> f64 {
        let now = self.window.back().map_or(0.0, |(t, _)| *t);
        let recent = |(t, _): &&(f64, f64)| *t > now - seconds;
        mean(self.window.iter().rev().take_while(recent).map(|(_, p)| *p))
    }

    fn momentary(&self) -> f32 {
        if self.counted < 0.4 {
            return f32::NEG_INFINITY;
        }
        lufs(self.power(0.4))
    }

    fn short_term(&self) -> f32 {
        if self.counted < 3.0 {
            return f32::NEG_INFINITY;
        }
        lufs(self.power(3.0))
    }

    fn integrated(&self) -> f32 {
        let loud = |gate: f32| self.blocks.iter().copied().filter(move |p| lufs(*p) > gate);
        let relative = lufs(mean(loud(-70.0))) - 10.0;
        lufs(mean(loud(relative.max(-70.0))))
    }

    /// Loudness range: from the 10th to the 95th percent of the short-term values.
    fn range(&self) -> Option<f32> {
        let mut v = self.short_terms.clone();
        v.sort_by(f32::total_cmp);
        let at = |share: f32| v.get(((v.len().checked_sub(1)?) as f32 * share) as usize);
        Some(at(0.95)? - at(0.10)?)
    }
}

/// What a read of the whole file, or of IN to OUT, gives.
#[derive(Clone, Debug)]
pub struct Scan {
    pub peaks: Vec<GraphSeries>,
    pub momentary: GraphSeries,
    pub channel_peaks: Vec<(usize, f32, bool)>,
    pub source: SourceLoudness,
    pub events: Vec<FaultEvent>,
}

/// Seconds between two points of the analyze graphs.
const GRAPH_STEP_S: f64 = 0.1;

pub fn scan(from: f64, to: f64) -> Scan {
    let points = ((to - from) / GRAPH_STEP_S).ceil().max(1.0) as usize;
    let mut peaks = vec![vec![f32::NEG_INFINITY; points]; CHANNELS];
    let mut momentary = vec![f32::NAN; points];
    let mut meter = LoudnessMeter::default();
    let mut model = MeterModel::new(CHANNELS);
    for n in 0.. {
        let t = from + n as f64 * TAP_S;
        if t >= to {
            break;
        }
        let levels = levels(t);
        meter.push(t, &levels);
        model.push_frame(TapFrame::from_levels(n, t, &levels));
        model.update(t, t);
        let i = (((t - from) / GRAPH_STEP_S) as usize).min(points - 1);
        for (series, l) in peaks.iter_mut().zip(&levels) {
            series[i] = series[i].max(l.peak_db);
        }
        if meter.momentary().is_finite() {
            momentary[i] = meter.momentary();
        }
    }
    let series = |name: String, values| GraphSeries {
        name,
        start_s: from,
        step_s: GRAPH_STEP_S,
        values,
    };
    let highest = |v: &[f32]| v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Scan {
        channel_peaks: peaks
            .iter()
            .enumerate()
            .map(|(i, v)| (i + 1, highest(v), highest(v).is_finite()))
            .collect(),
        peaks: peaks
            .into_iter()
            .enumerate()
            .map(|(i, v)| series(labels::ch(i + 1), v))
            .collect(),
        momentary: series(source_name(), momentary),
        source: SourceLoudness {
            source: source_name(),
            integrated_lufs: integrated_reading(meter.integrated()),
            loudness_range_lu: meter.range(),
            true_peak_dbtp: meter.true_peak,
        },
        events: clip_events(&model.events()),
    }
}

/// The meter shows a silent channel itself. As in the app, only clips are events.
fn clip_events(events: &[MeterEvent]) -> Vec<FaultEvent> {
    events
        .iter()
        .filter(|e| e.kind == MeterEventKind::Clip)
        .map(|e| FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![e.channel as usize],
                peak_db: Some(e.peak_db),
                frames: Some(e.frames),
            },
            start: e.start,
            end: e.end,
        })
        .collect()
}

/// The same fault on the same channels. An open range has no known extent, so only its start counts.
pub fn same_stretch(a: &FaultEvent, b: &FaultEvent) -> bool {
    let holds = |x: &FaultEvent, t: f64| x.start <= t && x.end.is_some_and(|end| t < end);
    a.kind == b.kind
        && a.data.channels == b.data.channels
        && (a.start == b.start || holds(a, b.start) || holds(b, a.start))
}

/// `TRACK 1 | 5.1`: the loudness reads the whole track.
pub fn source_name() -> String {
    labels::track(1, &labels::layout_name("5.1", CHANNELS))
}

/// The live meters and the listening controls.
pub struct Meters {
    pub model: MeterModel,
    pub monitor: Monitor,
    pub volume_db: f32,
    loudness: LoudnessMeter,
    range: RangeLoudness,
    shown: Gated,
    /// Index of the next tap frame, from the start of the file.
    next: u64,
    /// First time and highest value of a true peak above 0 dBTP.
    true_peak: Option<(f64, f32)>,
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            model: MeterModel::new(CHANNELS),
            monitor: Monitor::default_for(CHANNELS as u32),
            volume_db: 0.0,
            loudness: LoudnessMeter::default(),
            range: RangeLoudness::default(),
            shown: Gated::NONE,
            next: 0,
            true_peak: None,
        }
    }
}

impl Meters {
    /// A seek: the levels and the loudness count from the new place.
    pub fn seek(&mut self, position: f64) {
        self.model.seek();
        self.loudness = LoudnessMeter::default();
        self.next = (position / TAP_S).ceil() as u64;
    }

    /// Applies the sound up to `position`. With `on` false the play has no sound, so the bars fall.
    pub fn play(&mut self, now: f64, position: f64, on: bool) {
        let end = (position / TAP_S) as u64;
        if !on {
            self.next = end + 1;
        }
        while self.next <= end {
            let t = self.next as f64 * TAP_S;
            let levels = levels(t);
            self.model
                .push_frame(TapFrame::from_levels(self.next, t, &levels));
            self.loudness.push(t, &levels);
            let peak = levels[1].peak_db + OVERSHOOT_DB;
            if peak > 0.0 {
                let (at, max) = self.true_peak.unwrap_or((t, peak));
                self.true_peak = Some((at.min(t), max.max(peak)));
            }
            self.next += 1;
        }
        self.model.update(now, position);
    }

    /// Call on each frame: IN and OUT limit INTEGRATED and TRUE PEAK.
    pub fn limit(&mut self, span: Option<(f64, f64)>, position: f64) {
        let span = span.map(|(start, end)| Span { start, end });
        if self.range.step(span, position).restart_graph {
            self.loudness = LoudnessMeter::default();
        }
        self.shown = self.range.gate(Gated {
            integrated_lufs: integrated_reading(self.loudness.integrated()),
            true_peak_dbtp: self.loudness.true_peak,
        });
    }

    pub fn reset(&mut self) {
        self.model.reset();
        self.monitor = Monitor::default_for(CHANNELS as u32);
        self.true_peak = None;
    }

    pub fn clear_clip(&mut self, channel: Option<usize>) {
        self.model.clear_clip(channel.map(|n| n as u32));
    }

    pub fn toggle_solo(&mut self, n: usize) {
        let solo = &mut self.monitor.solo;
        if !solo.remove(&(n as u32)) {
            solo.insert(n as u32);
        }
    }

    pub fn toggle_mute(&mut self, n: usize) {
        let mute = &mut self.monitor.mute;
        if !mute.remove(&(n as u32)) {
            mute.insert(n as u32);
        }
    }

    pub fn events(&self) -> Vec<FaultEvent> {
        let peak = self.true_peak.map(|(at, max)| FaultEvent {
            kind: EventKind::TruePeak,
            data: EventData {
                channels: (1..=CHANNELS).collect(),
                peak_db: Some(max),
                frames: None,
            },
            start: at,
            end: None,
        });
        // A second pass over a clip is the same clip.
        let mut out: Vec<FaultEvent> = Vec::new();
        for e in clip_events(&self.model.events()) {
            match out.iter_mut().find(|o| same_stretch(o, &e)) {
                Some(o) => {
                    o.end = o.end.zip(e.end).map(|(a, b)| a.max(b));
                    o.data.frames = o.data.frames.max(e.data.frames);
                }
                None => out.push(e),
            }
        }
        out.extend(peak);
        out
    }

    pub fn audio(&self) -> Audio {
        let channels = (1..=CHANNELS)
            .filter_map(|n| Some((n, self.model.channel(n - 1)?)))
            .map(|(n, m)| {
                let id = n as u32;
                Channel {
                    peak_dbfs: m.bar_db,
                    rms_dbfs: m.rms_db,
                    hold_dbfs: m.hold_db,
                    highest_dbfs: m.highest_db,
                    silent: m.no_signal,
                    clipped: m.clip(),
                    muted: self.monitor.mute.contains(&id),
                    soloed: self.monitor.solo.contains(&id),
                    route: match self.monitor.route(id) {
                        Route::Left => Some(Side::Left),
                        Route::Right => Some(Side::Right),
                        Route::Mono => Some(Side::Mono),
                        Route::Off => None,
                    },
                    ..Channel::new(n)
                }
            })
            .collect();
        Audio {
            channels,
            tracks: vec![Track {
                number: 1,
                channel_count: CHANNELS,
                layout: "5.1".into(),
            }],
            active_track: Some(anyplay_ui::model::ActiveTrack::Track(1)),
            volume_db: self.volume_db,
            ..Audio::default()
        }
    }

    pub fn loudness(&self) -> Loudness {
        Loudness {
            source: source_name(),
            momentary_lufs: window_reading(self.loudness.momentary()),
            short_term_lufs: window_reading(self.loudness.short_term()),
            integrated_lufs: self.shown.integrated_lufs,
            true_peak_dbtp: self.shown.true_peak_dbtp,
            counted_from: self.range.from(),
        }
    }
}
