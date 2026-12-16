//! The bit rate graph of SPEC 7.8: one value for each second, for each track. It draws with the
//! values that exist, so a scan in progress shows a part of it. Grey tokens only.

use crate::labels;
use crate::theme;
use crate::widgets::font;
use egui::{CornerRadius, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, vec2};

pub const HEIGHT: f32 = 96.0;
const LINE_WIDTH: f32 = 1.5;
/// Track lines in turn. All grey: a graph carries no state.
const TRACK_COLORS: [egui::Color32; 4] = [
    theme::AP_METER_RMS,
    theme::AP_METER_PEAK,
    theme::TEXT_MUTED,
    theme::AP_METER_HOLD,
];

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

/// Draws the graph. `tracks[t][s]` is Mb/s of track `t` in second `s`.
pub fn show(ui: &mut Ui, tracks: &[Vec<f32>], duration: f64) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, theme::SURFACE_BASE);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme::EDGE_SOFT),
        StrokeKind::Inside,
    );
    let plot = rect.shrink2(vec2(theme::SPACE_4, theme::SPACE_4));
    painter.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        Stroke::new(1.0, theme::EDGE_SOFT),
    );
    let top = axis_max(tracks);
    let seconds = axis_seconds(tracks, duration);
    let x_of = |s: usize| plot.left() + (s as f32 + 0.5) / seconds as f32 * plot.width();
    let y_of = |v: f32| plot.bottom() - (v / top).clamp(0.0, 1.0) * plot.height();
    for (t, values) in tracks.iter().enumerate() {
        let points: Vec<Pos2> = values
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_finite())
            .map(|(s, v)| Pos2::new(x_of(s), y_of(*v)))
            .collect();
        let stroke = Stroke::new(LINE_WIDTH, TRACK_COLORS[t % TRACK_COLORS.len()]);
        if points.len() > 1 {
            painter.add(Shape::line(points, stroke));
        } else if let Some(p) = points.first() {
            painter.circle_filled(*p, LINE_WIDTH, stroke.color);
        }
    }
    let axis = format!("{top} {}", labels::MBPS);
    let galley = painter.layout_no_wrap(axis, font(&theme::METER_SCALE), theme::TEXT_MUTED);
    painter.galley(plot.left_top(), galley, theme::TEXT_MUTED);
    rect
}
