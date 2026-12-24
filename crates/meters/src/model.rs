//! What the meters draw. Frames come from the tap ahead of the sound, so they wait in a queue until
//! mpv's audio position reaches their pts. Time is always an argument: `now` is seconds on a
//! monotonic clock, and `audio_pts` is the audio position in the stream's pts seconds.

use crate::parse::TapFrame;
use std::collections::VecDeque;

/// Bar fall rate after the signal drops.
pub const FALL_DB_PER_S: f32 = 20.0;
pub const HOLD_S: f64 = 2.0;
pub const RMS_WINDOW_S: f64 = 0.3;
/// A sample peak below this is silence for the NO SIGNAL rule.
pub const NO_SIGNAL_DB: f32 = -90.0;
pub const NO_SIGNAL_S: f64 = 2.0;
/// A sample peak at or above this is a clip.
pub const CLIP_DB: f32 = -0.1;
/// The scale runs from 0 to this value. Below it the bar is empty.
pub const SCALE_FLOOR_DB: f32 = -60.0;

/// How the bar moves. It shapes the bar only: hold, clip and the recorded peaks stay sample-true.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ballistics {
    /// Instant rise, `FALL_DB_PER_S` fall.
    #[default]
    DigitalPeak,
    /// IEC 60268-17: 99% of a steady level in 300 ms, and the same time to return.
    Vu,
    /// IEC 60268-10 Type I (DIN 45406): 10 ms integration, 20 dB fall in 1.5 s.
    PpmTypeI,
    /// IEC 60268-10 Type IIb (BBC, EBU): 10 ms integration, 24 dB fall in 2.8 s.
    PpmTypeII,
}

/// A burst of this length reads `PPM_BURST_DROP_DB` below a steady tone (the IEC definition of
/// integration time).
const PPM_INTEGRATION_S: f64 = 0.010;
const PPM_BURST_DROP_DB: f64 = 2.0;
const VU_REACH: f64 = 0.99;
const VU_REACH_S: f64 = 0.300;

fn amplitude(db: f32) -> f64 {
    10f64.powf(f64::from(db) / 20.0)
}

fn to_db(a: f64) -> f32 {
    if a > 0.0 {
        (20.0 * a.log10()) as f32
    } else {
        f32::NEG_INFINITY
    }
}

impl Ballistics {
    pub const ALL: [Ballistics; 4] = [
        Ballistics::DigitalPeak,
        Ballistics::Vu,
        Ballistics::PpmTypeI,
        Ballistics::PpmTypeII,
    ];

    /// The bar level in dBFS after `dt` seconds, from `prev_db`, while the input peak is
    /// `peak_db` (negative infinity for silence). Exact for any step size, so frame length and
    /// UI rate do not change the result.
    pub fn step(self, prev_db: f32, peak_db: f32, dt: f64) -> f32 {
        let dt = dt.max(0.0);
        match self {
            Ballistics::DigitalPeak => peak_db.max(prev_db - FALL_DB_PER_S * dt as f32),
            Ballistics::Vu => {
                // First order in amplitude: it reaches `VU_REACH` of a step in `VU_REACH_S`.
                let tau = VU_REACH_S / (1.0 / (1.0 - VU_REACH)).ln();
                let (a, x) = (amplitude(prev_db), amplitude(peak_db));
                to_db(a + (x - a) * (1.0 - (-dt / tau).exp()))
            }
            Ballistics::PpmTypeI => ppm(prev_db, peak_db, dt, 20.0 / 1.5),
            Ballistics::PpmTypeII => ppm(prev_db, peak_db, dt, 24.0 / 2.8),
        }
    }
}

/// Quasi peak: a fast first-order rise in amplitude and a straight fall in dB.
fn ppm(prev_db: f32, peak_db: f32, dt: f64, fall_db_per_s: f64) -> f32 {
    if peak_db > prev_db {
        let reading = 1.0 - amplitude(-(PPM_BURST_DROP_DB as f32));
        let tau = PPM_INTEGRATION_S / (1.0 / reading).ln();
        let (a, x) = (amplitude(prev_db), amplitude(peak_db));
        to_db(a + (x - a) * (1.0 - (-dt / tau).exp()))
    } else {
        peak_db.max((f64::from(prev_db) - fall_db_per_s * dt) as f32)
    }
}

/// Frames that wait for the audio position. A stalled audio clock drops the oldest.
const MAX_QUEUE: usize = 2048;
/// One frame covers about 21 ms, so a larger gap in pts is lost frames or a restart, not silence
/// that the operator heard.
const MAX_FRAME_S: f64 = 0.1;

/// Position of a level on the bar, from 0.0 (empty, at or below -60 dBFS) to 1.0 (0 dBFS).
pub fn db_to_bar_fraction(db: f32) -> f32 {
    if db.is_nan() {
        return 0.0;
    }
    ((db - SCALE_FLOOR_DB) / -SCALE_FLOOR_DB).clamp(0.0, 1.0)
}

/// Fault events kept for one model. A file that clips all the time would otherwise fill memory.
pub const MAX_EVENTS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterEventKind {
    Clip,
    NoSignal,
}

/// One fault of one channel over a stretch of frames. Frames that follow each other join into
/// one range, so a long clip is one event and not one for each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterEvent {
    pub kind: MeterEventKind,
    /// Channel from 1.
    pub channel: u32,
    /// Pts of the first frame. For NO SIGNAL, where the silence began, not where it passed 2 s.
    pub start: f64,
    /// Pts where the level came back. `None` while the fault is still active.
    pub end: Option<f64>,
    /// Highest sample peak in the range in dBFS. Negative infinity for NO SIGNAL.
    pub peak_db: f32,
    /// Frames in the range. Zero for NO SIGNAL, which counts time and not frames.
    pub frames: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelMeter {
    /// The bar, as the ballistics shape it. The default rises at once and falls at `FALL_DB_PER_S`.
    pub bar_db: f32,
    /// RMS over the last 300 ms of applied frames. Never above the bar.
    pub rms_db: f32,
    /// Peak hold mark. Stays 2 s after its last rise, then follows the bar.
    pub hold_db: f32,
    /// Highest sample peak since the last reset.
    pub highest_db: f32,
    pub no_signal: bool,
    /// Pts of the first clip since the last reset.
    pub clip_pts: Option<f64>,
    /// Pts where the first silent run since the last reset began, once it passed 2 s.
    pub no_signal_pts: Option<f64>,
}

