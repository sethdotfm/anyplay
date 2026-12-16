//! The analyze graph of SPEC 7.8 and 8: lines over time with labeled axes, a play-position
//! crosshair and a hover crosshair with the stats at the pointer. It draws the values that exist,
//! so a scan in progress shows a part of it. Grey tokens only: a graph carries no state.

use crate::theme;
use crate::widgets::font;
use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Ui, vec2};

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

/// One line. Point `i` is the value over `start_s + i * step_s` to `start_s + (i + 1) * step_s`.
#[derive(Clone, Debug)]
pub struct Line<'a> {
    /// Shown in the stats, for example "CH 3" or "TRACK 1".
    pub name: String,
    pub start_s: f64,
    pub step_s: f64,
    pub values: &'a [f32],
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

/// `HH:MM:SS`, or `HH:MM:SS.t` with `tenths`.
pub fn time_text(seconds: f64, tenths: bool) -> String {
    let t = seconds.max(0.0);
    let whole = t.floor() as u64;
    let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
    if tenths {
        format!("{h:02}:{m:02}:{s:02}.{}", ((t - whole as f64) * 10.0) as u8)
    } else {
        format!("{h:02}:{m:02}:{s:02}")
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

/// Draws the graph.
pub fn show(ui: &mut Ui, g: &Graph) -> Output {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::GRAPH_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, theme::now().surface_base);
    crate::widgets::border(painter, rect, radius, theme::now().edge_soft);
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
    let (w0, w1) = time_window(g.duration, g.position.unwrap_or(0.0), g.playing);
    let span = (w1 - w0).max(f64::EPSILON);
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
    // Time axis: labels from the start to the end of the part that shows.
    for i in 0..X_LABELS {
        let f = i as f64 / (X_LABELS - 1) as f64;
        let align = match i {
            0 => Align2::LEFT_TOP,
            n if n == X_LABELS - 1 => Align2::RIGHT_TOP,
            _ => Align2::CENTER_TOP,
        };
        painter.text(
            Pos2::new(
                plot.left() + f as f32 * plot.width(),
                plot.bottom() + theme::SPACE_2,
            ),
            align,
            time_text(w0 + span * f, false),
            label_font.clone(),
            theme::now().text_muted,
        );
    }

    let clipped = painter.with_clip_rect(plot.expand(1.0));
    for (n, line) in g.lines.iter().enumerate() {
        let points: Vec<Pos2> = line
            .values
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_finite())
            .map(|(i, v)| (line.time_of(i), *v))
            .filter(|(t, _)| *t >= w0 - line.step_s && *t <= w1 + line.step_s)
            .map(|(t, v)| Pos2::new(x_of(t), y_of(v)))
            .collect();
        let stroke = Stroke::new(LINE_WIDTH, track_colors()[n % 4]);
        if points.len() > 1 {
            clipped.add(Shape::line(points, stroke));
        } else if let Some(p) = points.first() {
            clipped.circle_filled(*p, LINE_WIDTH, stroke.color);
        }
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
            &time_text(h.time, true),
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
