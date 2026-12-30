//! The timeline of SPEC 7.7: track, played part, ruler, playhead and its scrub tag, hover readout,
//! the to-end readout, and fault marks with their hover box.

use crate::action::Action;
use crate::dock::PLAYBACK_GRIP_END;
use crate::model::{
    EventKind, FaultEvent, Level, Mark, Occurrence, Range, Session, Transport, ViewModel,
};
use crate::panels::alarm_sidebar::occurrence_entry;
use crate::panels::live_bar;
use crate::shell::{Cx, EventKey, Scrub, opens_below};
use crate::theme;
use crate::widgets::font;
use crate::{clock, labels};
use egui::{
    Color32, CornerRadius, LayerId, Order, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use std::sync::Arc;

/// What the timeline opens floats this far from the band.
const TIP_GAP: f32 = theme::SPACE_2;
/// Most labels under the track. The step is the smallest round one that fits this many.
pub const MAX_TICKS: usize = 8;

/// The track inside the band, under the strip. The to-end readout takes the right end.
pub fn track_rect(band: Rect) -> Rect {
    track_rect_with(band, false)
}

/// As `track_rect`. A `compact` timeline has no to-end readout, so the track takes its width:
/// the fullscreen band, where the transport readout already shows the time.
pub fn track_rect_with(band: Rect, compact: bool) -> Rect {
    let readout = if compact {
        0.0
    } else {
        theme::SPACE_5 + theme::TIMELINE_TO_END_WIDTH
    };
    Rect::from_min_max(
        Pos2::new(
            band.left() + theme::SPACE_5,
            band.top() + theme::TIMELINE_CAP_HEIGHT,
        ),
        Pos2::new(
            band.right() - theme::SPACE_5 - readout,
            band.top() + theme::TIMELINE_CAP_HEIGHT + theme::TIMELINE_HEIGHT,
        ),
    )
}

fn valid(duration: f64) -> bool {
    duration.is_finite() && duration > 0.0
}

/// Round steps in seconds: 1, 2, 5, 10, 15, 30 s, then minutes, then hours.
const STEPS: [f64; 15] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0,
    21600.0,
];

/// The step between ticks: the smallest round step that gives at most `MAX_TICKS` labels.
pub fn tick_step(duration: f64) -> f64 {
    step_for(duration, MAX_TICKS)
}

fn step_for(duration: f64, max_ticks: usize) -> f64 {
    let fits = |step: f64| ((duration / step).floor() as usize) < max_ticks;
    if let Some(s) = STEPS.iter().copied().find(|s| fits(*s)) {
        return s;
    }
    // Longer than 7 x 6 h: the smallest whole multiple of 6 h that fits.
    21600.0 * ((duration / (21600.0 * max_ticks.max(1) as f64)).floor() + 1.0)
}

/// Ticks at multiples of the step, at their true time, as `MM:SS` or `H:MM:SS` for a file of an
/// hour or more. Every step is a whole second, so no two labels are the same. Empty with no duration.
pub fn ticks(duration: f64) -> Vec<(f64, String)> {
    if !valid(duration) {
        return Vec::new();
    }
    let hours = duration >= 3600.0;
    major_times(duration, tick_step(duration))
        .into_iter()
        .map(|t| (t, clock(t as u64, hours)))
        .collect()
}

fn major_times(duration: f64, step: f64) -> Vec<f64> {
    (0..)
        .map(|k| k as f64 * step)
        .take_while(|t| *t <= duration)
        .collect()
}

/// Sub-second ruler steps in frames. Only the ones that split a timecode second evenly count.
const FRAME_STEPS: [u64; 12] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30];

/// The ticks of the ruler: majors as (seconds, label), unlabelled minors, and the major step.
#[derive(Clone, Debug, PartialEq)]
pub struct Ruler {
    pub majors: Vec<(f64, String)>,
    pub minors: Vec<f64>,
    /// Seconds between majors. For a file with a timecode, timecode seconds.
    pub step: f64,
}

/// The ruler of the open file with at most `max_ticks` labels. A file with a frame rate and a
/// timecode has its ticks on frame starts, at whole timecode seconds and minutes, or at whole
/// frame counts below a second. Other files have ticks at whole seconds.
pub fn ruler(t: &Transport, max_ticks: usize) -> Ruler {
    let duration = t.duration;
    if !valid(duration) {
        return Ruler {
            majors: Vec::new(),
            minors: Vec::new(),
            step: 0.0,
        };
    }
    let Some(f) = Frames::of(t).filter(Frames::has_timecode) else {
        let step = step_for(duration, max_ticks);
        let times = major_times(duration, step);
        let labels = stamps(t, &times, false);
        return Ruler {
            majors: times.into_iter().zip(labels).collect(),
            minors: minor_times(duration, step),
            step,
        };
    };
    // The end of the file is the start of the frame after the last one.
    let last = f.index_at(duration);
    let nominal = f.per_second();
    let fits = |step: u64| ((last.max(0) as u64 / step) as usize) < max_ticks;
    let long = (step_for(last as f64 / nominal as f64, max_ticks) as u64).saturating_mul(nominal);
    let candidates: Vec<u64> = FRAME_STEPS
        .iter()
        .copied()
        .filter(|c| *c < nominal && nominal.is_multiple_of(*c))
        .chain(STEPS.iter().map(|s| *s as u64 * nominal))
        .chain([long])
        .collect();
    // A file shorter than one step may hold no round timecode: then the widest step that has one.
    // Only steps that fit are aligned: a 1 frame step over a long file is millions of ticks.
    let (step, majors) = candidates
        .iter()
        .filter(|c| fits(**c))
        .map(|c| (*c, f.aligned(*c, last)))
        .find(|(_, m)| !m.is_empty())
        .or_else(|| {
            candidates
                .iter()
                .rev()
                .map(|c| (*c, f.aligned(*c, last)))
                .find(|(_, m)| !m.is_empty())
        })
        .unwrap_or((long, Vec::new()));
    let minor_step = minor_frames(step, nominal);
    let minors = minor_step
        .map(|m| {
            f.aligned(m, last)
                .into_iter()
                .filter(|i| !majors.contains(i))
                .map(|i| f.seconds_of(i))
                .collect()
        })
        .unwrap_or_default();
    let times: Vec<f64> = majors.into_iter().map(|i| f.seconds_of(i)).collect();
    let labels = stamps(t, &times, step < nominal);
    Ruler {
        majors: times.into_iter().zip(labels).collect(),
        minors,
        step: step as f64 / nominal as f64,
    }
}

/// The minor step in frames for a major step of `step` frames: a whole frame count, or none.
fn minor_frames(step: u64, nominal: u64) -> Option<u64> {
    let seconds = if step.is_multiple_of(nominal) {
        minor_divisions((step / nominal) as f64) as u64
    } else {
        0
    };
    [seconds, 5, 4, 3, 2]
        .into_iter()
        .filter(|d| *d > 1)
        .find(|d| step.is_multiple_of(*d))
        .map(|d| step / d)
}

/// The ruler labels at `times`, all in one shape: the leading fields that are zero in every
/// label are left out, and the first field that shows has no leading zero. Hours show only
/// when a label passes an hour. Frames show only with `frames` (steps under a second), as
/// `S:FF` when hours and minutes are zero in every label, else as the full timecode, because
/// `M:SS:FF` would read as `H:MM:SS`. The labels come from the file timecode, or from the time in
/// the file when it has no timecode.
fn stamps(t: &Transport, times: &[f64], frames: bool) -> Vec<String> {
    let has_timecode = Frames::of(t).is_some_and(|f| f.has_timecode());
    let fields: Vec<(String, [u64; 4], char)> = times
        .iter()
        .map(|s| {
            if has_timecode {
                let tc = timecode_at(t, *s);
                let mark = if tc.starts_with('~') { "~" } else { "" };
                let sep = if tc.contains(';') { ';' } else { ':' };
                (
                    mark.to_owned(),
                    parse_timecode(&tc).unwrap_or_default(),
                    sep,
                )
            } else {
                let n = s.max(0.0).round() as u64;
                (String::new(), [n / 3600, n / 60 % 60, n % 60, 0], ':')
            }
        })
        .collect();
    let hours = fields.iter().any(|(_, f, _)| f[0] > 0);
    let minutes = hours || fields.iter().any(|(_, f, _)| f[1] > 0);
    fields
        .into_iter()
        .map(|(mark, [h, m, s, f], sep)| match (frames, hours, minutes) {
            (true, false, false) => format!("{mark}{s}{sep}{f:02}"),
            (true, ..) => format!("{mark}{}", clock::hms_frames(h * 3600 + m * 60 + s, sep, f)),
            (false, true, _) => format!("{mark}{h}:{m:02}:{s:02}"),
            (false, false, _) => format!("{mark}{m}:{s:02}"),
        })
        .collect()
}