impl ChannelMeter {
    const EMPTY: ChannelMeter = ChannelMeter {
        bar_db: f32::NEG_INFINITY,
        rms_db: f32::NEG_INFINITY,
        hold_db: f32::NEG_INFINITY,
        highest_db: f32::NEG_INFINITY,
        no_signal: false,
        clip_pts: None,
        no_signal_pts: None,
    };

    pub fn clip(&self) -> bool {
        self.clip_pts.is_some()
    }
}

#[derive(Debug)]
struct Channel {
    meter: ChannelMeter,
    /// The digital peak bar. Hold follows it, so ballistics do not change the hold.
    peak_bar_db: f32,
    hold_set_at: f64,
    /// (pts, mean square) of recent frames.
    window: VecDeque<(f64, f32)>,
    /// Seconds of consecutive silent frames, from frame pts.
    silent_s: f64,
    silent_start_pts: Option<f64>,
    closed: Vec<MeterEvent>,
    /// Closed events that the cap did not keep, as (clips, silences).
    uncounted: (u64, u64),
    open_clip: Option<MeterEvent>,
    open_silence: Option<MeterEvent>,
    /// Frame counter and pts of the last applied frame, for joining and for closing at a seek.
    last_frame: Option<(u64, f64)>,
}

impl Channel {
    fn new() -> Self {
        Channel {
            meter: ChannelMeter::EMPTY,
            peak_bar_db: f32::NEG_INFINITY,
            hold_set_at: f64::NEG_INFINITY,
            window: VecDeque::with_capacity(64),
            silent_s: 0.0,
            silent_start_pts: None,
            closed: Vec::new(),
            uncounted: (0, 0),
            open_clip: None,
            open_silence: None,
            last_frame: None,
        }
    }

    /// Ends both open ranges at `end`.
    fn close_all(&mut self, end: f64) {
        let (clip, silence) = (self.open_clip.take(), self.open_silence.take());
        close(&mut self.closed, &mut self.uncounted, clip, end);
        close(&mut self.closed, &mut self.uncounted, silence, end);
    }
}

#[derive(Debug)]
pub struct MeterModel {
    channels: Vec<Channel>,
    queue: VecDeque<TapFrame>,
    last_now: Option<f64>,
    /// Pts of the previous applied frame, for frame durations. `None` after a seek.
    last_pts: Option<f64>,
    ballistics: Ballistics,
    /// Seconds of frames applied in the current update.
    frame_s: f64,
}

impl MeterModel {
    pub fn new(channel_count: usize) -> Self {
        MeterModel {
            channels: (0..channel_count).map(|_| Channel::new()).collect(),
            queue: VecDeque::with_capacity(256),
            last_now: None,
            last_pts: None,
            ballistics: Ballistics::default(),
            frame_s: 0.0,
        }
    }

    /// Takes effect at once. The bars keep their level and move by the new rules.
    pub fn set_ballistics(&mut self, ballistics: Ballistics) {
        self.ballistics = ballistics;
    }

    pub fn ballistics(&self) -> Ballistics {
        self.ballistics
    }

    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    pub fn channel(&self, index: usize) -> Option<&ChannelMeter> {
        self.channels.get(index).map(|c| &c.meter)
    }

    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Queues a frame from the `astats` stage. Loudness frames do not belong here.
    pub fn push_frame(&mut self, frame: TapFrame) {
        if self.queue.len() >= MAX_QUEUE {
            self.queue.pop_front();
        }
        self.queue.push_back(frame);
    }

    /// Moves the model to `now`: the bars fall, every queued frame up to `audio_pts` is applied in
    /// order, and held marks expire. Call it on each UI update.
    pub fn update(&mut self, now: f64, audio_pts: f64) {
        let dt = self.last_now.map_or(0.0, |l| (now - l).max(0.0));
        self.last_now = Some(now);
        let fall = FALL_DB_PER_S * dt as f32;
        for c in &mut self.channels {
            c.peak_bar_db -= fall;
        }

        self.frame_s = 0.0;
        while self.queue.front().is_some_and(|f| f.pts_time <= audio_pts) {
            let Some(frame) = self.queue.pop_front() else {
                break;
            };
            self.apply(&frame, now);
        }

        // Frames carry their own time. Only the time that no frame covered lets the bar fall.
        let idle = (dt - self.frame_s).max(0.0);
        for c in &mut self.channels {
            c.meter.bar_db = match self.ballistics {
                Ballistics::DigitalPeak => c.peak_bar_db,
                b => b.step(c.meter.bar_db, f32::NEG_INFINITY, idle),
            };
            if now - c.hold_set_at >= HOLD_S {
                c.meter.hold_db = c.peak_bar_db;
            }
            c.meter.rms_db = rms_db(&c.window).min(c.meter.bar_db);
        }
    }

