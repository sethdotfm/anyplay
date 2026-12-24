//! The analyze graph of SPEC 7.8 and 8: lines over time with labeled axes, a play-position
//! crosshair and a hover crosshair with the stats at the pointer. It draws the values that exist,
//! so a scan in progress shows a part of it. Grey tokens only: a graph carries no state.
//! The wheel and a pinch zoom the time axis, a drag pans it, and SMOOTH averages the drawn line.

use crate::model::{GraphZoom, Session, Smoothing, Tab};
use crate::panels::picture::{WHEEL_NOTCH_POINTS, WHEEL_STEP};
use crate::panels::timeline::Frames;
use crate::theme;
use crate::widgets::font;
use egui::{
    Align2, Context, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, vec2,
};
use std::sync::Arc;

/// Track lines in turn. All grey.
fn track_colors() -> [egui::Color32; 4] {
    [
        theme::AP_METER_RMS,
        theme::AP_METER_PEAK,
        theme::now().text_muted,
        theme::AP_METER_HOLD,
    ]
}
const LINE_WIDTH: f32 = 1.5;
/// Value gridlines, and time labels, on each axis.
const Y_STEPS: usize = 4;
const X_LABELS: usize = 5;
/// The narrowest zoom: this many seconds or `MIN_POINTS` points across the plot, the wider one.
const MIN_SPAN_S: f64 = 2.0;
const MIN_POINTS: f64 = 20.0;
/// A thinned line stops zooming where one point is this wide, so it never shows blocks the data
/// does not have.
const THINNED_POINT_PX: f64 = 4.0;

/// One line. Point `i` is the value over `start_s + i * step_s` to `start_s + (i + 1) * step_s`.
#[derive(Clone, Debug)]
pub struct Line<'a> {
    /// Shown in the stats, for example "CH 3" or "TRACK 1".
    pub name: String,
    pub start_s: f64,
    pub step_s: f64,
    pub values: &'a [f32],
    /// The scan kept one value for a group of steps (SPEC 8), so the zoom stops sooner.
    pub thinned: bool,
}

impl Line<'_> {
    fn value_at(&self, t: f64) -> Option<f32> {
        if self.step_s <= 0.0 || t < self.start_s {
            return None;
        }
        let i = ((t - self.start_s) / self.step_s).floor() as usize;
        self.values.get(i).copied().filter(|v| v.is_finite())
    }

    fn time_of(&self, i: usize) -> f64 {
        self.start_s + (i as f64 + 0.5) * self.step_s
    }
}

/// The vertical axis.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    /// Shown at the top of the axis, for example "dBFS".
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
}

/// What to draw.
pub struct Graph<'a> {
    pub lines: Vec<Line<'a>>,
    pub axis: Axis,
    /// Seconds of the file. The time axis runs over it, or over a window of it while playing.
    pub duration: f64,
    /// The play position, drawn as its own crosshair.
    pub position: Option<f64>,
    pub playing: bool,
    pub smoothing: Smoothing,
    /// The frame grid of the file. With it the time axis counts frames and shows timecode;
    /// without it (audio only) whole seconds.
    pub frames: Option<Frames>,
}

/// The stats under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Hover {
    pub time: f64,
    pub value: f32,
    pub name: String,
}

pub struct Output {
    pub rect: Rect,
    pub plot: Rect,
    pub hover: Option<Hover>,
}

/// The top of the vertical axis: the largest value, up to a round number.
pub fn axis_max(tracks: &[Vec<f32>]) -> f32 {
    let peak = tracks
        .iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0_f32, f32::max);
    if peak <= 0.0 {
        return 1.0;
    }
    let step = 10f32.powf(peak.log10().floor());
    (peak / step).ceil() * step
}

/// Seconds on the time axis: the duration, or more if the data runs past it.
pub fn axis_seconds(tracks: &[Vec<f32>], duration: f64) -> usize {
    let longest = tracks.iter().map(Vec::len).max().unwrap_or(0);
    (duration.max(0.0).ceil() as usize).max(longest).max(1)
}

/// The part of the file that the time axis shows. The whole file when it is stopped or short.
/// While it plays, a window of `GRAPH_PLAY_WINDOW_S` that keeps the play position in the middle,
/// held inside the file.
pub fn time_window(duration: f64, position: f64, playing: bool) -> (f64, f64) {
    let window = theme::GRAPH_PLAY_WINDOW_S;
    if !playing || duration <= window {
        return (0.0, duration.max(0.0));
    }
    let start = (position - window / 2.0).clamp(0.0, duration - window);
    (start, start + window)
}

