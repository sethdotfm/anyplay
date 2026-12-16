//! The loudness caption lines and the four cells of SPEC 7.6.

use crate::labels;
use crate::model::{Loudness, Session};
use crate::panels::timeline::timecode_at;
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::font;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

/// Height of each of the two caption lines.
const CAPTION_HEIGHT: f32 = 18.0;
const CELL_HEIGHT: f32 = 36.0;
const GRID_GAP: f32 = theme::SPACE_2;
const PAD_TOP: f32 = 8.0;
/// The unit has its own slot, so every value ends at the same x and "dBTP" never touches the edge.
const UNIT_SLOT: f32 = 32.0;
/// Times in the span line are Mono, as in the fact strip.
const TIME_TEXT: TextToken = theme::METER_SCALE;

/// The 2 x 2 grid: MOMENTARY and SHORT-TERM on the first row, INTEGRATED and TRUE PEAK on the second.
pub fn cells(section: Rect) -> [Rect; 4] {
    let inner = section.shrink2(vec2(theme::SPACE_5, 0.0));
    let width = (inner.width() - GRID_GAP) / 2.0;
    let top = section.top() + PAD_TOP + 2.0 * CAPTION_HEIGHT + GRID_GAP;
    std::array::from_fn(|i| {
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        Rect::from_min_size(
            pos2(
                inner.left() + col * (width + GRID_GAP),
                top + row * (CELL_HEIGHT + GRID_GAP),
            ),
            vec2(width, CELL_HEIGHT),
        )
    })
}

/// One decimal with a true minus sign. Positive values show "+", which true peak needs.
pub fn value_text(value: f32, signed: bool) -> String {
    // Adding zero turns -0.0 into 0.0, so a value that rounds to zero never prints a minus.
    let rounded = (value * 10.0).round() / 10.0 + 0.0;
    if rounded < 0.0 {
        format!("{}{:.1}", labels::MINUS, -rounded)
    } else if signed {
        format!("+{rounded:.1}")
    } else {
        format!("{rounded:.1}")
    }
}

/// Draws `line` from `left`, centered on `cy`. Each of `times` shows in Mono, the rest in the label face.
fn caption_line(ui: &Ui, left: f32, cy: f32, line: &str, times: &[String]) {
    let format = |token: &TextToken, color: Color32| TextFormat {
        font_id: font(token),
        color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    let mut rest = line;
    for t in times {
        let Some(at) = rest.find(t.as_str()) else {
            continue;
        };
        job.append(&rest[..at], 0.0, format(&theme::LABEL, theme::TEXT_MUTED));
        job.append(t, 0.0, format(&TIME_TEXT, theme::TEXT));
        rest = &rest[at + t.len()..];
    }
    job.append(rest, 0.0, format(&theme::LABEL, theme::TEXT_MUTED));
    let galley = ui.painter().layout_job(job);
    let pos = pos2(left, cy - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, theme::TEXT_MUTED);
}

/// The line that names the span of INTEGRATED and TRUE PEAK.
fn span_line(cx: &Cx) -> Option<(String, Vec<String>)> {
    let t = &cx.vm.transport;
    let range = cx.vm.range;
    if range.is_set() {
        let (a, b) = (
            timecode_at(t, range.start()),
            timecode_at(t, range.end(t.duration)),
        );
        return Some((labels::integrated_in_out(&a, &b), vec![a, b]));
    }
    let at = cx.vm.loudness.counted_from?;
    let from = if cx.vm.session == Session::Live {
        // A camera counts time since open, with no frame field.
        let s = at.max(0.0) as u64;
        format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        timecode_at(t, at)
    };
    Some((labels::integrated_from(&from), vec![from]))
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    // Without audio a stale value would read as a measurement, so every cell is blank.
    let blank = Loudness::default();
    let l = if cx.vm.audio.channels.is_empty() {
        &blank
    } else {
        &cx.vm.loudness
    };
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    let has_audio = !cx.vm.audio.channels.is_empty();
    let left = rect.left() + theme::SPACE_5;
    let line_y = |i: f32| rect.top() + PAD_TOP + (i + 0.5) * CAPTION_HEIGHT;
    let source = if l.source.is_empty() {
        labels::LOUDNESS.to_owned()
    } else {
        labels::loudness_source(&l.source)
    };
    caption_line(ui, left, line_y(0.0), &source, &[]);
    if let Some((line, times)) = span_line(cx).filter(|_| has_audio) {
        caption_line(ui, left, line_y(1.0), &line, &times);
    }
    let true_peak_color = |v: f32| {
        if v > 0.0 {
            theme::STATUS_ERROR
        } else if v > limit {
            theme::STATUS_WARN
        } else {
            theme::TEXT
        }
    };
    let entries = [
        (labels::MOMENTARY, l.momentary_lufs, labels::LUFS, false),
        (labels::SHORT_TERM, l.short_term_lufs, labels::LUFS, false),
        (labels::INTEGRATED, l.integrated_lufs, labels::LUFS, false),
        (labels::TRUE_PEAK, l.true_peak_dbtp, labels::DBTP, true),
    ];
    for (cell, (caption, value, unit, is_peak)) in cells(rect).iter().zip(entries) {
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
        ui.painter().rect_filled(*cell, radius, theme::SURFACE_BASE);
        ui.painter().rect_stroke(
            *cell,
            radius,
            Stroke::new(1.0, theme::EDGE_SOFT),
            StrokeKind::Inside,
        );
        let pad = theme::READOUT_CELL_PAD;
        let cy = cell.center().y;
        let paint = |x: f32, align_right: bool, t: &str, token: &TextToken, color: Color32| {
            let g = ui
                .painter()
                .layout_no_wrap(t.to_owned(), font(token), color);
            let x = if align_right { x - g.size().x } else { x };
            let pos = pos2(x, cy - g.size().y / 2.0);
            ui.painter().galley(pos, g, color);
        };
        paint(
            cell.left() + pad,
            false,
            caption,
            &theme::LABEL,
            theme::TEXT_MUTED,
        );
        let (shown, color) = match value {
            Some(v) => (
                value_text(v, is_peak),
                if is_peak {
                    true_peak_color(v)
                } else {
                    theme::TEXT
                },
            ),
            None => (labels::NO_VALUE.to_owned(), theme::TEXT_MUTED),
        };
        let slot_left = cell.right() - pad - UNIT_SLOT;
        paint(slot_left - 4.0, true, &shown, &theme::READOUT, color);
        paint(slot_left, false, unit, &theme::LABEL, theme::TEXT_MUTED);
    }
}