/// The time from `position` to the end with a minus sign, as `HH:MM:SS:FF` when the frame rate is
/// known and `HH:MM:SS` rounded up otherwise.
pub fn to_end_text(t: &Transport, position: f64) -> String {
    format!(
        "{}{}",
        labels::MINUS,
        time_text(t, (t.duration - position).max(0.0))
    )
}

/// The whole duration, in the same form as the time left so their digits line up.
pub fn runtime_text(t: &Transport) -> String {
    time_text(t, t.duration.max(0.0))
}

/// `HH:MM:SS:FF`, or `HH:MM:SS` rounded up without a frame rate.
fn time_text(t: &Transport, left: f64) -> String {
    let rate = t.frame_rate.filter(|r| r.is_finite() && *r >= 1.0);
    match rate {
        Some(rate) => {
            let nominal = rate.round() as u64;
            let n = (left * rate).round() as u64;
            let s = n / nominal;
            clock::hms_frames(s, ':', n % nominal)
        }
        None => clock::hms((left - 1e-6).max(0.0).ceil() as u64),
    }
}

/// `MM:SS`, or `H:MM:SS` when `hours`.
fn clock(n: u64, hours: bool) -> String {
    if hours {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{:02}:{:02}", n / 60, n % 60)
    }
}

/// How many parts one major step splits into, so that each minor step is a round time too.
fn minor_divisions(step: f64) -> u32 {
    match step as u64 {
        5 | 10 | 300 | 600 => 5,
        15 | 30 | 900 | 1800 => 3,
        1 | 2 | 60 | 120 | 3600 | 7200 => 4,
        _ => 6,
    }
}

/// Times of the unlabelled ticks between the major ticks of `tick_step`. Empty with no duration.
pub fn minor_ticks(duration: f64) -> Vec<f64> {
    if !valid(duration) {
        return Vec::new();
    }
    minor_times(duration, tick_step(duration))
}

fn minor_times(duration: f64, step: f64) -> Vec<f64> {
    let n = minor_divisions(step);
    let minor = step / f64::from(n);
    (1u32..)
        .map(|k| (k, f64::from(k) * minor))
        .take_while(|(_, t)| *t <= duration)
        .filter(|(k, _)| !k.is_multiple_of(n))
        .map(|(_, t)| t)
        .collect()
}

/// The timecode at `seconds` in the file: the start timecode plus the frames to the frame that
/// holds `seconds`. Without a timecode or a frame rate it is `HH:MM:SS.mmm` of the file.
pub fn timecode_at(t: &Transport, seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    if t.clock_time {
        // Live: `seconds` is a time of day from the one live clock. It wraps at midnight.
        return clock::hms(seconds.rem_euclid(86_400.0) as u64);
    }
    Frames::of(t)
        .and_then(|f| f.timecode(f.index_at(seconds)))
        .unwrap_or_else(|| clock::hms_millis((seconds * 1000.0).round() as u64))
}

/// The timecode of the frame on screen at `seconds`. Unlike `timecode_at`, which the ruler uses
/// for the end of the file, the end and past it name the last frame.
pub fn frame_timecode_at(t: &Transport, seconds: f64) -> String {
    Frames::of(t)
        .and_then(|f| f.timecode(f.shown_index(seconds.max(0.0), t.duration)))
        .unwrap_or_else(|| timecode_at(t, seconds))
}

/// Share of a frame, for float noise in a time that sits on a frame start.
const FRAME_LEAD: f64 = 1e-3;

/// The frame number at `seconds`: the index of the frame that holds it.
fn frame_number_at(t: &Transport, seconds: f64) -> Option<u64> {
    let n = t.frame_number?;
    Some(Frames::of(t).map_or(n, |f| f.shown_index(seconds, t.duration).max(0) as u64))
}

/// The frame grid of a file with a frame rate. Index 0 is the first frame of the file, and every
/// time on screen is a frame index. A time before the first frame counts as frame 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frames {
    pub rate: f64,
    /// Seconds of index 0.
    first: f64,
    nominal: u64,
    /// Frame numbers that drop frame skips at each minute, 0 without drop frame.
    drop: u64,
    /// Timecode frame count of index 0, when the file has a timecode.
    start: Option<i64>,
    /// The timecode is approximate, so it shows "~".
    approximate: bool,
}

impl Frames {
    /// The grid of the open file, or `None` without a frame rate or in live mode.
    pub fn of(t: &Transport) -> Option<Self> {
        if t.clock_time {
            return None;
        }
        let rate = t.frame_rate.filter(|r| r.is_finite() && *r >= 1.0)?;
        let nominal = rate.round() as u64;
        // Drop frame exists only for the 30 and 60 families.
        let drop = if t.drop_frame && nominal.is_multiple_of(30) {
            nominal / 15
        } else {
            0
        };
        // The shown frame comes from the player, not from a floor of a raw time: mpv clamps
        // the time near the end, off a frame start.
        let shown = t.frame_number.map_or_else(
            || ((t.position - t.first_frame) * rate).round().max(0.0) as i64,
            |n| n as i64,
        );
        // Past midnight the shown timecode is less than the frame index, so the start wraps back.
        let start = parse_timecode(&t.timecode).map(|f| {
            (to_frames(f, nominal, drop) as i64 - shown).rem_euclid(day_frames(nominal, drop))
        });
        Some(Self {
            rate,
            first: t.first_frame,
            nominal,
            drop,
            start,
            approximate: t.timecode.starts_with('~'),
        })
    }

    /// Frames from index 0 to `seconds`, with the part of a frame.
    pub fn place(&self, seconds: f64) -> f64 {
        (seconds - self.first) * self.rate
    }

    /// The frame that holds `seconds`, the frame a seek there shows. It floors, it does not
    /// round: a time 0.7 of the way into a frame is on that frame. The small lead keeps a time
    /// that sits on a frame start on that frame.
    pub fn index_at(&self, seconds: f64) -> i64 {
        (self.place(seconds) + FRAME_LEAD).floor().max(0.0) as i64
    }

    /// The index of the last frame of a file of `duration` seconds. The container duration can
    /// be rounded to the millisecond or padded by audio, so the count is the nearest whole one.
    pub fn last_index(&self, duration: f64) -> i64 {
        (self.place(duration).round() as i64 - 1).max(0)
    }

    /// The frame a time names on screen: the end of the file, or a time past it, is on the last
    /// frame, because no frame starts there.
    pub fn shown_index(&self, seconds: f64, duration: f64) -> i64 {
        let i = self.index_at(seconds);
        if valid(duration) {
            i.min(self.last_index(duration))
        } else {
            i
        }
    }

    /// The start of frame `index`, in seconds.
    pub fn seconds_of(&self, index: i64) -> f64 {
        self.first + index as f64 / self.rate
    }

    /// The nearest frame start to `seconds`.
    pub fn snap(&self, seconds: f64) -> f64 {
        self.first + self.place(seconds).round() / self.rate
    }

    pub fn has_timecode(&self) -> bool {
        self.start.is_some()
    }

    /// Frames in one timecode second.
    pub fn per_second(&self) -> u64 {
        self.nominal
    }

    /// The timecode of frame `index`: the start timecode plus `index` frames.
    pub fn timecode(&self, index: i64) -> Option<String> {
        let n = (self.start? + index).max(0) as u64;
        let mark = if self.approximate { "~" } else { "" };
        Some(format!("{mark}{}", from_frames(n, self.nominal, self.drop)))
    }

    /// Indices in `0..=last` whose timecode is a whole multiple of `step` timecode frames. Where
    /// drop frame skips that number, the tick goes on the first frame that exists after it.
    fn aligned(&self, step: u64, last: i64) -> Vec<i64> {
        let Some(start) = self.start else {
            return Vec::new();
        };
        let step = step.max(1);
        let shown = |i: i64| display_number((start + i).max(0) as u64, self.nominal, self.drop);
        let first = shown(0).div_ceil(step);
        let end = shown(last) / step;
        let mut out: Vec<i64> = (first..=end)
            .map(|k| count_of_display(k * step, self.nominal, self.drop) as i64 - start)
            .filter(|i| (0..=last).contains(i))
            .collect();
        out.dedup();
        out
    }
}

