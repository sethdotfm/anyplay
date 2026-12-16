//! The timeline of SPEC 7.7: track, played part, ruler, playhead and its scrub tag, hover readout,
//! the to-end readout, and fault marks with their hover box.

use crate::action::Action;
use crate::model::{
    EventKind, FaultEvent, Level, Occurrence, Range, Session, Transport, ViewModel,
};
use crate::panels::alarm_sidebar::occurrence_entry;
use crate::panels::live_bar;
use crate::shell::{Cx, EventKey, Scrub};
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, font};
use crate::{clock, labels};
use egui::{
    Color32, CornerRadius, LayerId, Order, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

/// The mark box floats this far over the band.
const TIP_GAP: f32 = theme::SPACE_2;
/// Most labels under the track. The step is the smallest round one that fits this many.
pub const MAX_TICKS: usize = 8;

/// The 36 px track inside the 52 px band. LOOP and the to-end readout take the right end of the band.
pub fn track_rect(band: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            band.left() + theme::SPACE_5,
            band.top() + theme::TIMELINE_CAP_HEIGHT,
        ),
        Pos2::new(
            band.right()
                - 2.0 * theme::SPACE_5
                - theme::SPACE_3
                - theme::TIMELINE_LOOP_WIDTH
                - theme::TIMELINE_TO_END_WIDTH,
            band.top() + theme::TIMELINE_CAP_HEIGHT + theme::TIMELINE_HEIGHT,
        ),
    )
}