/// The narrowest span the zoom allows for these lines on a plot `width` points wide.
pub fn min_span(lines: &[Line], width: f32) -> f64 {
    lines
        .iter()
        .filter(|l| l.step_s > 0.0)
        .map(|l| {
            let span = MIN_SPAN_S.max(MIN_POINTS * l.step_s);
            if l.thinned {
                span.max(l.step_s * f64::from(width) / THINNED_POINT_PX)
            } else {
                span
            }
        })
        .fold(MIN_SPAN_S, f64::max)
}

/// Zooms `shown` by `factor` about the time `at`, inside `0..duration` and no narrower than
/// `min_span`. `None` when the result is the whole file.
pub fn zoom_at(
    shown: (f64, f64),
    at: f64,
    factor: f64,
    min_span: f64,
    duration: f64,
) -> Option<(f64, f64)> {
    let span = (shown.1 - shown.0).max(f64::EPSILON);
    let new = (span / factor).max(min_span);
    // Float error from many wheel notches must not leave a window a hair short of the file.
    if duration.is_nan() || duration <= 0.0 || new >= duration * (1.0 - 1e-6) {
        return None;
    }
    let start = (at - (at - shown.0) * new / span).clamp(0.0, duration - new);
    Some((start, start + new))
}

/// Moves a zoomed window by `seconds`, stopping at the ends of the file.
pub fn pan_by(window: (f64, f64), seconds: f64, duration: f64) -> (f64, f64) {
    let span = window.1 - window.0;
    let start = (window.0 + seconds).clamp(0.0, (duration - span).max(0.0));
    (start, start + span)
}

/// Points of a centered moving average of `window_s` over a line with `step_s`: odd, at least 1.
pub fn smoothing_points(step_s: f64, window_s: f64) -> usize {
    if step_s.is_nan() || window_s.is_nan() || step_s <= 0.0 || window_s <= 0.0 {
        return 1;
    }
    let n = (window_s / step_s).round().max(1.0) as usize;
    n | 1
}

/// A centered moving average of `points` values. It averages inside each run of finite values
/// only, and narrows at the ends of a run so it stays centered: a gap stays a gap and no value
/// reaches across it.
pub fn smoothed(values: &[f32], points: usize) -> Vec<f32> {
    let half = points / 2;
    if half == 0 {
        return values.to_vec();
    }
    let mut out = vec![f32::NAN; values.len()];
    let mut i = 0;
    while i < values.len() {
        if !values[i].is_finite() {
            i += 1;
            continue;
        }
        let start = i;
        while i < values.len() && values[i].is_finite() {
            i += 1;
        }
        let run = &values[start..i];
        // f64 sums: 4000 dB values in f32 lose the tenths that the stats show.
        let mut sums = Vec::with_capacity(run.len() + 1);
        sums.push(0.0_f64);
        for v in run {
            sums.push(sums.last().copied().unwrap_or(0.0) + f64::from(*v));
        }
        for j in 0..run.len() {
            let k = half.min(j).min(run.len() - 1 - j);
            let sum = sums[j + k + 1] - sums[j - k];
            out[start + j] = (sum / (2 * k + 1) as f64) as f32;
        }
    }
    out
}

/// The zoom of the graphs of `tab`. It belongs to one session and path, so another file, or the
/// same file opened again after a close, starts at the whole file.
pub fn zoom_of(ctx: &Context, tab: Tab, owner: (Session, &str)) -> GraphZoom {
    ctx.data(|d| d.get_temp::<(Session, String, GraphZoom)>(zoom_id(tab)))
        .filter(|(s, p, _)| *s == owner.0 && p == owner.1)
        .map(|(_, _, z)| z)
        .unwrap_or_default()
}

/// Clears the zoom of a tab that has no graph results. It runs every frame whatever tab shows,
/// because a close, an open and a new scan all pass through a frame with no results.
pub fn clear_zoom_without_results(ctx: &Context, vm: &crate::model::ViewModel) {
    let owner = (vm.session, vm.top_bar.path.as_str());
    let audio = &vm.tabs.audio;
    if audio.peak_series.is_empty() && audio.momentary_series.is_empty() {
        set_zoom(ctx, Tab::Audio, owner, GraphZoom::default());
    }
    if vm.tabs.file.measured.is_none() {
        set_zoom(ctx, Tab::File, owner, GraphZoom::default());
    }
}