    fn apply(&mut self, frame: &TapFrame, now: f64) {
        let pts = frame.pts_time;
        let dur = self
            .last_pts
            .map_or(0.0, |p| (pts - p).clamp(0.0, MAX_FRAME_S));
        self.last_pts = Some(pts);
        self.frame_s += dur;
        let ballistics = self.ballistics;

        for (i, (c, level)) in self.channels.iter_mut().zip(frame.channels()).enumerate() {
            let peak = level.peak_db;
            let m = &mut c.meter;
            c.peak_bar_db = c.peak_bar_db.max(peak);
            if ballistics != Ballistics::DigitalPeak {
                m.bar_db = ballistics.step(m.bar_db, peak, dur);
            }
            if peak >= m.hold_db {
                m.hold_db = peak;
                c.hold_set_at = now;
            }
            m.highest_db = m.highest_db.max(peak);
            if m.clip_pts.is_none() && peak >= CLIP_DB {
                m.clip_pts = Some(pts);
            }
            let joins = c.last_frame.is_some_and(|(n, _)| frame.frame == n + 1);
            // A gap in the frame counter means lost frames: an open clip then ends where its last
            // frame ended. The gap in pts covers the lost frames too, so it is divided.
            let clip_end = match c.last_frame {
                Some((n, p)) if frame.frame > n + 1 => {
                    p + (pts - p).max(0.0) / (frame.frame - n) as f64
                }
                Some((_, p)) if !joins => p + dur,
                _ => pts,
            };
            if peak >= CLIP_DB {
                match c.open_clip.as_mut() {
                    Some(e) if joins => {
                        e.frames += 1;
                        e.peak_db = e.peak_db.max(peak);
                    }
                    _ => {
                        let old = c.open_clip.take();
                        close(&mut c.closed, &mut c.uncounted, old, clip_end);
                        c.open_clip = Some(MeterEvent {
                            kind: MeterEventKind::Clip,
                            channel: i as u32 + 1,
                            start: pts,
                            end: None,
                            peak_db: peak,
                            frames: 1,
                        });
                    }
                }
            } else {
                let old = c.open_clip.take();
                close(&mut c.closed, &mut c.uncounted, old, clip_end);
            }

            if peak < NO_SIGNAL_DB {
                let start = *c.silent_start_pts.get_or_insert(pts);
                c.silent_s += dur;
                if c.silent_s >= NO_SIGNAL_S {
                    m.no_signal = true;
                    m.no_signal_pts.get_or_insert(start);
                    c.open_silence.get_or_insert(MeterEvent {
                        kind: MeterEventKind::NoSignal,
                        channel: i as u32 + 1,
                        start,
                        end: None,
                        peak_db: f32::NEG_INFINITY,
                        frames: 0,
                    });
                }
            } else {
                c.silent_s = 0.0;
                c.silent_start_pts = None;
                m.no_signal = false;
                let old = c.open_silence.take();
                close(&mut c.closed, &mut c.uncounted, old, pts);
            }
            c.last_frame = Some((frame.frame, pts));

            let power = if level.rms_db.is_finite() {
                10f32.powf(level.rms_db / 10.0)
            } else {
                0.0
            };
            c.window.push_back((pts, power));
            while c
                .window
                .front()
                .is_some_and(|&(p, _)| p <= pts - RMS_WINDOW_S)
            {
                c.window.pop_front();
            }
        }
    }

    /// Applies every queued frame now, for frames whose time does not come any more.
    pub fn apply_queue(&mut self) {
        let now = self.last_now.unwrap_or(0.0);
        self.update(now, f64::INFINITY);
    }

    /// Drops queued frames, because they belong to the old position. Held states stay. The
    /// pts jump does not count as silence.
    pub fn seek(&mut self) {
        self.queue.clear();
        self.last_pts = None;
        for c in &mut self.channels {
            c.window.clear();
            // The old position says nothing about the new one, so a range cannot go on across it.
            if let Some((_, p)) = c.last_frame.take() {
                c.close_all(p);
            }
        }
    }

    /// Empties the bars and the hold marks: a stopped file moved, and nothing makes them fall.
    pub fn clear_bars(&mut self) {
        for c in &mut self.channels {
            c.peak_bar_db = f32::NEG_INFINITY;
            c.meter.bar_db = f32::NEG_INFINITY;
            c.meter.rms_db = f32::NEG_INFINITY;
            c.meter.hold_db = f32::NEG_INFINITY;
        }
    }

    /// Every fault range since the last reset, earliest start first. Ranges that are still
    /// active have no end.
    pub fn events(&self) -> Vec<MeterEvent> {
        let mut out: Vec<MeterEvent> = self
            .channels
            .iter()
            .flat_map(|c| {
                c.closed
                    .iter()
                    .chain(c.open_clip.iter())
                    .chain(c.open_silence.iter())
                    .copied()
            })
            .collect();
        out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.channel.cmp(&b.channel)));
        out
    }

    /// Closed events that the `MAX_EVENTS` cap did not keep, as (kind, channel from 1, count), so a
    /// count of occurrences keeps counting past the cap.
    pub fn uncounted_events(&self) -> Vec<(MeterEventKind, u32, u64)> {
        let mut out = Vec::new();
        for (i, c) in self.channels.iter().enumerate() {
            let channel = i as u32 + 1;
            if c.uncounted.0 > 0 {
                out.push((MeterEventKind::Clip, channel, c.uncounted.0));
            }
            if c.uncounted.1 > 0 {
                out.push((MeterEventKind::NoSignal, channel, c.uncounted.1));
            }
        }
        out
    }

    /// Clears the clip latch, and the clip events, of one channel from 1, or of every channel for
    /// `None`. A clip that still goes on latches again with the next frame.
    pub fn clear_clip(&mut self, channel: Option<u32>) {
        for (i, c) in self.channels.iter_mut().enumerate() {
            if channel.is_some_and(|n| n as usize != i + 1) {
                continue;
            }
            c.meter.clip_pts = None;
            c.closed.retain(|e| e.kind != MeterEventKind::Clip);
            c.uncounted.0 = 0;
            c.open_clip = None;
        }
    }

    /// RESET: clears highest peaks, clips and fault times. Bars and holds keep following the
    /// signal.
    pub fn reset(&mut self) {
        for c in &mut self.channels {
            c.meter.highest_db = f32::NEG_INFINITY;
            c.meter.clip_pts = None;
            c.meter.no_signal_pts = None;
            c.meter.no_signal = false;
            c.silent_s = 0.0;
            c.silent_start_pts = None;
            c.closed.clear();
            c.uncounted = (0, 0);
            c.open_clip = None;
            c.open_silence = None;
        }
    }
}