fn parse_timecode(tc: &str) -> Option<[u64; 4]> {
    let mut out = [0u64; 4];
    let mut parts = tc.trim_start_matches('~').split([':', ';', '.', ',']);
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

fn to_frames([h, m, s, f]: [u64; 4], nominal: u64, drop: u64) -> u64 {
    let minutes = h * 60 + m;
    ((h * 3600 + m * 60 + s) * nominal + f).saturating_sub(drop * (minutes - minutes / 10))
}

/// Frames in 24 hours of timecode, where the timecode wraps.
fn day_frames(nominal: u64, drop: u64) -> i64 {
    to_frames([24, 0, 0, 0], nominal, drop) as i64
}

/// The number that a timecode frame count shows, with the numbers that drop frame skips.
fn display_number(mut n: u64, nominal: u64, drop: u64) -> u64 {
    if drop > 0 {
        let per_ten = nominal * 600 - drop * 9;
        let per_minute = nominal * 60 - drop;
        let (tens, rest) = (n / per_ten, n % per_ten);
        n += drop * 9 * tens;
        if rest > drop {
            n += drop * ((rest - drop) / per_minute);
        }
    }
    n
}

/// The frame count of a shown number. A number that drop frame skips gives the next frame.
fn count_of_display(d: u64, nominal: u64, drop: u64) -> u64 {
    let s = d / nominal;
    let mut f = d % nominal;
    if drop > 0 && s.is_multiple_of(60) && !(s / 60).is_multiple_of(10) && f < drop {
        f = drop;
    }
    to_frames([s / 3600, s / 60 % 60, s % 60, f], nominal, drop)
}

fn from_frames(n: u64, nominal: u64, drop: u64) -> String {
    let n = display_number(n, nominal, drop);
    let f = n % nominal;
    let s = n / nominal;
    let sep = if drop > 0 { ';' } else { ':' };
    // Timecode wraps at 24 hours.
    clock::hms_frames(s % (24 * 3600), sep, f)
}

/// The playhead tag: timecode, then the frame number when known.
fn playhead_text(t: &Transport, scrub: Option<f64>) -> String {
    let (timecode, frame) = match scrub {
        Some(s) => (frame_timecode_at(t, s), frame_number_at(t, s)),
        None if t.timecode.is_empty() => (timecode_at(t, t.position), t.frame_number),
        None => (t.timecode.clone(), t.frame_number),
    };
    match frame {
        Some(n) => {
            let mark = if t.frame_approximate { "~" } else { "" };
            format!("{timecode}{}{mark}{n}", labels::SEPARATOR)
        }
        None => timecode,
    }
}

pub fn tick_labels(duration: f64) -> Vec<String> {
    ticks(duration).into_iter().map(|(_, l)| l).collect()
}

/// A filled triangle whose tip is at `tip_x`, pointing right when `right` is set and left
/// otherwise, centered on `cy`.
fn arrow(painter: &egui::Painter, tip_x: f32, cy: f32, right: bool) {
    let (w, h) = (theme::TIMELINE_ARROW_WIDTH, theme::TIMELINE_ARROW_HEIGHT);
    let base = if right { tip_x - w } else { tip_x + w };
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tip_x, cy),
            Pos2::new(base, cy - h / 2.0),
            Pos2::new(base, cy + h / 2.0),
        ],
        theme::now().text_muted,
        Stroke::NONE,
    ));
}

/// The ruler with the most labels that fit in `width`, measured on its own widest label. `width_of`
/// gives the width of a label with its arrow. Fewer labels can mean a shorter step and a shorter
/// label, so it tries again until the count fits.
pub fn fitted_ruler(width: f32, t: &Transport, width_of: impl Fn(&str) -> f32) -> Ruler {
    let mut max = MAX_TICKS;
    loop {
        let r = ruler(t, max);
        let widest = r
            .majors
            .iter()
            .map(|(_, l)| width_of(l))
            .fold(0.0, f32::max);
        let room = ((width / (widest + theme::SPACE_4)).floor() as usize).clamp(2, MAX_TICKS);
        if max <= room {
            return r;
        }
        max = room;
    }
}

/// Major ticks inside the file get a line; minor ticks a shorter one. Each label starts with an
/// arrow that points at its tick, so the label reads as belonging to that tick. A label that
/// would run past the right edge goes to the left of its tick and its arrow points right. One
/// that would touch the label before it is left out. The step leaves room for the widest label.
fn paint_ticks(ui: &Ui, track: Rect, t: &Transport) {
    let duration = t.duration;
    if !valid(duration) {
        return;
    }
    let painter = ui.painter();
    let lead = theme::TIMELINE_ARROW_WIDTH + theme::TIMELINE_ARROW_GAP;
    let ruler = fitted_ruler(track.width(), t, |s| {
        painter
            .layout_no_wrap(
                s.to_owned(),
                font(&theme::METER_SCALE),
                theme::now().text_muted,
            )
            .size()
            .x
            + lead
    });
    let tick = |t: f64, height: f32, color: Color32| {
        let x = x_at(track, t, duration);
        let r = Rect::from_min_max(
            Pos2::new(
                x - theme::TIMELINE_TICK_WIDTH / 2.0,
                track.bottom() - height,
            ),
            Pos2::new(x + theme::TIMELINE_TICK_WIDTH / 2.0, track.bottom()),
        );
        painter.rect_filled(r, 0.0, color);
    };
    for &m in &ruler.minors {
        tick(
            m,
            theme::TIMELINE_TICK_MINOR_HEIGHT,
            theme::now().text_disabled,
        );
    }
    // Labels to draw as (tick x, label x, galley, arrow points right). The last label is kept:
    // where it would touch the one before it, that one goes.
    type Label = (f32, f32, std::sync::Arc<egui::Galley>, bool);
    let mut placed: Vec<Label> = Vec::new();
    let count = ruler.majors.len();
    for (n, (at, text)) in ruler.majors.into_iter().enumerate() {
        // The ends of the track are its rounded edges, so they get a label only.
        if at > 0.0 && at < duration {
            tick(at, theme::TIMELINE_TICK_HEIGHT, theme::now().text_muted);
        }
        let g = painter.layout_no_wrap(text, font(&theme::METER_SCALE), theme::now().text_muted);
        let w = g.size().x;
        let tick_x = x_at(track, at, duration);
        let right_edge = track.right() - theme::SPACE_4;
        let mut x = (tick_x + lead).max(track.left() + theme::SPACE_4);
        let to_left = x + w > right_edge;
        if to_left {
            x = tick_x - lead - w;
        }
        let touches = |(_, px, pg, _): &Label| x < px + pg.size().x + theme::SPACE_2;
        if placed.last().is_some_and(touches) {
            if n + 1 < count {
                continue;
            }
            placed.pop();
        }
        placed.push((tick_x, x, g, to_left));
    }
    for (tick_x, x, g, to_left) in placed {
        let y = track.bottom() - theme::TIMELINE_TICK_BOTTOM_PAD - g.size().y;
        arrow(painter, tick_x, y + g.size().y / 2.0, to_left);
        painter.galley(Pos2::new(x, y), g, theme::now().text_muted);
    }
}

/// A seek that the operator sent and mpv has not answered. The model still holds the old
/// position, so the band and the readout show this target until the model catches up.
#[derive(Clone, Copy, Debug)]
struct Pending {
    target: f64,
    /// egui time of the seek, for the time out.
    at: f64,
}

/// How long a seek may stay pending when the model never reaches the target, in seconds.
const PENDING_SECS: f64 = 1.0;

fn pending_id() -> egui::Id {
    egui::Id::NULL.with("pending_seek")
}

pub(crate) fn note_seek(ctx: &egui::Context, target: f64) {
    let at = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { target, at }));
}