pub fn set_zoom(ctx: &Context, tab: Tab, owner: (Session, &str), zoom: GraphZoom) {
    ctx.data_mut(|d| d.insert_temp(zoom_id(tab), (owner.0, owner.1.to_owned(), zoom)));
}

fn zoom_id(tab: Tab) -> Id {
    Id::NULL.with(("graph_zoom", tab))
}

/// The SMOOTH row above the graphs of a tab. Returns the choice pressed in this frame.
pub fn smoothing_row(ui: &mut Ui, current: Smoothing) -> Option<Smoothing> {
    ui.add_space(theme::SPACE_3);
    let (row, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_H), Sense::hover());
    let label = ui.painter().layout_no_wrap(
        crate::labels::SMOOTH.to_owned(),
        font(&theme::LABEL),
        theme::now().text_muted,
    );
    let label_w = label.size().x;
    ui.painter().galley(
        Pos2::new(row.left(), row.center().y - label.size().y / 2.0),
        label,
        theme::now().text_muted,
    );
    let names = Smoothing::ALL.map(Smoothing::label);
    let slot = Rect::from_min_max(
        Pos2::new(row.left() + label_w + theme::SPACE_4, row.top()),
        row.max,
    );
    crate::widgets::at(ui, slot, |ui| {
        crate::widgets::segment::Segments::new(ui.scope_id().with(crate::labels::SMOOTH), &names)
            .chosen(Smoothing::ALL.iter().position(|s| *s == current))
            .show(ui)
    })
    .map(|i| Smoothing::ALL[i])
}

/// The time on the axis: the timecode of the frame that holds `seconds`, or `HH:MM:SS` of the
/// whole second that holds it when the file has no frame rate or no timecode.
pub fn time_text(frames: Option<&Frames>, seconds: f64) -> String {
    let t = seconds.max(0.0);
    frames
        .and_then(|f| f.timecode(f.index_at(t)))
        .unwrap_or_else(|| crate::clock::hms(t.floor() as u64))
}

/// A zoomed window with both ends on frame starts, at least one frame wide, inside the file.
pub fn snap_window(window: (f64, f64), frames: &Frames, duration: f64) -> (f64, f64) {
    let one = frames.seconds_of(1);
    let start = frames.snap(window.0).max(0.0);
    let end = frames.snap(window.1).max(start + one).min(duration);
    ((start.min(end - one)).max(0.0), end)
}

/// Where a time label at `seconds` goes: the nearest frame start, or the nearest whole second
/// without a frame rate, inside the window.
fn label_time(frames: Option<&Frames>, seconds: f64, window: (f64, f64)) -> f64 {
    let snapped = match frames {
        Some(f) => f.snap(seconds),
        None => seconds.round(),
    };
    if (window.0..=window.1).contains(&snapped) {
        snapped
    } else {
        match frames {
            Some(f) if snapped < window.0 => f.seconds_of(f.index_at(window.0) + 1),
            Some(f) => f.seconds_of(f.index_at(window.1)),
            None if snapped < window.0 => window.0.ceil(),
            None => window.1.floor(),
        }
    }
}

/// A value with the true minus sign, as the rest of the UI writes it.
fn signed(text: String) -> String {
    text.replace('-', crate::labels::MINUS)
}

fn value_text(v: f32, span: f32) -> String {
    signed(if span < 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    })
}

/// Splits `points` at the `None` entries: each run of finite values is its own line.
fn runs(points: impl Iterator<Item = Option<Pos2>>) -> Vec<Vec<Pos2>> {
    let mut out = vec![Vec::new()];
    for p in points {
        match p {
            Some(p) => {
                if let Some(run) = out.last_mut() {
                    run.push(p);
                }
            }
            None if out.last().is_some_and(|r| !r.is_empty()) => out.push(Vec::new()),
            None => {}
        }
    }
    out.retain(|r| !r.is_empty());
    out
}

fn draw_runs(painter: &egui::Painter, lines: &[Vec<Pos2>], stroke: Stroke) {
    for points in lines {
        if points.len() > 1 {
            painter.add(Shape::line(points.clone(), stroke));
        } else if let Some(p) = points.first() {
            painter.circle_filled(*p, stroke.width, stroke.color);
        }
    }
}

