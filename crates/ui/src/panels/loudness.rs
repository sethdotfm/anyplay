//! The four loudness cells of SPEC 7.6.

use crate::labels;
use crate::model::Loudness;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::text;
use egui::{CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

const CELL_HEIGHT: f32 = 64.0;

pub fn cells(section: Rect) -> [Rect; 4] {
    let inner = section.shrink2(vec2(theme::SPACE_5, 0.0));
    let width = (inner.width() - 3.0 * theme::SPACE_4) / 4.0;
    let top = section.bottom() - theme::SPACE_5 - CELL_HEIGHT;
    std::array::from_fn(|i| {
        Rect::from_min_size(
            pos2(inner.left() + i as f32 * (width + theme::SPACE_4), top),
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

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    // Without audio a stale value would read as a measurement, so every cell is blank.
    let blank = Loudness::default();
    let l = if cx.vm.audio.channels.is_empty() {
        &blank
    } else {
        &cx.vm.loudness
    };
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    if !l.source.is_empty() {
        text(
            ui,
            Pos2::new(rect.left() + theme::SPACE_5, rect.top() + theme::SPACE_5),
            &l.source,
            &theme::LABEL,
            theme::TEXT_MUTED,
        );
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
        text(
            ui,
            cell.min + vec2(pad, pad),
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
        let value_rect = text(
            ui,
            cell.min + vec2(pad, pad + 18.0),
            &shown,
            &theme::READOUT,
            color,
        );
        text(
            ui,
            pos2(
                value_rect.right() + 2.0,
                value_rect.bottom() - theme::LABEL.size - 2.0,
            ),
            unit,
            &theme::LABEL,
            theme::TEXT_MUTED,
        );
    }
}