/// The target of a seek that the model has not reached, if any. It clears when the model position
/// is within one frame of the target, or after a second.
pub fn pending_target(ctx: &egui::Context, t: &Transport) -> Option<f64> {
    let p: Pending = ctx.data(|d| d.get_temp(pending_id()))?;
    let frame = t
        .frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .map_or(0.04, |r| 1.0 / r);
    let now = ctx.input(|i| i.time);
    if (t.position - p.target).abs() < frame || now - p.at > PENDING_SECS {
        ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        return None;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
    Some(p.target)
}

/// The transport as the operator should see it: while a seek is pending, the position, timecode
/// and frame number of its target instead of the old ones.
pub fn shown_transport(ctx: &egui::Context, t: &Transport) -> Transport {
    let Some(target) = pending_target(ctx, t) else {
        return t.clone();
    };
    let mut shown = t.clone();
    shown.timecode = if t.timecode.is_empty() {
        t.timecode.clone()
    } else {
        frame_timecode_at(t, target)
    };
    shown.frame_number = frame_number_at(t, target);
    shown.position = target;
    shown
}

/// The runtime over the time left, right-aligned so the minus sign hangs and the digits line up.
fn paint_to_end(ui: &Ui, band: Rect, track: Rect, t: &Transport, position: f64) {
    let painter = ui.painter();
    let ink = theme::now().text_muted;
    let runtime = painter.layout_no_wrap(runtime_text(t), font(&theme::DATA), ink);
    let value = painter.layout_no_wrap(to_end_text(t, position), font(&theme::DATA), ink);
    let right = band.right() - theme::SPACE_5;
    let top = track.center().y - (runtime.size().y + value.size().y) / 2.0;
    let value_top = top + runtime.size().y;
    painter.galley(Pos2::new(right - runtime.size().x, top), runtime, ink);
    painter.galley(Pos2::new(right - value.size().x, value_top), value, ink);
}

/// Where a tag centered on `x` sits in the strip above the track, and its text.
fn tag_layout(
    ui: &Ui,
    band: Rect,
    track: Rect,
    x: f32,
    s: String,
    ink: Color32,
) -> (Rect, std::sync::Arc<egui::Galley>) {
    let g = ui
        .painter()
        .layout_no_wrap(s, font(&theme::METER_SCALE), ink);
    let w = g.size().x + 2.0 * theme::TIMELINE_TAG_PAD_X;
    let left = (x - w / 2.0).min(track.right() - w).max(track.left());
    let tag = Rect::from_min_size(
        Pos2::new(left, band.top()),
        Vec2::new(w, theme::TIMELINE_TAG_HEIGHT),
    );
    (tag, g)
}

/// A tag centered on `x` in the strip above the track. It stops at the track ends.
fn paint_tag(
    ui: &Ui,
    band: Rect,
    track: Rect,
    x: f32,
    s: String,
    fill: Color32,
    ink: Color32,
) -> Rect {
    let (tag, g) = tag_layout(ui, band, track, x, s, ink);
    ui.painter()
        .rect_filled(tag, CornerRadius::same(theme::RADIUS_MARK as u8), fill);
    let pos = Pos2::new(
        tag.left() + theme::TIMELINE_TAG_PAD_X,
        tag.center().y - g.size().y / 2.0,
    );
    ui.painter().galley(pos, g, ink);
    tag
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    In,
    Out,
}

impl Point {
    fn label(self) -> &'static str {
        match self {
            Point::In => labels::IN,
            Point::Out => labels::OUT,
        }
    }

    fn help(self) -> &'static str {
        match self {
            Point::In => labels::HELP_CAP_IN,
            Point::Out => labels::HELP_CAP_OUT,
        }
    }
}

/// A cap that the pointer holds.
#[derive(Clone, Copy, Debug)]
struct CapDrag {
    point: Point,
    /// Where the playhead was at the press. A drag is a scrub, and the lift puts it back.
    origin: f64,
    /// Pointer x minus the point's x at the press, so the cap does not jump to the pointer.
    grab: f32,
}

/// The point's x and its cap. IN grows right of its point and OUT left of it, so both stay inside the band.
fn cap_geometry(
    ui: &Ui,
    band: Rect,
    track: Rect,
    range: &Range,
    duration: f64,
    point: Point,
) -> (f32, Rect) {
    let width = ui
        .painter()
        .layout_no_wrap(
            point.label().to_owned(),
            font(&theme::CAP),
            theme::now().text_on_accent,
        )
        .size()
        .x
        + 2.0 * theme::TIMELINE_CAP_PAD_X;
    let size = Vec2::new(width, theme::TIMELINE_CAP_HEIGHT);
    match point {
        Point::In => {
            let x = x_at(track, range.start(), duration);
            (x, Rect::from_min_size(Pos2::new(x, band.top()), size))
        }
        Point::Out => {
            let x = x_at(track, range.end(duration), duration);
            (
                x,
                Rect::from_min_size(Pos2::new(x - width, band.top()), size),
            )
        }
    }
}

/// The nearest frame, so a cap moves one frame at a time. A file with no rate moves freely.
fn snap_to_frame(t: &Transport, seconds: f64) -> f64 {
    match t.frame_rate.filter(|r| r.is_finite() && *r >= 1.0) {
        // A cap at the start of the file stays there, off the grid of a late picture.
        Some(rate) => (t.first_frame + ((seconds - t.first_frame) * rate).round() / rate).max(0.0),
        None => seconds,
    }
}

/// Press and drag on the two caps. A drag sets the point at each step and scrubs, so
/// the picture follows; the lift seeks back to where the playhead was. Returns true while a cap is held.
fn caps_input(ui: &mut Ui, cx: &mut Cx, band: Rect, track: Rect, duration: f64) -> bool {
    let id = ui.scope_id().with("cap_drag");
    let mut drag: Option<CapDrag> = ui.data(|d| d.get_temp::<Option<CapDrag>>(id)).flatten();
    let range = cx.vm.range;
    let t = &cx.vm.transport;
    let step = t
        .frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .map_or(0.001, |r| 1.0 / r);
    for point in [Point::In, Point::Out] {
        let (x, rect) = cap_geometry(ui, band, track, &range, duration, point);
        let response = ui.interact(
            rect,
            ui.scope_id().with(("cap", point.label())),
            Sense::click_and_drag(),
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            drag = Some(CapDrag {
                point,
                origin: t.position,
                grab: origin.x - x,
            });
        }
        if response.dragged()
            && let Some(d) = drag.filter(|d| d.point == point)
            && let Some(p) = response.interact_pointer_pos()
        {
            let raw = snap_to_frame(t, seconds_at(track, p.x - d.grab, duration));
            let seconds = raw.clamp(step, (duration - step).max(step));
            // The far end of the file is the resting place of the point, which is no point.
            let at_rest = match point {
                Point::In => raw < step,
                Point::Out => raw > duration - step,
            };
            if cx.view.scrub.map(|s| s.last) != Some(seconds) {
                cx.actions.push(match (point, at_rest) {
                    (Point::In, true) => Action::ClearIn,
                    (Point::Out, true) => Action::ClearOut,
                    (Point::In, false) => Action::SetIn(seconds),
                    (Point::Out, false) => Action::SetOut(seconds),
                });
                cx.actions.push(Action::Scrub(seconds));
                cx.view.scrub = Some(Scrub {
                    last: seconds,
                    moved: true,
                });
            }
        }
        if response.drag_stopped()
            && let Some(d) = drag.filter(|d| d.point == point)
        {
            cx.actions.push(Action::SeekTo(d.origin));
            note_seek(ui.ctx(), d.origin);
            cx.view.scrub = None;
            drag = None;
        }
        // A press opens the field at once; a second press leaves it open. The X resets.
        if response.clicked() && cx.view.cap_field.as_ref().is_none_or(|f| f.point != point) {
            cx.view.cap_field = Some(CapField::new(&cx.vm.transport, &range, duration, point));
        }
        response.on_hover_text(point.help());
    }
    // The lift can come while this timeline is not drawn (fullscreen), so no cap reports it.
    if !ui.input(|i| i.pointer.primary_down()) {
        drag = None;
    }
    ui.data_mut(|d| d.insert_temp(id, drag));
    drag.is_some()
}

/// Why a typed IN or OUT is refused. The field shows the label and stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotATimecode,
    BeforeFile,
    PastEnd,
    AfterOut,
    BeforeIn,
}

impl Refusal {
    pub fn label(self) -> &'static str {
        match self {
            Refusal::NotATimecode => labels::NOT_A_TIMECODE,
            Refusal::BeforeFile => labels::BEFORE_FILE,
            Refusal::PastEnd => labels::PAST_END,
            Refusal::AfterOut => labels::AFTER_OUT,
            Refusal::BeforeIn => labels::BEFORE_IN,
        }
    }
}

/// The open timecode field of one cap.
#[derive(Clone, Debug, PartialEq)]
pub struct CapField {
    pub point: Point,
    pub text: String,
    pub error: Option<Refusal>,
    /// The first frame of the field selects its text.
    select_all: bool,
}

impl CapField {
    /// Filled with the timecode of the point as it is now.
    pub fn new(t: &Transport, range: &Range, duration: f64, point: Point) -> Self {
        let at = match point {
            Point::In => range.start(),
            Point::Out => range.end(duration),
        };
        Self {
            point,
            text: timecode_at(t, at).trim_start_matches('~').to_owned(),
            error: None,
            select_all: true,
        }
    }
}

fn frame_step(t: &Transport) -> f64 {
    t.frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .map_or(0.001, |r| 1.0 / r)
}