/// A free function so a caller can hold `&mut c.meter` while it closes a range.
fn close(
    closed: &mut Vec<MeterEvent>,
    uncounted: &mut (u64, u64),
    open: Option<MeterEvent>,
    end: f64,
) {
    if let Some(mut e) = open {
        e.end = Some(end);
        if closed.len() < MAX_EVENTS {
            closed.push(e);
        } else if e.kind == MeterEventKind::Clip {
            uncounted.0 += 1;
        } else {
            uncounted.1 += 1;
        }
    }
}

fn rms_db(window: &VecDeque<(f64, f32)>) -> f32 {
    if window.is_empty() {
        return f32::NEG_INFINITY;
    }
    let mean = window.iter().map(|&(_, p)| p).sum::<f32>() / window.len() as f32;
    if mean > 0.0 {
        10.0 * mean.log10()
    } else {
        f32::NEG_INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{ChannelLevel, TapParser};

    const FRAME_S: f64 = 1024.0 / 48000.0;

    fn level(peak: f32, rms: f32) -> ChannelLevel {
        ChannelLevel {
            peak_db: peak,
            rms_db: rms,
            flat_factor: 0.0,
            peak_count: 0.0,
        }
    }

    fn frame(n: u64, levels: &[ChannelLevel]) -> TapFrame {
        TapFrame::from_levels(n, n as f64 * FRAME_S, levels)
    }

    /// Pushes `count` identical frames from frame number `from`.
    fn push(m: &mut MeterModel, from: u64, count: u64, levels: &[ChannelLevel]) {
        for n in from..from + count {
            m.push_frame(frame(n, levels));
        }
    }

    fn silent() -> ChannelLevel {
        level(f32::NEG_INFINITY, f32::NEG_INFINITY)
    }

    #[test]
    fn events_past_the_cap_are_still_counted() {
        let mut m = MeterModel::new(1);
        let runs = MAX_EVENTS as u64 + 5;
        for k in 0..runs {
            m.push_frame(frame(2 * k, &[level(0.0, -3.0)]));
            m.push_frame(frame(2 * k + 1, &[level(-20.0, -23.0)]));
            // The queue holds about a second of frames, so apply them as they come.
            m.update(k as f64, f64::MAX);
        }
        assert_eq!(m.events().len(), MAX_EVENTS);
        assert_eq!(m.uncounted_events(), vec![(MeterEventKind::Clip, 1, 5)]);
        m.reset();
        assert!(m.uncounted_events().is_empty());
    }

    #[test]
    fn model_sine_levels() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 40, &[level(-20.0, -23.01)]);
        m.update(1.0, 1.0);
        let c = m.channel(0).unwrap();
        assert!((c.bar_db + 20.0).abs() < 0.1, "{}", c.bar_db);
        assert!((c.rms_db + 23.0).abs() < 0.1, "{}", c.rms_db);
        assert!((c.highest_db + 20.0).abs() < 0.1);
        assert!(!c.clip() && !c.no_signal);
    }

    #[test]
    fn model_rms_window_is_300ms() {
        let mut m = MeterModel::new(1);
        // 0.5 s of loud frames, then 0.3 s of silence fills the window with silence.
        push(&mut m, 0, 24, &[level(-6.0, -9.0)]);
        push(&mut m, 24, 16, &[silent()]);
        m.update(1.0, 10.0);
        assert_eq!(m.channel(0).unwrap().rms_db, f32::NEG_INFINITY);
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 14, &[level(-6.0, -9.0)]);
        push(&mut m, 14, 7, &[silent()]);
        m.update(1.0, 10.0);
        // The window holds 15 frames, 8 of them loud: -9 dB + 10 log10(8/15) = -11.7.
        let rms = m.channel(0).unwrap().rms_db;
        assert!((rms + 11.7).abs() < 0.1, "{rms}");
    }

    #[test]
    fn model_peak_fall_rate() {
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[level(-10.0, -13.0)]));
        m.update(10.0, 1.0);
        assert_eq!(m.channel(0).unwrap().bar_db, -10.0);
        m.update(10.5, 1.0);
        assert!((m.channel(0).unwrap().bar_db + 20.0).abs() < 1e-3);
        m.update(11.0, 1.0);
        assert!((m.channel(0).unwrap().bar_db + 30.0).abs() < 1e-3);
        // A louder frame lifts the bar at once.
        m.push_frame(frame(1, &[level(-12.0, -15.0)]));
        m.update(11.0, 1.0);
        assert!((m.channel(0).unwrap().bar_db + 12.0).abs() < 1e-3);
        // A clock that steps back does not raise the bar.
        m.update(5.0, 1.0);
        assert!((m.channel(0).unwrap().bar_db + 12.0).abs() < 1e-3);
    }

    /// Runs `step` for `total` seconds in `n` equal steps.
    fn run(b: Ballistics, from: f32, input: f32, total: f64, n: u32) -> f32 {
        (0..n).fold(from, |bar, _| b.step(bar, input, total / f64::from(n)))
    }
    const SILENCE: f32 = f32::NEG_INFINITY;

    #[test]
    fn digital_peak_rises_instantly_and_falls_20_db_per_s() {
        let b = Ballistics::DigitalPeak;
        assert_eq!(b.step(-60.0, -10.0, 0.001), -10.0);
        assert_eq!(b.step(SILENCE, 0.0, 0.0), 0.0);
        assert!((b.step(0.0, SILENCE, 1.0) + 20.0).abs() < 1e-4);
        assert!((run(b, 0.0, SILENCE, 2.5, 250) + 50.0).abs() < 1e-3);
        // A peak above the falling bar holds the bar at the peak.
        assert!((b.step(0.0, -5.0, 0.1) + 2.0).abs() < 1e-4);
    }

    #[test]
    fn vu_reaches_99_percent_in_300_ms() {
        let amp = |db: f32| 10f64.powf(f64::from(db) / 20.0);
        for n in [3, 30, 300] {
            let at_300 = amp(run(Ballistics::Vu, SILENCE, 0.0, 0.300, n));
            assert!((at_300 - 0.99).abs() < 1e-4, "n={n} {at_300}");
        }
        assert!(amp(run(Ballistics::Vu, SILENCE, 0.0, 0.250, 25)) < 0.99);
        // It does not jump: 10 ms reads far below the level.
        assert!(run(Ballistics::Vu, SILENCE, 0.0, 0.010, 1) < -10.0);
    }

    #[test]
    fn vu_returns_at_the_same_rate() {
        let amp = |db: f32| 10f64.powf(f64::from(db) / 20.0);
        // From full level to silence, the amplitude is 1% after 300 ms.
        let back = amp(run(Ballistics::Vu, 0.0, SILENCE, 0.300, 30));
        assert!((back - 0.01).abs() < 1e-4, "{back}");
        // Rise and fall are mirror images in amplitude.
        let up = amp(run(Ballistics::Vu, SILENCE, 0.0, 0.1, 10));
        let down = amp(run(Ballistics::Vu, 0.0, SILENCE, 0.1, 10));
        assert!((up + down - 1.0).abs() < 1e-6, "{up} {down}");
    }

    #[test]
    fn ppm_type_1_falls_20_db_in_1_5_s() {
        let b = Ballistics::PpmTypeI;
        for n in [1, 15, 150] {
            let v = run(b, 0.0, SILENCE, 1.5, n);
            assert!((v + 20.0).abs() < 1e-3, "n={n} {v}");
        }
        // The fall is straight in dB.
        assert!((run(b, 0.0, SILENCE, 0.75, 75) + 10.0).abs() < 1e-3);
    }

    #[test]
    fn ppm_type_2_falls_24_db_in_2_8_s() {
        let b = Ballistics::PpmTypeII;
        for n in [1, 28, 280] {
            let v = run(b, 0.0, SILENCE, 2.8, n);
            assert!((v + 24.0).abs() < 1e-3, "n={n} {v}");
        }
        assert!((run(b, 0.0, SILENCE, 1.4, 14) + 12.0).abs() < 1e-3);
    }

    #[test]
    fn ppm_integrates_over_10_ms() {
        for b in [Ballistics::PpmTypeI, Ballistics::PpmTypeII] {
            // A 10 ms burst reads 2 dB below a steady tone, as the IEC defines integration time.
            let ten = run(b, SILENCE, 0.0, 0.010, 10);
            assert!((ten + 2.0).abs() < 0.05, "{b:?} {ten}");
            let five = run(b, SILENCE, 0.0, 0.005, 5);
            assert!(five < ten - 1.0, "{b:?} a shorter burst reads lower");
            // A long tone reaches the level.
            assert!(run(b, SILENCE, 0.0, 0.1, 100) > -0.01, "{b:?}");
        }
    }

    #[test]
    fn ballistics_do_not_change_hold_or_clip() {
        let signal = [-30.0, -0.05, -12.0, -20.0, 0.0, -40.0];
        let mut seen = Vec::new();
        for b in Ballistics::ALL {
            let mut m = MeterModel::new(1);
            m.set_ballistics(b);
            for (n, peak) in signal.iter().enumerate() {
                m.push_frame(frame(n as u64, &[level(*peak, peak - 3.0)]));
                m.update(n as f64 * FRAME_S, n as f64 * FRAME_S);
            }
            // The hold expires 2 s after its last rise and follows the digital bar.
            for t in [0.5, 1.9, 2.1, 4.0] {
                m.update(t, 1.0);
            }
            let c = *m.channel(0).unwrap();
            seen.push((c.hold_db, c.highest_db, c.clip_pts, m.events()));
        }
        assert!(seen.windows(2).all(|w| w[0] == w[1]), "{seen:?}");
        let (hold, highest, clip, events) = &seen[0];
        assert!(*hold < -50.0 && *highest == 0.0, "{hold} {highest}");
        assert!(clip.is_some() && events.len() == 2, "two clip ranges");
    }

    #[test]
    fn ballistics_move_the_bar_through_the_model() {
        let mut m = MeterModel::new(1);
        m.set_ballistics(Ballistics::Vu);
        for n in 0..40u64 {
            m.push_frame(frame(n, &[level(0.0, -3.0)]));
        }
        m.update(1.0, 1.0);
        let up = m.channel(0).unwrap().bar_db;
        assert!(up < 0.0 && up > -3.0, "VU rises over about 300 ms: {up}");
        assert_eq!(m.ballistics(), Ballistics::Vu);
        // Idle time with no frame lets it fall.
        m.update(1.3, 1.0);
        assert!(m.channel(0).unwrap().bar_db < up - 10.0);
    }

    #[test]
    fn model_peak_hold_2s() {
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[level(-10.0, -13.0)]));
        m.update(0.0, 1.0);
        for t in [0.5, 1.0, 1.9] {
            m.update(t, 1.0);
            assert_eq!(m.channel(0).unwrap().hold_db, -10.0, "t={t}");
        }
        m.update(2.1, 1.0);
        let c = m.channel(0).unwrap();
        assert_eq!(c.hold_db, c.bar_db);
        assert!(c.hold_db < -50.0);
        // A new, lower peak above the bar starts a new hold.
        m.push_frame(frame(1, &[level(-40.0, -43.0)]));
        m.update(2.2, 1.0);
        m.update(3.5, 1.0);
        assert_eq!(m.channel(0).unwrap().hold_db, -40.0);
    }

    #[test]
    fn model_applies_frames_up_to_audio_pts() {
        let mut m = MeterModel::new(2);
        let quiet = [level(-30.0, -33.0), level(-30.0, -33.0)];
        let clip = [level(-30.0, -33.0), level(0.0, -3.0)];
        m.push_frame(frame(0, &quiet));
        m.push_frame(frame(1, &clip));
        m.push_frame(frame(2, &quiet));
        m.push_frame(frame(3, &[level(-5.0, -8.0), level(-5.0, -8.0)]));
        // One update covers frames 0 to 2. The clip in frame 1 is not lost although frame 2 is newer.
        m.update(0.1, 2.0 * FRAME_S);
        assert_eq!(m.queued(), 1);
        assert_eq!(m.channel(0).unwrap().bar_db, -30.0);
        let c = m.channel(1).unwrap();
        assert_eq!(c.clip_pts, Some(FRAME_S));
        assert_eq!(c.highest_db, 0.0);
        // Frame 3 waits until the audio reaches it.
        m.update(0.11, 3.0 * FRAME_S - 0.001);
        assert_eq!(m.queued(), 1);
        m.update(0.12, 3.0 * FRAME_S);
        assert_eq!(m.queued(), 0);
        assert_eq!(m.channel(0).unwrap().bar_db, -5.0);
    }

    #[test]
    fn model_no_signal_after_2s() {
        let mut m = MeterModel::new(2);
        let lv = [silent(), level(-20.0, -23.0)];
        // 1.9 s of silence on channel 1 is not enough.
        push(&mut m, 0, 90, &lv);
        m.update(2.0, 100.0);
        assert!(!m.channel(0).unwrap().no_signal);
        // 2.1 s is.
        push(&mut m, 90, 15, &lv);
        m.update(2.1, 100.0);
        let c = m.channel(0).unwrap();
        assert!(c.no_signal);
        assert_eq!(c.no_signal_pts, Some(0.0));
        assert!(!m.channel(1).unwrap().no_signal);
        // Level at -89 dBFS is not silence.
        let mut m2 = MeterModel::new(1);
        push(&mut m2, 0, 200, &[level(-89.0, -92.0)]);
        m2.update(5.0, 100.0);
        assert!(!m2.channel(0).unwrap().no_signal);
        // One frame above the limit clears it. The fault time stays for the timeline.
        m.push_frame(frame(105, &[level(-60.0, -63.0), level(-20.0, -23.0)]));
        m.update(2.2, 100.0);
        let c = m.channel(0).unwrap();
        assert!(!c.no_signal);
        assert_eq!(c.no_signal_pts, Some(0.0));
        // And silence has to last 2 s again.
        push(&mut m, 106, 50, &lv);
        m.update(2.3, 100.0);
        assert!(!m.channel(0).unwrap().no_signal);
    }

    #[test]
    fn model_no_signal_ignores_stopped_playback() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 50, &[silent()]);
        m.update(1.0, 100.0);
        // Playback stops. The clock runs, no frames come.
        for t in 2..=60 {
            m.update(t as f64, 100.0);
        }
        assert!(!m.channel(0).unwrap().no_signal);
        // Playback resumes and the silence adds to the earlier second.
        push(&mut m, 50, 60, &[silent()]);
        m.update(61.0, 100.0);
        assert!(m.channel(0).unwrap().no_signal);
    }

    #[test]
    fn model_no_signal_ignores_pts_jump() {
        let mut m = MeterModel::new(1);
        m.push_frame(TapFrame::from_levels(0, 0.0, &[silent()]));
        m.push_frame(TapFrame::from_levels(1, 500.0, &[silent()]));
        m.update(1.0, 1000.0);
        assert!(!m.channel(0).unwrap().no_signal);
    }

    #[test]
    fn model_clip_at_minus_0_1() {
        let mut m = MeterModel::new(2);
        let f = |n, a, b| frame(n, &[level(a, a - 3.0), level(b, b - 3.0)]);
        m.push_frame(f(0, -0.2, -0.2));
        m.push_frame(f(1, -0.2, -0.1));
        m.push_frame(f(2, -0.1, 0.0));
        m.update(1.0, 1.0);
        assert_eq!(m.channel(0).unwrap().clip_pts, Some(2.0 * FRAME_S));
        assert_eq!(m.channel(1).unwrap().clip_pts, Some(FRAME_S));
        let mut m = MeterModel::new(1);
        m.push_frame(f(0, -0.2, 0.0));
        m.update(1.0, 1.0);
        assert!(!m.channel(0).unwrap().clip());
    }

    #[test]
    fn model_reset() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 10, &[level(0.0, -3.0)]);
        push(&mut m, 10, 150, &[silent()]);
        m.update(1.0, 100.0);
        let c = *m.channel(0).unwrap();
        assert!(c.clip() && c.no_signal && c.no_signal_pts.is_some());
        assert_eq!(c.highest_db, 0.0);
        m.reset();
        let c = m.channel(0).unwrap();
        assert_eq!(c.highest_db, f32::NEG_INFINITY);
        assert!(!c.clip() && !c.no_signal);
        assert_eq!(c.clip_pts, None);
        assert_eq!(c.no_signal_pts, None);
        // Frames after the reset count again.
        m.push_frame(frame(200, &[level(-3.0, -6.0)]));
        m.update(1.1, 100.0);
        assert_eq!(m.channel(0).unwrap().highest_db, -3.0);
    }

    #[test]
    fn clip_on_adjacent_frames_is_one_range() {
        let mut m = MeterModel::new(2);
        let f = |n, a, b| frame(n, &[level(a, a - 3.0), level(b, b - 3.0)]);
        // Channel 1 clips in frames 1 to 3 and again in frame 6. Channel 2 never clips.
        for (n, a) in [
            (0, -6.0),
            (1, -0.1),
            (2, 0.0),
            (3, -0.05),
            (4, -6.0),
            (5, -6.0),
            (6, 0.0),
            (7, -6.0),
        ] {
            m.push_frame(f(n, a, -6.0));
        }
        m.update(1.0, 1.0);
        let ev = m.events();
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert_eq!(ev[0].kind, MeterEventKind::Clip);
        assert_eq!(ev[0].channel, 1);
        assert_eq!(ev[0].frames, 3);
        assert_eq!(ev[0].peak_db, 0.0);
        assert_eq!(ev[0].start, FRAME_S);
        assert_eq!(ev[0].end, Some(4.0 * FRAME_S));
        assert_eq!((ev[1].frames, ev[1].start), (1, 6.0 * FRAME_S));
        assert_eq!(ev[1].end, Some(7.0 * FRAME_S));
    }

    #[test]
    fn clip_across_a_lost_frame_is_two_ranges() {
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[level(0.0, -3.0)]));
        m.push_frame(frame(2, &[level(0.0, -3.0)]));
        m.update(1.0, 1.0);
        let ev = m.events();
        assert_eq!(ev.len(), 2);
        // The first range covers its one frame, so it is not empty.
        assert!(ev[0].end.is_some_and(|e| e > ev[0].start), "{ev:?}");
        assert_eq!((ev[1].start, ev[1].end), (2.0 * FRAME_S, None));
    }

    #[test]
    fn a_clip_before_lost_frames_ends_with_its_last_frame() {
        // Three lost frames, then a clip again or a normal level.
        for after in [0.0, -20.0] {
            let mut m = MeterModel::new(1);
            m.push_frame(frame(0, &[level(0.0, -3.0)]));
            m.push_frame(frame(1, &[level(0.0, -3.0)]));
            m.push_frame(frame(5, &[level(after, after - 3.0)]));
            m.update(1.0, 1.0);
            let end = m.events()[0].end.unwrap();
            assert!((end - 2.0 * FRAME_S).abs() < 1e-9, "{after} dBFS: {end}");
        }
    }

    #[test]
    fn open_fault_has_no_end() {
        let mut m = MeterModel::new(2);
        let lv = [level(0.0, -3.0), silent()];
        push(&mut m, 0, 120, &lv);
        m.update(1.0, 100.0);
        let ev = m.events();
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert!(ev.iter().all(|e| e.end.is_none()), "{ev:?}");
        let clip = ev.iter().find(|e| e.kind == MeterEventKind::Clip).unwrap();
        assert_eq!((clip.channel, clip.frames, clip.start), (1, 120, 0.0));
        let quiet = ev
            .iter()
            .find(|e| e.kind == MeterEventKind::NoSignal)
            .unwrap();
        assert_eq!((quiet.channel, quiet.start), (2, 0.0));
        // Level returns: the range gets its end at that frame.
        m.push_frame(frame(120, &[level(-6.0, -9.0), level(-20.0, -23.0)]));
        m.update(1.1, 100.0);
        assert!(m.events().iter().all(|e| e.end == Some(120.0 * FRAME_S)));
    }

    #[test]
    fn clear_clip_clears_one_channel_and_keeps_the_rest() {
        let mut m = MeterModel::new(2);
        let hot = level(0.0, -10.0);
        push(&mut m, 1, 2, &[hot, hot]);
        m.update(1.0, 1.0);
        assert!(m.channel(0).unwrap().clip() && m.channel(1).unwrap().clip());
        m.clear_clip(Some(1));
        assert!(!m.channel(0).unwrap().clip() && m.channel(1).unwrap().clip());
        assert!(m.events().iter().all(|e| e.channel == 2));
        m.clear_clip(None);
        assert!(!m.channel(1).unwrap().clip() && m.events().is_empty());
    }

    #[test]
    fn reset_clears_events_and_seek_closes_open_ones() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 5, &[level(0.0, -3.0)]);
        m.update(1.0, 100.0);
        m.seek();
        assert_eq!(m.events()[0].end, Some(4.0 * FRAME_S));
        m.reset();
        assert!(m.events().is_empty());
    }

    #[test]
    fn model_seek_drops_queue() {
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[level(0.0, -3.0)]));
        m.update(0.0, 1.0);
        push(&mut m, 1, 20, &[level(-10.0, -13.0)]);
        assert_eq!(m.queued(), 20);
        m.seek();
        assert_eq!(m.queued(), 0);
        m.update(0.0, 100.0);
        let c = m.channel(0).unwrap();
        // Held states stay: the highest peak, the clip and the bar.
        assert_eq!(c.highest_db, 0.0);
        assert!(c.clip());
        assert_eq!(c.bar_db, 0.0);
        // The first frame after the seek is not compared with the old position.
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[silent()]));
        m.update(0.0, 1.0);
        m.seek();
        m.push_frame(TapFrame::from_levels(0, 600.0, &[silent()]));
        m.update(0.1, 700.0);
        assert!(!m.channel(0).unwrap().no_signal);
    }

    #[test]
    fn model_db_to_bar_fraction() {
        assert_eq!(db_to_bar_fraction(0.0), 1.0);
        assert!((db_to_bar_fraction(-6.0) - 0.9).abs() < 1e-6);
        assert!((db_to_bar_fraction(-20.0) - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!(db_to_bar_fraction(-60.0), 0.0);
        assert_eq!(db_to_bar_fraction(-75.0), 0.0);
        assert_eq!(db_to_bar_fraction(f32::NEG_INFINITY), 0.0);
        assert_eq!(db_to_bar_fraction(3.0), 1.0);
    }

    #[test]
    fn model_ignores_extra_channels_and_handles_fewer() {
        let mut m = MeterModel::new(2);
        m.push_frame(frame(0, &[level(-6.0, -9.0)]));
        m.push_frame(frame(1, &[level(-6.0, -9.0); 5]));
        m.update(0.1, 1.0);
        assert_eq!(m.channel(0).unwrap().bar_db, -6.0);
        assert_eq!(m.channel(1).unwrap().bar_db, -6.0);
        assert!(m.channel(2).is_none());
    }

    #[test]
    fn full_queue_drops_the_oldest_frame() {
        let mut m = MeterModel::new(1);
        m.push_frame(frame(0, &[level(0.0, -3.0)]));
        push(&mut m, 1, MAX_QUEUE as u64 - 1, &[level(-20.0, -23.0)]);
        m.push_frame(frame(MAX_QUEUE as u64, &[level(-10.0, -13.0)]));
        m.update(1.0, f64::MAX);
        assert_eq!(m.channel(0).unwrap().highest_db, -10.0);
    }

    #[test]
    fn noise_below_minus_90_is_no_signal() {
        let mut m = MeterModel::new(2);
        push(&mut m, 0, 120, &[level(-90.1, -95.0), level(-90.0, -95.0)]);
        m.update(1.0, 100.0);
        assert!(m.channel(0).unwrap().no_signal);
        assert!(!m.channel(1).unwrap().no_signal);
    }

    #[test]
    fn rms_after_a_seek_has_no_old_frames() {
        let mut m = MeterModel::new(1);
        push(&mut m, 100, 14, &[level(-6.0, -9.0)]);
        m.update(1.0, 100.0);
        // Back to the start: every old frame has a later pts than the new one.
        m.seek();
        m.push_frame(frame(0, &[level(-40.0, -43.0)]));
        m.update(1.0, 100.0);
        let rms = m.channel(0).unwrap().rms_db;
        assert!((rms + 43.0).abs() < 0.01, "{rms}");
    }

    #[test]
    fn seek_gap_adds_no_silence() {
        let mut m = MeterModel::new(1);
        // 93 frame lengths are 1.98 s, just under the limit.
        push(&mut m, 0, 94, &[silent()]);
        m.update(1.0, 100.0);
        assert!(!m.channel(0).unwrap().no_signal);
        m.seek();
        m.push_frame(TapFrame::from_levels(0, 600.0, &[silent()]));
        m.update(1.1, 700.0);
        assert!(!m.channel(0).unwrap().no_signal);
    }

    #[test]
    fn reset_drops_open_ranges_and_the_silence_count() {
        let mut m = MeterModel::new(2);
        push(&mut m, 0, 120, &[level(0.0, -3.0), silent()]);
        m.update(1.0, 100.0);
        assert_eq!(m.events().len(), 2);
        m.reset();
        assert!(m.events().is_empty());
        // One more second of silence is not 2 s.
        push(&mut m, 120, 47, &[level(-20.0, -23.0), silent()]);
        m.update(2.0, 100.0);
        assert!(!m.channel(1).unwrap().no_signal);
        assert!(m.events().is_empty(), "{:?}", m.events());
    }

    #[test]
    fn rms_never_reads_above_the_bar() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 14, &[level(-6.0, -9.0)]);
        m.update(1.0, 100.0);
        // No frames for 1 s: the bar falls 20 dB and the window still holds the loud frames.
        m.update(2.0, 100.0);
        let c = m.channel(0).unwrap();
        assert!((c.bar_db + 26.0).abs() < 1e-3, "{}", c.bar_db);
        assert!(c.rms_db <= c.bar_db, "{} over {}", c.rms_db, c.bar_db);
    }

    #[test]
    fn steady_tone_holds_the_ppm_bar() {
        for b in [Ballistics::PpmTypeI, Ballistics::PpmTypeII, Ballistics::Vu] {
            let mut m = MeterModel::new(1);
            m.set_ballistics(b);
            // One frame for each UI update, 2 s: the frames cover the time, so nothing falls.
            for n in 0..94 {
                m.push_frame(frame(n, &[level(-20.0, -23.0)]));
                m.update(n as f64 * FRAME_S, 100.0);
            }
            let bar = m.channel(0).unwrap().bar_db;
            assert!((bar + 20.0).abs() < 0.1, "{b:?} {bar}");
        }
    }

    #[test]
    fn events_come_in_time_order_across_channels() {
        let mut m = MeterModel::new(2);
        let (hot, quiet) = (level(0.0, -3.0), level(-20.0, -23.0));
        m.push_frame(frame(0, &[quiet, hot]));
        m.push_frame(frame(1, &[hot, quiet]));
        m.push_frame(frame(2, &[quiet, quiet]));
        m.update(1.0, 100.0);
        let order: Vec<u32> = m.events().iter().map(|e| e.channel).collect();
        assert_eq!(order, [2, 1]);
    }

    #[test]
    fn clear_clip_keeps_the_silence_ranges() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 120, &[silent()]);
        push(&mut m, 120, 1, &[level(0.0, -3.0)]);
        push(&mut m, 121, 1, &[level(-20.0, -23.0)]);
        m.update(1.0, 100.0);
        assert_eq!(m.events().len(), 2);
        m.clear_clip(Some(1));
        let kinds: Vec<_> = m.events().iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [MeterEventKind::NoSignal]);
    }

    #[test]
    fn silences_past_the_cap_are_still_counted() {
        let mut m = MeterModel::new(1);
        let mut n = 0;
        for _ in 0..MAX_EVENTS {
            push(&mut m, n, 1, &[level(0.0, -3.0)]);
            push(&mut m, n + 1, 1, &[level(-20.0, -23.0)]);
            n += 2;
            m.update(1.0, f64::MAX);
        }
        push(&mut m, n, 120, &[silent()]);
        push(&mut m, n + 120, 1, &[level(-20.0, -23.0)]);
        m.update(2.0, f64::MAX);
        assert_eq!(m.uncounted_events(), [(MeterEventKind::NoSignal, 1, 1)]);
    }

    #[test]
    fn model_queue_is_bounded() {
        let mut m = MeterModel::new(1);
        push(&mut m, 0, 5000, &[silent()]);
        assert_eq!(m.queued(), MAX_QUEUE);
    }

    #[test]
    fn model_reads_real_tap_text() {
        let text = include_str!("../tests/fixtures/tap_astats_16ch.txt");
        let mut p = TapParser::new();
        let mut m = MeterModel::new(16);
        p.feed(text.as_bytes(), |f| m.push_frame(*f));
        p.finish(|f| m.push_frame(*f));
        m.update(1.0, 10.0);
        assert!((m.channel(0).unwrap().bar_db + 3.0).abs() < 0.01);
        assert!(m.channel(1).unwrap().clip());
        assert_eq!(m.channel(6).unwrap().bar_db, f32::NEG_INFINITY);
        assert!(!m.channel(0).unwrap().clip());
    }
}