/// The highest raw value in each pixel column, so a peak that the smoothing flattens still shows.
fn raw_maxima(
    line: &Line,
    shown: (f64, f64),
    x_of: impl Fn(f64) -> f32,
    y_of: impl Fn(f32) -> f32,
) -> Vec<Vec<Pos2>> {
    let mut column: Option<(i64, f32, f32)> = None;
    let mut points = Vec::new();
    for (i, v) in line.values.iter().enumerate() {
        let t = line.time_of(i);
        if t < shown.0 - line.step_s || t > shown.1 + line.step_s {
            continue;
        }
        if !v.is_finite() {
            points.extend(column.take().map(|(_, x, v)| Some(Pos2::new(x, y_of(v)))));
            points.push(None);
            continue;
        }
        let x = x_of(t);
        let c = x.floor() as i64;
        column = match column {
            Some((cc, cx, cv)) if cc == c => Some((cc, cx, cv.max(*v))),
            other => {
                points.extend(other.map(|(_, x, v)| Some(Pos2::new(x, y_of(v)))));
                Some((c, x, *v))
            }
        };
    }
    points.extend(column.map(|(_, x, v)| Some(Pos2::new(x, y_of(v)))));
    runs(points.into_iter())
}

/// One smoothed series, kept while its values and the smoothing are the same.
struct Series {
    values: Vec<f32>,
    points: usize,
    smooth: Vec<f32>,
}

/// Where a line is drawn: the time window, the plot and the value axis. The graph can move and
/// change size, so its place is a part of the cache.
#[derive(Clone, Copy, PartialEq)]
struct View {
    window: (f64, f64),
    plot: Rect,
    axis: (f32, f32),
    start_s: f64,
    step_s: f64,
}

/// One line ready to draw.
struct Drawn {
    series: Arc<Series>,
    view: View,
    line: Vec<Vec<Pos2>>,
    /// The raw maxima behind a smoothed line. Empty without smoothing.
    maxima: Vec<Vec<Pos2>>,
}

/// By bits, because a gap is NaN and NaN is not equal to itself.
fn same_values(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// The points of a line, from the last frame while the series, the smoothing and the view are the
/// same. A new view of the same series keeps the smoothing.
fn drawn(
    ui: &Ui,
    id: Id,
    line: &Line,
    points: usize,
    view: View,
    x_of: impl Fn(f64) -> f32 + Copy,
    y_of: impl Fn(f32) -> f32 + Copy,
) -> Arc<Drawn> {
    let old = ui
        .data(|d| d.get_temp::<Arc<Drawn>>(id))
        .filter(|o| o.series.points == points && same_values(&o.series.values, line.values));
    if let Some(old) = old.as_ref().filter(|o| o.view == view) {
        return old.clone();
    }
    let series = old.map_or_else(
        || {
            Arc::new(Series {
                values: line.values.to_vec(),
                points,
                smooth: smoothed(line.values, points),
            })
        },
        |o| o.series.clone(),
    );
    let (w0, w1) = view.window;
    let shown = series
        .smooth
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let t = line.time_of(*i);
            t >= w0 - line.step_s && t <= w1 + line.step_s
        })
        .map(|(i, v)| {
            v.is_finite()
                .then(|| Pos2::new(x_of(line.time_of(i)), y_of(*v)))
        });
    let new = Arc::new(Drawn {
        line: runs(shown),
        maxima: if points > 1 {
            raw_maxima(line, view.window, x_of, y_of)
        } else {
            Vec::new()
        },
        series,
        view,
    });
    ui.data_mut(|d| d.insert_temp(id, new.clone()));
    new
}