/// The time that a typed value names. A timecode with fewer than four fields takes its missing
/// leading fields from the point's current timecode, so `12:05` changes only seconds and frames.
/// `+N` and `Nf` are frames from the start of the file. Without a frame rate or a timecode, the
/// field takes `SS`, `MM:SS` or `HH:MM:SS`, with an optional `.mmm` on the seconds.
fn typed_seconds(t: &Transport, current: f64, text: &str) -> Result<f64, Refusal> {
    let text = text.trim();
    let digits = |s: &str, max: usize| {
        (!s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    let rate = t.frame_rate.filter(|r| r.is_finite() && *r >= 1.0);
    let anchor = rate.zip(parse_timecode(&t.timecode));
    let Some((rate, _)) = anchor else {
        let mut parts: Vec<&str> = text.split(':').collect();
        let (secs, millis) = match parts
            .pop()
            .and_then(|s| s.split_once('.').or(Some((s, ""))))
        {
            Some((s, m)) => (s, m),
            None => return Err(Refusal::NotATimecode),
        };
        if parts.len() > 2 || (!millis.is_empty() && millis.len() > 3) {
            return Err(Refusal::NotATimecode);
        }
        let mut total = digits(secs, 2).ok_or(Refusal::NotATimecode)? as f64;
        if !millis.is_empty() {
            total += digits(millis, 3).ok_or(Refusal::NotATimecode)? as f64
                / 10f64.powi(millis.len() as i32);
        }
        for (i, p) in parts.iter().rev().enumerate() {
            total += digits(p, 2).ok_or(Refusal::NotATimecode)? as f64 * 60f64.powi(i as i32 + 1);
        }
        return Ok(total);
    };
    let nominal = rate.round() as u64;
    let drop = if t.drop_frame && nominal.is_multiple_of(30) {
        nominal / 15
    } else {
        0
    };
    let target = if let Some(n) = text.strip_prefix('+') {
        digits(n, 9).ok_or(Refusal::NotATimecode)?
    } else if let Some(n) = text.strip_suffix(['f', 'F']) {
        digits(n, 9).ok_or(Refusal::NotATimecode)?
    } else {
        let parts: Vec<&str> = text.split([':', ';', '.']).collect();
        if !(2..=4).contains(&parts.len()) {
            return Err(Refusal::NotATimecode);
        }
        let base = parse_timecode(&timecode_at(t, current)).ok_or(Refusal::NotATimecode)?;
        let mut fields = base;
        let skip = 4 - parts.len();
        for (slot, p) in fields[skip..].iter_mut().zip(&parts) {
            *slot = digits(p, 3).ok_or(Refusal::NotATimecode)?;
        }
        let n = to_frames(fields, nominal, drop);
        // A field out of range or a number that drop-frame skips does not come back as typed.
        if parse_timecode(&from_frames(n, nominal, drop)) != Some(fields) {
            return Err(Refusal::NotATimecode);
        }
        n
    };
    // Timecode count of frame index 0, so a typed timecode does not depend on the play position.
    let grid = Frames::of(t).ok_or(Refusal::NotATimecode)?;
    let first = grid.start.unwrap_or(0);
    let index = if text.starts_with('+') || text.ends_with(['f', 'F']) || t.timecode_not_set {
        target as i64
    } else {
        let mut index = target as i64 - first;
        // In a file that crosses midnight, a value below the start can be on the next day. One
        // that is in neither part of the file belongs to the end that it is nearer to.
        let day = day_frames(nominal, drop);
        let last = grid.place(t.duration).round() as i64 - 1;
        if index < 0 && first + last >= day && index + day - last <= -index {
            index += day;
        }
        index
    };
    if index < 0 {
        return Err(Refusal::BeforeFile);
    }
    Ok(grid.seconds_of(index))
}

/// The action that a typed value gives for `point`, or why it does not. A value at the resting
/// place of the point clears it, as a drag to that end does.
pub fn parse_point(
    t: &Transport,
    range: &Range,
    point: Point,
    text: &str,
) -> Result<Action, Refusal> {
    let duration = t.duration;
    let step = frame_step(t);
    let eps = step * 0.01;
    let current = match point {
        Point::In => range.start(),
        Point::Out => range.end(duration),
    };
    let seconds = typed_seconds(t, current, text)?;
    if seconds < -eps {
        return Err(Refusal::BeforeFile);
    }
    match point {
        Point::In => {
            if seconds > duration - step + eps {
                return Err(Refusal::PastEnd);
            }
            if seconds < step - eps {
                return Ok(Action::ClearIn);
            }
            if range.out_point.is_some_and(|o| seconds >= o - eps) {
                return Err(Refusal::AfterOut);
            }
            Ok(Action::SetIn(seconds))
        }
        Point::Out => {
            if seconds > duration + eps {
                return Err(Refusal::PastEnd);
            }
            if seconds < step - eps {
                return Err(Refusal::BeforeFile);
            }
            if seconds > duration - step + eps {
                return Ok(Action::ClearOut);
            }
            if range.in_point.is_some_and(|i| seconds <= i + eps) {
                return Err(Refusal::BeforeIn);
            }
            Ok(Action::SetOut(seconds))
        }
    }
}

/// The open field, over the picture by the cap like the hover tag. Return sets the point and
/// closes it; a press outside closes it. Escape is in `shell::close_topmost`.
fn cap_field(ui: &mut Ui, cx: &mut Cx, band: Rect, track: Rect, duration: f64) {
    let Some(mut field) = cx.view.cap_field.take() else {
        return;
    };
    let (x, cap) = cap_geometry(ui, band, track, &cx.vm.range, duration, field.point);
    let edit_id = ui.scope_id().with("cap_field_edit");
    let text_font = font(&theme::TIMELINE_HOVER_TEXT);
    let ink = if field.error.is_some() {
        theme::now().status_warn
    } else {
        theme::now().text
    };
    let sample = ui
        .painter()
        .layout_no_wrap("00:00:00;00".to_owned(), text_font.clone(), ink)
        .size()
        .x;
    let below = opens_below(ui.ctx(), band);
    let align = match (field.point, below) {
        (Point::In, false) => egui::Align2::LEFT_BOTTOM,
        (Point::Out, false) => egui::Align2::RIGHT_BOTTOM,
        (Point::In, true) => egui::Align2::LEFT_TOP,
        (Point::Out, true) => egui::Align2::RIGHT_TOP,
    };
    let edge = if below {
        band.bottom() + TIP_GAP
    } else {
        band.top() - TIP_GAP
    };
    let border = if field.error.is_some() {
        theme::now().status_warn
    } else {
        theme::now().accent
    };
    let mut done = None;
    let area = egui::Area::new(ui.scope_id().with("cap_field"))
        .order(Order::Foreground)
        .pivot(align)
        .fixed_pos(Pos2::new(x, edge))
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::now().surface_base)
                .stroke(Stroke::new(theme::STROKE, border))
                .corner_radius(CornerRadius::same(theme::RADIUS_MARK as u8))
                .inner_margin(egui::Margin::symmetric(theme::TIMELINE_TAG_PAD_X as i8, 0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(theme::TIMELINE_HOVER_TAG_HEIGHT);
                        ui.label(
                            egui::RichText::new(field.point.label())
                                .font(font(&theme::CAP))
                                .color(theme::now().text_muted),
                        );
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut field.text)
                                .id(edit_id)
                                .font(text_font.clone())
                                .text_color(ink)
                                .frame(egui::Frame::NONE)
                                .desired_width(sample),
                        );
                        // After the first frame with focus: egui resets the cursor when the field takes it.
                        if field.select_all && edit.has_focus() {
                            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), edit_id)
                                .unwrap_or_default();
                            let end = field.text.chars().count();
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(end),
                                )));
                            state.store(ui.ctx(), edit_id);
                            field.select_all = false;
                            ui.ctx().request_repaint();
                        }
                        if edit.changed() {
                            field.error = None;
                        }
                        if let Some(why) = field.error {
                            ui.label(
                                egui::RichText::new(why.label())
                                    .font(font(&theme::CAP))
                                    .color(theme::now().status_warn),
                            );
                        }
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            match parse_point(
                                &cx.vm.transport,
                                &cx.vm.range,
                                field.point,
                                &field.text,
                            ) {
                                Ok(action) => done = Some(action),
                                Err(why) => field.error = Some(why),
                            }
                        }
                        // Return gives up the focus, and a refusal keeps the field open.
                        if !edit.has_focus() {
                            edit.request_focus();
                        }
                    });
                });
        });
    let outside = ui.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p) && !cap.contains(p))
    });
    if let Some(action) = done {
        cx.actions.push(action);
    } else if !outside {
        cx.view.cap_field = Some(field);
    }
}