/// LOOP sits between the track and the to-end readout, level with the track.
fn loop_rect(band: Rect, track: Rect) -> Rect {
    let left = track.right() + theme::SPACE_5;
    Rect::from_min_size(
        Pos2::new(left, track.top()),
        Vec2::new(theme::TIMELINE_LOOP_WIDTH, Size::Compact.height()),
    )
    .intersect(band)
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

/// A ruler label: the file timecode at `seconds`, or `HH:MM:SS` when the file has no timecode or
/// no frame rate.
pub fn ruler_label(t: &Transport, seconds: f64) -> String {
    let has_timecode = t
        .frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .zip(parse_timecode(&t.timecode))
        .is_some();
    if has_timecode {
        return timecode_at(t, seconds);
    }
    let s = seconds.max(0.0).round() as u64;
    clock::hms(s)
}

/// The time from `position` to the end with a minus sign, as `HH:MM:SS:FF` when the frame rate is
/// known and `HH:MM:SS` rounded up otherwise.
pub fn to_end_text(t: &Transport, position: f64) -> String {
    let left = (t.duration - position).max(0.0);
    let rate = t.frame_rate.filter(|r| r.is_finite() && *r >= 1.0);
    let body = match rate {
        Some(rate) => {
            let nominal = rate.round() as u64;
            let n = (left * rate).round() as u64;
            let s = n / nominal;
            clock::hms_frames(s, ':', n % nominal)
        }
        None => clock::hms((left - 1e-6).max(0.0).ceil() as u64),
    };
    format!("{}{body}", labels::MINUS)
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

/// The timecode at `seconds` in the file: the play position's timecode moved by the frames
/// between. Without a timecode or a frame rate it is `HH:MM:SS.mmm` of the file.
pub fn timecode_at(t: &Transport, seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    if t.clock_time {
        // Live: `seconds` is a time of day from the one live clock. It wraps at midnight.
        return clock::hms(seconds.rem_euclid(86_400.0) as u64);
    }
    let parsed = t
        .frame_rate
        .filter(|r| r.is_finite() && *r >= 1.0)
        .zip(parse_timecode(&t.timecode));
    let Some((rate, fields)) = parsed else {
        return clock::hms_millis((seconds * 1000.0).round() as u64);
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
    clock::hms_frames(s % (24 * 3600), sep, f)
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
/// the label before it is left out. The step leaves room for the widest label.
fn paint_ticks(ui: &Ui, track: Rect, t: &Transport) {
    let duration = t.duration;
    if !valid(duration) {
        return;
    }
    let painter = ui.painter();
    let widest = painter
        .layout_no_wrap(
            "00:00:00:00".to_owned(),
            font(&theme::METER_SCALE),
            theme::TEXT_MUTED,
        )
        .size()
        .x;
    let room = (track.width() / (widest + theme::SPACE_4)).floor() as usize;
    let step = step_for(duration, room.clamp(2, MAX_TICKS));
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
    for m in minor_times(duration, step) {
        tick(m, theme::TIMELINE_TICK_MINOR_HEIGHT, theme::TEXT_DISABLED);
    }
    // Labels to draw as (x, galley). The label at the end of the file is kept: where it would touch
    // the one before it, that one goes.
    let mut placed: Vec<(f32, std::sync::Arc<egui::Galley>)> = Vec::new();
    for at in major_times(duration, step) {
        // The ends of the track are its rounded edges, so they get a label only.
        if at > 0.0 && at < duration {
            tick(at, theme::TIMELINE_TICK_HEIGHT, theme::TEXT_MUTED);
        }
        let g = painter.layout_no_wrap(
            ruler_label(t, at),
            font(&theme::METER_SCALE),
            theme::TEXT_MUTED,
        );
        let w = g.size().x;
        let x = (x_at(track, at, duration) + theme::SPACE_2)
            .max(track.left() + theme::SPACE_4)
            .min(track.right() - theme::SPACE_4 - w);
        let touches =
            |(px, pg): &(f32, std::sync::Arc<egui::Galley>)| x < px + pg.size().x + theme::SPACE_2;
        if placed.last().is_some_and(touches) {
            if at < duration {
                continue;
            }
            placed.pop();
        }
        placed.push((x, g));
    }
    for (x, g) in placed {
        let y = track.bottom() - theme::TIMELINE_TICK_BOTTOM_PAD - g.size().y;
        painter.galley(Pos2::new(x, y), g, theme::TEXT_MUTED);
    }
}

/// The caption and the time left, in the cell at the right end of the band.
fn paint_to_end(ui: &Ui, band: Rect, track: Rect, t: &Transport, position: f64) {
    let painter = ui.painter();
    let caption = painter.layout_no_wrap(
        labels::TO_END.to_owned(),
        font(&theme::LABEL),
        theme::TEXT_MUTED,
    );
    let value = painter.layout_no_wrap(
        to_end_text(t, position),
        font(&theme::DATA),
        theme::TEXT_MUTED,
    );
    let cell_left = band.right() - theme::SPACE_5 - theme::TIMELINE_TO_END_WIDTH;
    let left = cell_left;
    let top = track.center().y - (caption.size().y + value.size().y) / 2.0;
    let value_top = top + caption.size().y;
    painter.galley(Pos2::new(left, top), caption, theme::TEXT_MUTED);
    painter.galley(Pos2::new(left, value_top), value, theme::TEXT_MUTED);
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
enum Point {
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
            theme::TEXT_ON_ACCENT,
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
        Some(rate) => (seconds * rate).round() / rate,
        None => seconds,
    }
}

/// Press, drag and double click on the two caps. A drag sets the point at each step and scrubs, so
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
            cx.view.scrub = None;
            drag = None;
        }
        let set = match point {
            Point::In => range.in_point.is_some(),
            Point::Out => range.out_point.is_some(),
        };
        if response.double_clicked() && set {
            cx.actions.push(match point {
                Point::In => Action::ClearIn,
                Point::Out => Action::ClearOut,
            });
        }
        response.on_hover_text(point.help());
    }
    ui.data_mut(|d| d.insert_temp(id, drag));
    drag.is_some()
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
        painter.rect_filled(down(a), 0.0, theme::ACCENT);
        painter.rect_filled(down(b - w), 0.0, theme::ACCENT);
        let join = Rect::from_min_max(Pos2::new(a, track.top() - w), Pos2::new(b, track.top()));
        painter.rect_filled(join, 0.0, theme::ACCENT);
    }
    let fill = if set {
        theme::ACCENT
    } else {
        theme::TEXT_DISABLED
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
            theme::TEXT_ON_ACCENT,
        );
        painter.galley(rect.center() - g.size() / 2.0, g, theme::TEXT_ON_ACCENT);
    }
}