/// Draws the graph. `zoom` is the time window that the graphs of one tab share: the wheel and a
/// pinch over the plot change it, a drag pans it, and a double click clears it.
pub fn show(ui: &mut Ui, g: &Graph, zoom: &mut GraphZoom) -> Output {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::GRAPH_HEIGHT),
        Sense::click_and_drag(),
    );
    let plot = Rect::from_min_max(
        Pos2::new(
            rect.left() + theme::GRAPH_AXIS_Y_WIDTH,
            rect.top() + theme::SPACE_5,
        ),
        Pos2::new(
            rect.right() - theme::SPACE_5,
            rect.bottom() - theme::GRAPH_AXIS_X_HEIGHT,
        ),
    );
    let duration = g.duration.max(0.0);
    let before = *zoom;
    // A window from before a rescan or a shorter file must still fit.
    zoom.window = zoom
        .window
        .and_then(|w| zoom_at(w, w.0, 1.0, 0.0, duration));
    let auto = time_window(duration, g.position.unwrap_or(0.0), g.playing);
    let width = plot.width().max(1.0);
    // A graph that the tab scroll carries under the pointer lets that scroll run out: only a
    // wheel turn that starts over a graph that stands still zooms it.
    let passing_id = response.id.with("scroll_passing");
    let scrolling = ui.input(|i| i.smooth_scroll_delta.y != 0.0);
    let passing = ui.ctx().data_mut(|d| {
        let moved = d
            .get_temp::<f32>(response.id)
            .is_some_and(|last| last != rect.top());
        d.insert_temp(response.id, rect.top());
        let passing = scrolling && (moved || d.get_temp::<bool>(passing_id).unwrap_or(false));
        d.insert_temp(passing_id, passing);
        passing
    });
    if response.double_clicked() {
        zoom.window = None;
    } else if let Some(p) = response
        .hover_pos()
        .filter(|p| plot.contains(*p) && !passing)
    {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = f64::from(WHEEL_STEP.powf(scroll / WHEEL_NOTCH_POINTS) * pinch);
        if factor != 1.0 {
            let shown = zoom.window.unwrap_or(auto);
            let at = shown.0 + f64::from((p.x - plot.left()) / width) * (shown.1 - shown.0);
            let was = zoom.window;
            zoom.window = zoom_at(shown, at, factor, min_span(&g.lines, width), duration);
            // The tab scrolls only when the wheel cannot zoom out any further.
            if was.is_some() || zoom.window.is_some() {
                ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
            }
        }
    }
    if let Some(w) = zoom.window {
        if response.dragged() {
            let dx = f64::from(response.drag_delta().x / width);
            zoom.window = Some(pan_by(w, -dx * (w.1 - w.0), duration));
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(if response.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
    }
    if let (Some(w), Some(f)) = (zoom.window, g.frames.as_ref()) {
        zoom.window = Some(snap_window(w, f, duration));
    }
    if *zoom != before {
        // A graph drawn earlier in this frame shows the old window until the next frame.
        ui.ctx().request_repaint();
    }

    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, theme::now().surface_base);
    crate::widgets::border(painter, rect, radius, theme::now().edge_soft);
    let (w0, w1) = zoom.window.unwrap_or(auto);
    let span = (w1 - w0).max(f64::EPSILON);
    let frames = g.frames.as_ref();
    let x_of = |t: f64| plot.left() + ((t - w0) / span) as f32 * plot.width();
    let axis = g.axis;
    let y_of = |v: f32| {
        plot.bottom() - ((v - axis.min) / (axis.max - axis.min)).clamp(0.0, 1.0) * plot.height()
    };
    let label_font = font(&theme::METER_SCALE);
    let grid = Stroke::new(theme::STROKE, theme::now().edge_soft);

    // Value axis: a gridline and a label at each step, and the unit at the top.
    for i in 0..=Y_STEPS {
        let v = axis.max - (axis.max - axis.min) * i as f32 / Y_STEPS as f32;
        let y = y_of(v);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            grid,
        );
        painter.text(
            Pos2::new(plot.left() - theme::SPACE_2, y),
            Align2::RIGHT_CENTER,
            value_text(v, axis.max - axis.min),
            label_font.clone(),
            theme::now().text_muted,
        );
    }
    painter.text(
        Pos2::new(rect.left() + theme::SPACE_2, rect.top() + theme::SPACE_1),
        Align2::LEFT_TOP,
        axis.unit,
        label_font.clone(),
        theme::now().text_muted,
    );
    if zoom.window.is_some() {
        painter.text(
            Pos2::new(plot.right(), rect.top() + theme::SPACE_1),
            Align2::RIGHT_TOP,
            crate::labels::time_range(&time_text(frames, w0), &time_text(frames, w1)),
            label_font.clone(),
            theme::now().text_muted,
        );
    }
    // Time axis: labels from the start to the end of the part that shows, each on a frame start
    // (a whole second without a frame rate). The ends first, then the middle ones that fit, so a
    // narrow graph drops a label instead of overlapping two. A label that repeats one is left out.
    let mut placed: Vec<(Rect, std::sync::Arc<egui::Galley>)> = Vec::new();
    for i in [0, X_LABELS - 1, X_LABELS / 2, 1, X_LABELS - 2] {
        let f = i as f64 / (X_LABELS - 1) as f64;
        let at_time = label_time(frames, w0 + span * f, (w0, w1));
        let align = match i {
            0 => Align2::LEFT_TOP,
            n if n == X_LABELS - 1 => Align2::RIGHT_TOP,
            _ => Align2::CENTER_TOP,
        };
        let galley = painter.layout_no_wrap(
            time_text(frames, at_time),
            label_font.clone(),
            theme::now().text_muted,
        );
        let at = Pos2::new(x_of(at_time), plot.bottom() + theme::SPACE_2);
        let area = align.anchor_size(at, galley.size());
        if placed.iter().any(|(r, g)| {
            g.text() == galley.text() || r.expand2(vec2(theme::SPACE_3, 0.0)).intersects(area)
        }) {
            continue;
        }
        placed.push((area, galley));
    }
    placed.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
    for (area, galley) in placed {
        painter.galley(area.min, galley, theme::now().text_muted);
    }

    let clipped = painter.with_clip_rect(plot.expand(1.0));
    let raw = Stroke::new(theme::STROKE, theme::now().edge);
    let lines: Vec<Arc<Drawn>> = g
        .lines
        .iter()
        .enumerate()
        .map(|(n, line)| {
            let points = smoothing_points(line.step_s, g.smoothing.window_s());
            let view = View {
                window: (w0, w1),
                plot,
                axis: (axis.min, axis.max),
                start_s: line.start_s,
                step_s: line.step_s,
            };
            let id = ui.scope_id().with(("graph_line", axis.unit, n));
            drawn(ui, id, line, points, view, x_of, y_of)
        })
        .collect();
    // The raw maxima first, so every smoothed line draws over them.
    for line in &lines {
        draw_runs(&clipped, &line.maxima, raw);
    }
    for (n, line) in lines.iter().enumerate() {
        let stroke = Stroke::new(LINE_WIDTH, track_colors()[n % 4]);
        draw_runs(&clipped, &line.line, stroke);
    }

    // The play position first, so the hover crosshair draws over it.
    if let Some(p) = g.position.filter(|p| (w0..=w1).contains(p)) {
        let x = x_of(p);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(theme::STROKE, theme::now().text_muted),
        );
    }

    let hover = response
        .hover_pos()
        .filter(|p| plot.contains(*p))
        .and_then(|p| {
            let t = w0 + f64::from((p.x - plot.left()) / plot.width()) * span;
            // The line whose value at that time is nearest to the pointer.
            g.lines
                .iter()
                .filter_map(|l| l.value_at(t).map(|v| (l, v)))
                .min_by(|a, b| (y_of(a.1) - p.y).abs().total_cmp(&(y_of(b.1) - p.y).abs()))
                .map(|(l, v)| {
                    (
                        p,
                        Hover {
                            time: t,
                            value: v,
                            name: l.name.clone(),
                        },
                    )
                })
        });
    if let Some((p, h)) = &hover {
        let stroke = Stroke::new(theme::STROKE, theme::now().text);
        let (x, y) = (x_of(h.time), y_of(h.value));
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            stroke,
        );
        painter.circle_filled(Pos2::new(x, y), 3.0, theme::now().text);
        let text = crate::labels::graph_stats(
            &time_text(frames, h.time),
            &h.name,
            &signed(format!("{:.1}", h.value)),
            axis.unit,
        );
        let galley = painter.layout_no_wrap(text, font(&theme::DATA), theme::now().text);
        let pad = vec2(theme::SPACE_3, theme::SPACE_2);
        let size = galley.size() + pad * 2.0;
        // The box stays inside the plot: it moves to the left of the pointer near the right edge.
        let left = if p.x + theme::SPACE_5 + size.x > plot.right() {
            p.x - theme::SPACE_5 - size.x
        } else {
            p.x + theme::SPACE_5
        };
        let top = (p.y - size.y - theme::SPACE_3).max(plot.top());
        let tip = Rect::from_min_size(Pos2::new(left.max(plot.left()), top), size);
        painter.rect_filled(
            tip,
            CornerRadius::same(theme::RADIUS_CONTROL as u8),
            theme::now().surface_raised,
        );
        crate::widgets::border(
            painter,
            tip,
            CornerRadius::same(theme::RADIUS_CONTROL as u8),
            theme::now().edge,
        );
        painter.galley(tip.min + pad, galley, theme::now().text);
    }
    Output {
        rect,
        plot,
        hover: hover.map(|(_, h)| h),
    }
}