/// The track outside the range is darker. Drawn over the played part and under the ruler.
fn paint_outside(ui: &Ui, track: Rect, range: &Range, duration: f64) {
    if !range.is_set() {
        return;
    }
    let radius = theme::RADIUS_CONTROL as u8;
    let (a, b) = (
        x_at(track, range.start(), duration),
        x_at(track, range.end(duration), duration),
    );
    let side = |left: f32, right: f32, corners: CornerRadius| {
        if right > left {
            let r = Rect::from_min_max(
                Pos2::new(left, track.top()),
                Pos2::new(right, track.bottom()),
            );
            ui.painter()
                .rect_filled(r, corners, theme::AP_TIMELINE_OUTSIDE);
        }
    };
    side(
        track.left(),
        a,
        CornerRadius {
            nw: radius,
            sw: radius,
            ..CornerRadius::ZERO
        },
    );
    side(
        b,
        track.right(),
        CornerRadius {
            ne: radius,
            se: radius,
            ..CornerRadius::ZERO
        },
    );
}

/// The lines at the points, the line that joins them, and the caps. A cap under a tag is left out,
/// so the strip above the track never holds two things in one place.
fn paint_caps(ui: &Ui, band: Rect, track: Rect, range: &Range, duration: f64, tags: &[Rect]) {
    let painter = ui.painter();
    let set = range.is_set();
    let w = theme::TIMELINE_RANGE_WIDTH;
    let (a, b) = (
        x_at(track, range.start(), duration),
        x_at(track, range.end(duration), duration),
    );
    if set {
        let down = |left: f32| {
            Rect::from_min_max(
                Pos2::new(left, band.top()),
                Pos2::new(left + w, track.bottom()),
            )
        };
        painter.rect_filled(down(a), 0.0, theme::now().accent);
        painter.rect_filled(down(b - w), 0.0, theme::now().accent);
        let join = Rect::from_min_max(Pos2::new(a, track.top() - w), Pos2::new(b, track.top()));
        painter.rect_filled(join, 0.0, theme::now().accent);
    }
    let fill = if set {
        theme::now().accent
    } else {
        theme::now().text_disabled
    };
    let radius = theme::RADIUS_MARK as u8;
    for point in [Point::In, Point::Out] {
        let (_, rect) = cap_geometry(ui, band, track, range, duration, point);
        if tags.iter().any(|t| t.intersects(rect)) {
            continue;
        }
        let corners = match point {
            Point::In => CornerRadius {
                ne: radius,
                se: radius,
                ..CornerRadius::ZERO
            },
            Point::Out => CornerRadius {
                nw: radius,
                sw: radius,
                ..CornerRadius::ZERO
            },
        };
        painter.rect_filled(rect, corners, fill);
        let g = painter.layout_no_wrap(
            point.label().to_owned(),
            font(&theme::CAP),
            theme::now().text_on_accent,
        );
        painter.galley(
            rect.center() - g.size() / 2.0,
            g,
            theme::now().text_on_accent,
        );
    }
}

pub fn x_at(track: Rect, seconds: f64, duration: f64) -> f32 {
    if duration <= 0.0 {
        return track.left();
    }
    track.left() + (seconds / duration).clamp(0.0, 1.0) as f32 * track.width()
}

fn seconds_at(track: Rect, x: f32, duration: f64) -> f64 {
    let fraction = ((x - track.left()) / track.width()).clamp(0.0, 1.0);
    f64::from(fraction) * duration
}

/// The drawn marks and what they were placed from. The timeline can move and change size, so the
/// track is a part of it.
struct MarkCache {
    track: Rect,
    duration: f64,
    /// Kind, start and end of each event. Without events, the marks of the view model.
    events: Vec<(EventKind, f64, Option<f64>)>,
    marks: Vec<Mark>,
    boxes: Vec<MarkBox>,
}

impl MarkCache {
    /// Compares in place, with no copy.
    fn holds(&self, track: Rect, duration: f64, vm: &ViewModel) -> bool {
        self.track == track
            && self.duration == duration
            && self.events.len() == vm.events.len()
            && self
                .events
                .iter()
                .zip(&vm.events)
                .all(|(a, e)| *a == (e.kind, e.start, e.end))
            && (!vm.events.is_empty() || self.marks == vm.marks)
    }
}

/// The boxes of `mark_boxes`, from the last frame while the events and the track are the same.
fn cached_marks(ui: &Ui, track: Rect, duration: f64, vm: &ViewModel) -> Arc<MarkCache> {
    let id = ui.scope_id().with("mark_boxes");
    if let Some(cache) = ui.data(|d| d.get_temp::<Arc<MarkCache>>(id))
        && cache.holds(track, duration, vm)
    {
        return cache;
    }
    let cache = Arc::new(MarkCache {
        track,
        duration,
        events: vm.events.iter().map(|e| (e.kind, e.start, e.end)).collect(),
        marks: if vm.events.is_empty() {
            vm.marks.clone()
        } else {
            Vec::new()
        },
        boxes: mark_boxes(track, duration, vm),
    });
    ui.data_mut(|d| d.insert_temp(id, cache.clone()));
    cache
}

/// One drawn fault mark. `event` indexes `vm.events`; a mark with no event has no hover box.
struct MarkBox {
    rect: Rect,
    level: Level,
    start: f64,
    event: Option<usize>,
}

/// The marks of the file, cautions first so that a warning draws over them.
fn mark_boxes(track: Rect, duration: f64, vm: &ViewModel) -> Vec<MarkBox> {
    let min = theme::TIMELINE_MARK_MIN_WIDTH;
    let place = |start: f64, end: f64| {
        let (x0, x1) = (x_at(track, start, duration), x_at(track, end, duration));
        // A span under the minimum is centered on its time, so a one frame fault sits on its frame.
        let (left, width) = if x1 - x0 < min {
            (x0 - min / 2.0, min)
        } else {
            (x0, x1 - x0)
        };
        let left = left.min(track.right() - width).max(track.left());
        Rect::from_min_size(
            Pos2::new(left, track.top()),
            Vec2::new(width, theme::TIMELINE_MARK_HEIGHT),
        )
    };
    let mut out: Vec<MarkBox> = if vm.events.is_empty() {
        vm.marks
            .iter()
            .map(|m| MarkBox {
                rect: place(m.seconds, m.seconds),
                level: m.level,
                start: m.seconds,
                event: None,
            })
            .collect()
    } else {
        vm.events
            .iter()
            .enumerate()
            // A player drop is not a fault of the file, so it leaves no mark.
            .filter(|(_, e)| e.level() != Level::Info)
            .map(|(i, e)| MarkBox {
                rect: place(e.start, e.end.unwrap_or(e.start)),
                level: e.level(),
                start: e.start,
                event: Some(i),
            })
            .collect()
    };
    out.sort_by_key(|m| m.level == Level::Warning);
    out
}

fn event_key(e: &FaultEvent) -> EventKey {
    EventKey {
        kind: e.kind,
        channels: e.data.channels.clone(),
    }
}

/// Whether `e` belongs to the sidebar entry of `key`.
fn has_key(e: &FaultEvent, key: &EventKey) -> bool {
    e.kind == key.kind && e.data.channels == key.channels
}

/// The lines of the hover box for one event: kind, data and time or range.
fn tip_lines(vm: &ViewModel, e: &FaultEvent) -> Vec<(String, bool)> {
    let o = Occurrence {
        kind: e.kind,
        channels: e.data.channels.clone(),
        count: 1,
        first_start: e.start,
        first_end: e.end,
        peak_db: e.data.peak_db,
        frames: e.data.frames,
    };
    let entry = occurrence_entry(vm, &o);
    let mut data = entry.data;
    // The sidebar groups events and leaves the frames out of a clip; one mark can say them.
    if matches!(e.kind, EventKind::Clip | EventKind::TruePeak)
        && let Some(f) = e.data.frames
    {
        let frames = labels::frames_count(f);
        data = Some(match data {
            Some(d) => format!("{d}{}{frames}", labels::SEPARATOR),
            None => frames,
        });
    }
    let time = match entry.to {
        Some(to) => format!("{} {to}", entry.time.unwrap_or_default()),
        None => entry.time.unwrap_or_default(),
    };
    let mut out = vec![(entry.kind, true)];
    out.extend(data.map(|d| (d, false)));
    out.push((time, false));
    out
}