fn paint_loop(ui: &mut Ui, cx: &mut Cx, band: Rect, track: Rect) {
    let range = cx.vm.range;
    let hint = labels::shortcut(&[labels::KEY_SHIFT, labels::KEY_L]);
    let pressed = at(ui, loop_rect(band, track), |ui| {
        Button::new(labels::LOOP)
            .size(Size::Compact)
            .width(theme::TIMELINE_LOOP_WIDTH)
            .selected(range.looping())
            .enabled(range.is_set())
            .key_hint(&hint)
            .show(ui)
            .pressed
    });
    if pressed {
        cx.actions.push(Action::ToggleLoop);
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

/// The box over the band: one block for each mark under the pointer, warnings first.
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
                    (&theme::LABEL, theme::TEXT)
                } else {
                    (&theme::METER_SCALE, theme::TEXT_MUTED)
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
    let top = (band.top() - TIP_GAP - height).max(screen.top() + theme::MENU_EDGE_MARGIN);
    let outer = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));
    let radius = CornerRadius::same(theme::RADIUS_PANEL as u8);
    painter.add(theme::OVERLAY_SHADOW.as_shape(outer, radius));
    painter.rect_filled(outer, radius, theme::SURFACE_OVERLAY);
    let mut y = top;
    for (level, lines) in blocks {
        let h = block_h(&lines);
        let color = match level {
            Level::Caution => theme::LAMP_WARN,
            Level::Warning => theme::LAMP_ERROR,
        };
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(left, y), Vec2::new(bar, h)),
            0.0,
            color,
        );
        let mut ty = y + theme::SPACE_3;
        for g in lines {
            let gh = g.size().y;
            painter.galley(Pos2::new(left + bar + pad, ty), g, theme::TEXT);
            ty += gh;
        }
        y += h + theme::SPACE_2;
    }
    crate::widgets::border(&painter, outer, radius, theme::EDGE_HARD);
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
    let boxes = if has_file {
        mark_boxes(track, duration, cx.vm)
    } else {
        Vec::new()
    };

    // Input first, so this frame already draws the scrub it starts.
    let mut hover = None;
    let mut hits: Vec<usize> = Vec::new();
    let capped = has_file && ui.is_enabled() && caps_input(ui, cx, rect, track, duration);
    if has_file && ui.is_enabled() {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if cx.view.scrub.is_none()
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
        if !capped {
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
    let t = &cx.vm.transport;
    let shown = scrub.unwrap_or(t.position);

    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    let painter = ui.painter().clone();
    painter.rect_filled(track, radius, theme::SURFACE_CONTROL);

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
            theme::SURFACE_HOVER,
        );
    }

    if has_file {
        paint_outside(ui, track, &cx.vm.range, duration);
    }
    paint_ticks(ui, track, t);
    if has_file {
        paint_to_end(ui, rect, track, t, shown);
    }

    let linked = cx.view.hovered_event.clone();
    for mark in &boxes {
        let color = match mark.level {
            Level::Caution => theme::LAMP_WARN,
            Level::Warning => theme::LAMP_ERROR,
        };
        painter.rect_filled(mark.rect, 0.0, color);
    }
    // Outlines after all fills, so a red mark does not cover the outline of an amber one.
    for mark in &boxes {
        let Some(i) = mark.event else { continue };
        let key = event_key(&cx.vm.events[i]);
        if Some(&key) == linked.as_ref()
            || hits
                .first()
                .is_some_and(|&h| event_key(&cx.vm.events[h]) == key)
        {
            painter.rect_stroke(
                mark.rect,
                0.0,
                Stroke::new(theme::STROKE, theme::ACCENT),
                StrokeKind::Outside,
            );
        }
    }

    if has_file {
        let mut tags = Vec::new();
        if let Some(px) = hover {
            let x = px.clamp(track.left(), track.right());
            let at = timecode_at(t, seconds_at(track, x, duration));
            tags.push(tag_layout(ui, rect, track, x, at, theme::TEXT).0);
        }
        if scrub.is_some() {
            let s = playhead_text(t, scrub);
            tags.push(tag_layout(ui, rect, track, playhead_x, s, theme::TEXT).0);
        }
        paint_caps(ui, rect, track, &cx.vm.range, duration, &tags);
        paint_loop(ui, cx, rect, track);
    }

    if let Some(px) = hover {
        let x = px.clamp(track.left(), track.right());
        let line = Rect::from_min_max(
            Pos2::new(x - theme::TIMELINE_HOVER_WIDTH / 2.0, track.top()),
            Pos2::new(x + theme::TIMELINE_HOVER_WIDTH / 2.0, track.bottom()),
        );
        painter.rect_filled(line, 0.0, theme::TEXT_MUTED);
        let at = timecode_at(t, seconds_at(track, x, duration));
        paint_tag(ui, rect, track, x, at, theme::SURFACE_BASE, theme::TEXT);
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
            theme::TEXT,
            theme::SURFACE_BASE,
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
        painter.rect_filled(head, 0.0, theme::TEXT);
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
