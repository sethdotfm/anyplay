//! The timeline of SPEC 7.7: track, played part, ruler, playhead and its tag, hover readout,
//! elapsed and remaining, and fault marks.

use crate::action::Action;
use crate::labels;
use crate::model::{Level, Session, Transport};
use crate::panels::live_bar;
use crate::shell::{Cx, Scrub};
use crate::theme::{self, TextToken};
use crate::widgets::font;
use egui::{Color32, CornerRadius, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

const PLAYHEAD_OVERHANG: f32 = 4.0;
/// The shell paints a 1 px divider on the top edge of the band, so the tags start under it.
const TAG_TOP: f32 = 1.0;
const CAP_HALF_WIDTH: f32 = 3.0;
const CAP_HEIGHT: f32 = 4.0;
/// Elapsed and remaining sit between the tags and the tick labels.
const ELAPSED_TOP: f32 = theme::S2 + 2.0;
const MARK_WIDTH: f32 = 3.0;
const MARK_HEIGHT: f32 = 8.0;
/// Most labels under the track. The step is the smallest round one that fits this many.
pub const MAX_TICKS: usize = 8;
const TICK_BOTTOM_PAD: f32 = 3.0;

/// The 40 px track inside the 56 px band.
pub fn track_rect(band: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(band.left() + theme::S3, band.top() + theme::S2),
        Pos2::new(
            band.right() - theme::S3,
            band.top() + theme::S2 + theme::TIMELINE_HEIGHT,
        ),
    )
}

/// Round steps in seconds: 1, 2, 5, 10, 15, 30 s, then minutes, then hours.
const STEPS: [f64; 15] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0,
    21600.0,
];

/// The step between ticks: the smallest round step that gives at most `MAX_TICKS` labels.
pub fn tick_step(duration: f64) -> f64 {
    let fits = |step: f64| ((duration / step).floor() as usize) < MAX_TICKS;
    if let Some(s) = STEPS.iter().copied().find(|s| fits(*s)) {
        return s;
    }
    // Longer than 7 x 6 h: whole multiples of 6 h.
    let mut step = 21600.0;
    while !fits(step) {
        step += 21600.0;
    }
    step
}

/// Ticks at multiples of the step, at their true time, as `MM:SS` or `H:MM:SS` for a file of an
/// hour or more. Every step is a whole second, so no two labels are the same. Empty with no duration.
pub fn ticks(duration: f64) -> Vec<(f64, String)> {
    if duration.is_nan() || duration <= 0.0 || duration.is_infinite() {
        return Vec::new();
    }
    let step = tick_step(duration);
    let hours = duration >= 3600.0;
    (0..)
        .map(|k| k as f64 * step)
        .take_while(|t| *t <= duration)
        .map(|t| (t, clock(t as u64, hours)))
        .collect()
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
    if duration.is_nan() || duration <= 0.0 || duration.is_infinite() {
        return Vec::new();
    }
    let step = tick_step(duration);
    let n = minor_divisions(step);
    let minor = step / f64::from(n);
    (1u32..)
        .map(|k| (k, f64::from(k) * minor))
        .take_while(|(_, t)| *t <= duration)
        .filter(|(k, _)| !k.is_multiple_of(n))
        .map(|(_, t)| t)
        .collect()
}

/// The timecode at `seconds` in the file: the play position's timecode moved by the frames
/// between. Without a timecode or a frame rate it is `HH:MM:SS.mmm` of the file.
pub fn timecode_at(t: &Transport, seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    let parsed = t
        .frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .zip(parse_timecode(&t.timecode));
    let Some((rate, fields)) = parsed else {
        let ms = (seconds * 1000.0).round() as u64;
        let s = ms / 1000;
        return format!(
            "{:02}:{:02}:{:02}.{:03}",
            s / 3600,
            s / 60 % 60,
            s % 60,
            ms % 1000
        );
    };
    let nominal = rate.round() as u64;
    // Drop frame exists only for the 30 and 60 families.
    let drop = if t.drop_frame && nominal.is_multiple_of(30) {
        nominal / 15
    } else {
        0
    };
    let here = to_frames(fields, nominal, drop) as i64;
    let delta = ((seconds - t.position) * rate).round() as i64;
    from_frames((here + delta).max(0) as u64, nominal, drop)
}

/// The frame number at `seconds`, moved from the play position's frame number like the timecode.
fn frame_number_at(t: &Transport, seconds: f64) -> Option<u64> {
    let n = t.frame_number? as i64;
    let delta = t
        .frame_rate
        .map_or(0, |r| ((seconds.max(0.0) - t.position) * r).round() as i64);
    Some((n + delta).max(0) as u64)
}