/// The box by the band: one block for each mark under the pointer, warnings first.
fn paint_tip(ui: &Ui, vm: &ViewModel, band: Rect, pointer_x: f32, hits: &[usize]) {
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, ui.scope_id().with("mark_tip")));
    let pad = theme::SPACE_4;
    let bar = theme::ALARM_LEVEL_BAR_WIDTH;
    let mut blocks = Vec::new();
    for &i in hits {
        let e = &vm.events[i];
        let lines: Vec<_> = tip_lines(vm, e)
            .into_iter()
            .map(|(text, head)| {
                let (token, color) = if head {
                    (&theme::LABEL, theme::now().text)
                } else {
                    (&theme::METER_SCALE, theme::now().text_muted)
                };
                painter.layout_no_wrap(text, font(token), color)
            })
            .collect();
        blocks.push((e.level(), lines));
    }
    let text_w = blocks
        .iter()
        .flat_map(|(_, l)| l.iter().map(|g| g.size().x))
        .fold(0.0, f32::max);
    let block_h = |lines: &[std::sync::Arc<egui::Galley>]| -> f32 {
        lines.iter().map(|g| g.size().y).sum::<f32>() + 2.0 * theme::SPACE_3
    };
    let width = bar + pad + text_w + pad;
    let height: f32 = blocks.iter().map(|(_, l)| block_h(l)).sum::<f32>()
        + theme::SPACE_2 * blocks.len().saturating_sub(1) as f32;
    let screen = ui.ctx().content_rect();
    let left = (pointer_x - width / 2.0)
        .min(screen.right() - theme::MENU_EDGE_MARGIN - width)
        .max(screen.left() + theme::MENU_EDGE_MARGIN);
    let top = if opens_below(ui.ctx(), band) {
        (band.bottom() + TIP_GAP).min(screen.bottom() - theme::MENU_EDGE_MARGIN - height)
    } else {
        (band.top() - TIP_GAP - height).max(screen.top() + theme::MENU_EDGE_MARGIN)
    };
    let outer = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));
    let radius = CornerRadius::same(theme::RADIUS_PANEL as u8);
    painter.add(theme::now().overlay_shadow().as_shape(outer, radius));
    painter.rect_filled(outer, radius, theme::now().surface_overlay);
    let mut y = top;
    for (level, lines) in blocks {
        let h = block_h(&lines);
        let color = match level {
            Level::Info => theme::now().text_muted,
            Level::Caution => theme::now().lamp_warn,
            Level::Warning => theme::now().lamp_error,
        };
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(left, y), Vec2::new(bar, h)),
            0.0,
            color,
        );
        let mut ty = y + theme::SPACE_3;
        for g in lines {
            let gh = g.size().y;
            painter.galley(Pos2::new(left + bar + pad, ty), g, theme::now().text);
            ty += gh;
        }
        y += h + theme::SPACE_2;
    }
    crate::widgets::border(&painter, outer, radius, theme::now().shadow_rim);
}

/// The time under the pointer, large, over the picture by the band: a tag in the strip is too
/// small to read at a glance.
fn paint_hover_tag(ui: &Ui, band: Rect, x: f32, text: String) {
    let painter = ui.ctx().layer_painter(LayerId::new(
        Order::Tooltip,
        ui.scope_id().with("hover_tag"),
    ));
    let g = painter.layout_no_wrap(text, font(&theme::TIMELINE_HOVER_TEXT), theme::now().text);
    let w = g.size().x + 2.0 * theme::TIMELINE_TAG_PAD_X;
    let screen = ui.ctx().content_rect();
    let left = (x - w / 2.0)
        .min(screen.right() - theme::MENU_EDGE_MARGIN - w)
        .max(screen.left() + theme::MENU_EDGE_MARGIN);
    let top = if opens_below(ui.ctx(), band) {
        band.bottom() + TIP_GAP
    } else {
        band.top() - TIP_GAP - theme::TIMELINE_HOVER_TAG_HEIGHT
    };
    let tag = Rect::from_min_size(
        Pos2::new(left, top),
        Vec2::new(w, theme::TIMELINE_HOVER_TAG_HEIGHT),
    );
    let radius = CornerRadius::same(theme::RADIUS_MARK as u8);
    painter.rect_filled(tag, radius, theme::now().surface_base);
    crate::widgets::border(&painter, tag, radius, theme::now().edge);
    let pos = Pos2::new(
        tag.left() + theme::TIMELINE_TAG_PAD_X,
        tag.center().y - g.size().y / 2.0,
    );
    painter.galley(pos, g, theme::now().text);
}

/// The hit area of a reset X: the glyph box of a button, a sure target at any display scale.
const RESET_HIT: f32 = theme::BUTTON_GLYPH_BOX;

/// The hit area of the reset X of each set point. IN's X sits right of the IN cap and OUT's X
/// left of the OUT cap, so each moves with its flag. When the two would meet between the caps,
/// they go outside, each on the side of its own cap. An X with no room there, inside the band and
/// off both caps and the other X, takes the next free place.
fn reset_geometry(
    ui: &Ui,
    band: Rect,
    track: Rect,
    range: &Range,
    duration: f64,
) -> Vec<(Point, Rect)> {
    let (_, in_cap) = cap_geometry(ui, band, track, range, duration, Point::In);
    let (_, out_cap) = cap_geometry(ui, band, track, range, duration, Point::Out);
    let at = |center: f32| {
        Rect::from_min_size(
            Pos2::new(center - RESET_HIT / 2.0, band.top()),
            Vec2::splat(RESET_HIT),
        )
    };
    // One stroke apart, so an X never touches a cap or the other X.
    let off = theme::STROKE + RESET_HIT / 2.0;
    let next = RESET_HIT + theme::STROKE;
    let left = in_cap.left().min(out_cap.left()) - off;
    let right = in_cap.right().max(out_cap.right()) + off;
    let close = in_cap.right() + off + RESET_HIT / 2.0 > out_cap.left() - off - RESET_HIT / 2.0;
    // A range narrower than the caps puts the OUT cap left of the IN cap.
    let crossed = in_cap.center().x > out_cap.center().x;
    // Places in order of choice. The last ones are for caps that crowd an end of the band.
    let in_places = if crossed {
        [right, left, right + next, left - next, right]
    } else if close {
        [left, in_cap.right() + off, right, right + next, left - next]
    } else {
        [in_cap.right() + off, left, right, right + next, left - next]
    };
    let out_places = if crossed {
        [left, right, left - next, right + next, left]
    } else if close {
        [right, out_cap.left() - off, left, left - next, right + next]
    } else {
        [out_cap.left() - off, right, left, left - next, right + next]
    };
    // An X under the PLAYBACK grip could not be pressed.
    let first = band.left() + PLAYBACK_GRIP_END;
    let mut out: Vec<(Point, Rect)> = Vec::new();
    for (point, set, places) in [
        (Point::In, range.in_point.is_some(), in_places),
        (Point::Out, range.out_point.is_some(), out_places),
    ] {
        if !set {
            continue;
        }
        let free = |r: &Rect| {
            r.left() >= first
                && r.right() <= band.right()
                && !r.intersects(in_cap)
                && !r.intersects(out_cap)
                && out.iter().all(|(_, o)| !o.intersects(*r))
        };
        let rect = places
            .iter()
            .map(|c| at(*c))
            .find(|r| free(r))
            .unwrap_or_else(|| {
                let r = at(places[0]);
                r.translate(Vec2::new(
                    (first - r.left()).max(0.0) - (r.right() - band.right()).max(0.0),
                    0.0,
                ))
            });
        out.push((point, rect));
    }
    out
}

/// The key that resets `point`.
fn reset_key(point: Point) -> String {
    let alt = labels::alt_modifier();
    let key = match point {
        Point::In => labels::KEY_I,
        Point::Out => labels::KEY_O,
    };
    labels::shortcut(&[alt, key])
}