fn parse_timecode(tc: &str) -> Option<[u64; 4]> {
    let mut out = [0u64; 4];
    let mut parts = tc.split([':', ';', '.', ',']);
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

fn to_frames([h, m, s, f]: [u64; 4], nominal: u64, drop: u64) -> u64 {
    let minutes = h * 60 + m;
    ((h * 3600 + m * 60 + s) * nominal + f).saturating_sub(drop * (minutes - minutes / 10))
}

fn from_frames(mut n: u64, nominal: u64, drop: u64) -> String {
    if drop > 0 {
        let per_ten = nominal * 600 - drop * 9;
        let per_minute = nominal * 60 - drop;
        let (tens, rest) = (n / per_ten, n % per_ten);
        n += drop * 9 * tens;
        if rest > drop {
            n += drop * ((rest - drop) / per_minute);
        }
    }
    let f = n % nominal;
    let s = n / nominal;
    let sep = if drop > 0 { ';' } else { ':' };
    // Timecode wraps at 24 hours.
    format!(
        "{:02}:{:02}:{:02}{sep}{:02}",
        s / 3600 % 24,
        s / 60 % 60,
        s % 60,
        f
    )
}

/// The playhead tag: timecode, then the frame number when known.
fn playhead_text(t: &Transport, scrub: Option<f64>) -> String {
    let (timecode, frame) = match scrub {
        Some(s) => (timecode_at(t, s), frame_number_at(t, s)),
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

/// Major ticks inside the file get a line; minor ticks a shorter one. Each label starts just right
/// of its tick. One that would run past the right edge is pushed back in, and one that would touch
/// the label before it is left out.
fn paint_ticks(ui: &Ui, track: Rect, duration: f64) {
    let painter = ui.painter();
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
    for t in minor_ticks(duration) {
        tick(t, theme::TIMELINE_TICK_MINOR_HEIGHT, theme::TEXT_DISABLED);
    }
    let mut right_of_last = f32::NEG_INFINITY;
    for (t, label) in ticks(duration) {
        // The ends of the track are its rounded edges, so they get a label only.
        if t > 0.0 && t < duration {
            tick(t, theme::TIMELINE_TICK_HEIGHT, theme::TEXT_SECONDARY);
        }
        let g = painter.layout_no_wrap(label, font(&theme::METER_SCALE), theme::TEXT_SECONDARY);
        let w = g.size().x;
        let x = (x_at(track, t, duration) + theme::S1)
            .max(track.left() + theme::S2)
            .min(track.right() - theme::S2 - w);
        if x < right_of_last + theme::S1 {
            continue;
        }
        right_of_last = x + w;
        let y = track.bottom() - TICK_BOTTOM_PAD - g.size().y;
        painter.galley(Pos2::new(x, y), g, theme::TEXT_SECONDARY);
    }
}

fn text(ui: &Ui, pos: Pos2, s: String, token: &TextToken, color: Color32) -> Rect {
    let g = ui.painter().layout_no_wrap(s, font(token), color);
    let r = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color);
    r
}

/// Elapsed at the left end, remaining with a minus sign at the right end, in the tick format.
fn paint_elapsed(ui: &Ui, track: Rect, seconds: f64, duration: f64) {
    let hours = duration >= 3600.0;
    let elapsed = clock(seconds.clamp(0.0, duration) as u64, hours);
    // Rounded up, so it reads zero only at the end.
    let left = (duration - seconds).max(0.0);
    let remaining = format!(
        "{}{}",
        labels::MINUS,
        clock((left - 1e-6).max(0.0).ceil() as u64, hours)
    );
    let y = track.top() + ELAPSED_TOP;
    let token = &theme::METER_SCALE;
    text(
        ui,
        Pos2::new(track.left() + theme::S2, y),
        elapsed,
        token,
        theme::TEXT_SECONDARY,
    );
    let g = ui
        .painter()
        .layout_no_wrap(remaining, font(token), theme::TEXT_SECONDARY);
    let pos = Pos2::new(track.right() - theme::S2 - g.size().x, y);
    ui.painter().galley(pos, g, theme::TEXT_SECONDARY);
}

/// A 16 px tag centered on `x` at the top of the band. It stops at the track ends.
fn paint_tag(
    ui: &Ui,
    band: Rect,
    track: Rect,
    x: f32,
    s: String,
    fill: Color32,
    ink: Color32,
) -> Rect {
    let g = ui
        .painter()
        .layout_no_wrap(s, font(&theme::METER_SCALE), ink);
    let w = g.size().x + 2.0 * theme::TIMELINE_TAG_PAD_X;
    let left = (x - w / 2.0).min(track.right() - w).max(track.left());
    let tag = Rect::from_min_size(
        Pos2::new(left, band.top() + TAG_TOP),
        Vec2::new(w, theme::TIMELINE_TAG_HEIGHT),
    );
    ui.painter()
        .rect_filled(tag, CornerRadius::same(theme::RADIUS_SM as u8), fill);
    let pos = Pos2::new(
        tag.left() + theme::TIMELINE_TAG_PAD_X,
        tag.center().y - g.size().y / 2.0,
    );
    ui.painter().galley(pos, g, ink);
    tag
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

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    // In live mode the band holds the input bar instead.
    if cx.vm.session == Session::Live {
        live_bar::show(ui, cx, rect);
        return;
    }
    let track = track_rect(rect);
    let duration = cx.vm.transport.duration;
    let has_file = duration > 0.0 && duration.is_finite();

    // Input first, so this frame already draws the scrub it starts.
    let mut hover = None;
    if has_file && ui.is_enabled() {
        let response = interact(ui, cx, track, duration);
        if cx.view.scrub.is_none() && response.hovered() {
            hover = ui.input(|i| i.pointer.hover_pos()).map(|p| p.x);
        }
    }
    let scrub = cx.view.scrub.map(|s| s.last);
    let t = &cx.vm.transport;
    let shown = scrub.unwrap_or(t.position);

    let radius = CornerRadius::same(theme::RADIUS_MD as u8);
    let painter = ui.painter().clone();
    painter.rect_filled(track, radius, theme::CONTROL);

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
            theme::CONTROL_HOVER,
        );
    }

    paint_ticks(ui, track, duration);
    if has_file {
        paint_elapsed(ui, track, shown, duration);
    }

    for mark in &cx.vm.marks {
        let x = x_at(track, mark.seconds, duration);
        let color = match mark.level {
            Level::Caution => theme::CAUTION_AMBER,
            Level::Warning => theme::WARNING_RED,
        };
        let r = Rect::from_min_size(
            Pos2::new(x - MARK_WIDTH / 2.0, track.top()),
            Vec2::new(MARK_WIDTH, MARK_HEIGHT),
        );
        painter.rect_filled(r, 0.0, color);
    }

    if let Some(px) = hover {
        let x = px.clamp(track.left(), track.right());
        let line = Rect::from_min_max(
            Pos2::new(x - theme::TIMELINE_HOVER_WIDTH / 2.0, track.top()),
            Pos2::new(x + theme::TIMELINE_HOVER_WIDTH / 2.0, track.bottom()),
        );
        painter.rect_filled(line, 0.0, theme::TEXT_SECONDARY);
        let at = timecode_at(t, seconds_at(track, x, duration));
        paint_tag(ui, rect, track, x, at, theme::WINDOW, theme::TEXT_PRIMARY);
    }

    // The playhead goes last, so its tag covers the hover tag where they meet.
    let tag_bottom = if has_file {
        let s = playhead_text(t, scrub);
        let tag = paint_tag(
            ui,
            rect,
            track,
            playhead_x,
            s,
            theme::TEXT_PRIMARY,
            theme::WINDOW,
        );
        let cap = vec![
            Pos2::new(playhead_x - CAP_HALF_WIDTH, tag.bottom()),
            Pos2::new(playhead_x + CAP_HALF_WIDTH, tag.bottom()),
            Pos2::new(playhead_x, tag.bottom() + CAP_HEIGHT),
        ];
        painter.add(Shape::convex_polygon(
            cap,
            theme::TEXT_PRIMARY,
            Stroke::NONE,
        ));
        tag.bottom()
    } else {
        track.top() - PLAYHEAD_OVERHANG
    };
    let half = theme::TIMELINE_PLAYHEAD_WIDTH / 2.0;
    let head = Rect::from_min_max(
        Pos2::new(playhead_x - half, tag_bottom),
        Pos2::new(playhead_x + half, track.bottom() + PLAYHEAD_OVERHANG),
    );
    painter.rect_filled(head, 0.0, theme::TEXT_PRIMARY);
}

/// A press seeks at once. Moves while the button is held scrub, and the lift seeks to where it ended.
fn interact(ui: &mut Ui, cx: &mut Cx, track: Rect, duration: f64) -> Response {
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
            let t = seconds_at(track, pos.x, duration);
            cx.actions.push(Action::SeekTo(t));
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
        }
        cx.view.scrub = None;
    }
    response
}