/// A button with an X beside each set flag, filled as its cap. A press resets that point. A button
/// under a tag is left out, as its cap is.
fn reset_marks(ui: &mut Ui, cx: &mut Cx, band: Rect, track: Rect, duration: f64, tags: &[Rect]) {
    let enabled = ui.is_enabled();
    for (point, hit) in reset_geometry(ui, band, track, &cx.vm.range, duration) {
        let (label, action) = match point {
            Point::In => (labels::RESET_IN, Action::ClearIn),
            Point::Out => (labels::RESET_OUT, Action::ClearOut),
        };
        // Only the strip is painted: the hit area below it lies over the fault marks.
        let chip = Rect::from_min_size(hit.min, Vec2::new(hit.width(), theme::TIMELINE_CAP_HEIGHT));
        if tags.iter().any(|t| t.intersects(chip)) {
            continue;
        }
        let response =
            enabled.then(|| ui.interact(hit, ui.scope_id().with(("reset", label)), Sense::click()));
        let hovered = response.as_ref().is_some_and(|r| r.hovered());
        let fill = if hovered {
            theme::now().accent_hover
        } else {
            theme::now().accent
        };
        let painter = ui.painter();
        painter.rect_filled(chip, CornerRadius::same(theme::RADIUS_MARK as u8), fill);
        let icon = Rect::from_center_size(chip.center(), Vec2::splat(theme::TIMELINE_RESET_ICON));
        let stroke = Stroke::new(theme::STROKE_THICK, theme::now().text_on_accent);
        painter.line_segment([icon.left_top(), icon.right_bottom()], stroke);
        painter.line_segment([icon.left_bottom(), icon.right_top()], stroke);
        let Some(response) = response else {
            continue;
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            cx.view.cap_field = None;
            cx.actions.push(action);
        }
        response.on_hover_text(format!("{label} ({})", reset_key(point)));
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    show_with(ui, cx, rect, false);
}

/// As `show`; `compact` drops the to-end readout (see `track_rect_with`).
pub fn show_with(ui: &mut Ui, cx: &mut Cx, rect: Rect, compact: bool) {
    // In live mode the band holds the input bar instead.
    if cx.vm.session == Session::Live {
        live_bar::show(ui, cx, rect);
        return;
    }
    let track = track_rect_with(rect, compact);
    let duration = cx.vm.transport.duration;
    let has_file = duration > 0.0 && duration.is_finite();
    let cache = has_file.then(|| cached_marks(ui, track, duration, cx.vm));
    let boxes: &[MarkBox] = cache.as_ref().map_or(&[], |c| &c.boxes);

    // Input first, so this frame already draws the scrub it starts.
    let mut hover = None;
    let mut hits: Vec<usize> = Vec::new();
    if !has_file || !ui.is_enabled() {
        cx.view.cap_field = None;
    }
    let capped = has_file && ui.is_enabled() && caps_input(ui, cx, rect, track, duration);
    if has_file && ui.is_enabled() {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let on_reset = pointer.is_some_and(|p| {
            reset_geometry(ui, rect, track, &cx.vm.range, duration)
                .iter()
                .any(|(_, r)| r.contains(p))
        });
        if cx.view.scrub.is_none()
            && !on_reset
            && let Some(p) = pointer
        {
            {
                let mut found: Vec<(bool, f64, usize)> = boxes
                    .iter()
                    .filter(|m| m.rect.expand2(Vec2::new(1.0, 0.0)).contains(p))
                    .filter_map(|m| m.event.map(|i| (m.level == Level::Caution, m.start, i)))
                    .collect();
                // Warnings first, then by time.
                found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
                hits = found.into_iter().map(|f| f.2).collect();
            }
        }
        let press_at = hits.first().map(|&i| cx.vm.events[i].start);
        // egui lets the track drag under a click widget: a press on an X is the X's alone.
        if !capped && !(on_reset && cx.view.scrub.is_none()) {
            let response = interact(ui, cx, track, duration, press_at);
            if cx.view.scrub.is_none() && response.hovered() {
                hover = pointer.map(|p| p.x);
            }
        }
    }
    if let Some(&first) = hits.first() {
        cx.view.hovering_event = Some(event_key(&cx.vm.events[first]));
    }
    let scrub = cx.view.scrub.map(|s| s.last);
    let shown_t = shown_transport(ui.ctx(), &cx.vm.transport);
    let t = &shown_t;
    let shown = scrub.unwrap_or(t.position);

    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    let painter = ui.painter().clone();
    painter.rect_filled(track, radius, theme::now().surface_control);

    let playhead_x = x_at(track, shown, duration);
    let played = Rect::from_min_max(track.min, Pos2::new(playhead_x, track.bottom()));
    if played.width() > 0.0 {
        let left_only = CornerRadius {
            ne: 0,
            se: 0,
            ..radius
        };
        painter.rect_filled(
            played,
            if played.width() >= track.width() {
                radius
            } else {
                left_only
            },
            theme::now().surface_hover,
        );
    }

    if has_file {
        paint_outside(ui, track, &cx.vm.range, duration);
    }
    paint_ticks(ui, track, t);
    if has_file && !compact {
        paint_to_end(ui, rect, track, t, shown);
    }

    for mark in boxes {
        let color = match mark.level {
            Level::Info => theme::now().text_muted,
            Level::Caution => theme::now().lamp_warn,
            Level::Warning => theme::now().lamp_error,
        };
        painter.rect_filled(mark.rect, 0.0, color);
    }
    // Outlines after all fills, so a red mark does not cover the outline of an amber one.
    let linked = cx.view.hovered_event.clone();
    let under = hits.first().map(|&h| event_key(&cx.vm.events[h]));
    for mark in boxes {
        let Some(i) = mark.event else { continue };
        let e = &cx.vm.events[i];
        if [&linked, &under]
            .into_iter()
            .flatten()
            .any(|key| has_key(e, key))
        {
            painter.rect_stroke(
                mark.rect,
                0.0,
                Stroke::new(theme::STROKE, theme::now().accent),
                StrokeKind::Outside,
            );
        }
    }

    if has_file {
        let mut tags = Vec::new();
        if scrub.is_some() {
            let s = playhead_text(t, scrub);
            tags.push(tag_layout(ui, rect, track, playhead_x, s, theme::now().text).0);
        }
        paint_caps(ui, rect, track, &cx.vm.range, duration, &tags);
        reset_marks(ui, cx, rect, track, duration, &tags);
        cap_field(ui, cx, rect, track, duration);
    }

    if let Some(px) = hover {
        let x = px.clamp(track.left(), track.right());
        let line = Rect::from_min_max(
            Pos2::new(x - theme::TIMELINE_HOVER_WIDTH / 2.0, track.top()),
            Pos2::new(x + theme::TIMELINE_HOVER_WIDTH / 2.0, track.bottom()),
        );
        painter.rect_filled(line, 0.0, theme::now().text_muted);
        // A fault box over the same place carries the time of its marks; the big time waits.
        if hits.is_empty() {
            let at = frame_timecode_at(t, seconds_at(track, x, duration));
            paint_hover_tag(ui, rect, x, at);
        }
    }

    // The playhead goes last, so its tag covers the hover tag where they meet. The tag shows only
    // during a scrub: the readout in the transport band says the same number.
    if has_file && scrub.is_some() {
        let s = playhead_text(t, scrub);
        paint_tag(
            ui,
            rect,
            track,
            playhead_x,
            s,
            theme::now().text,
            theme::now().surface_base,
        );
    }
    if has_file {
        let head_top = track.top() - theme::TIMELINE_PLAYHEAD_LEAD;
        let half = theme::TIMELINE_PLAYHEAD_WIDTH / 2.0;
        let head = Rect::from_min_max(
            Pos2::new(playhead_x - half, head_top),
            Pos2::new(
                playhead_x + half,
                track.bottom() + theme::TIMELINE_PLAYHEAD_OVERHANG,
            ),
        );
        painter.rect_filled(head, 0.0, theme::now().text);
    }

    if !hits.is_empty() {
        let x = hover.unwrap_or(rect.center().x);
        paint_tip(ui, cx.vm, rect, x, &hits);
    }
}

/// A press seeks at once, to `press_at` when the pointer is on a mark. Moves while the button is
/// held scrub, and the lift seeks to where it ended.
fn interact(
    ui: &mut Ui,
    cx: &mut Cx,
    track: Rect,
    duration: f64,
    press_at: Option<f64>,
) -> Response {
    let response = ui.interact(
        track,
        ui.scope_id().with("timeline"),
        Sense::click_and_drag(),
    );
    let (pressed, down, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Primary),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
        )
    });
    if pressed && response.hovered() {
        if let Some(pos) = pos {
            let t = press_at.unwrap_or_else(|| seconds_at(track, pos.x, duration));
            cx.actions.push(Action::SeekTo(t));
            note_seek(ui.ctx(), t);
            cx.view.scrub = Some(Scrub {
                last: t,
                moved: false,
            });
        }
        return response;
    }
    let Some(mut scrub) = cx.view.scrub else {
        return response;
    };
    if down {
        if let Some(pos) = pos {
            let t = seconds_at(track, pos.x, duration);
            if t != scrub.last {
                cx.actions.push(Action::Scrub(t));
                scrub = Scrub {
                    last: t,
                    moved: true,
                };
            }
        }
        cx.view.scrub = Some(scrub);
    } else {
        if scrub.moved {
            cx.actions.push(Action::SeekTo(scrub.last));
            note_seek(ui.ctx(), scrub.last);
        }
        cx.view.scrub = None;
    }
    response
}
