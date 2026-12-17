//! The loudness caption lines and the four cells of SPEC 7.6.

use crate::labels;
use crate::model::{Loudness, LoudnessTargetView};
use crate::panels::timeline::timecode_at;
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::font;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, Rect, Ui, pos2, vec2};

const GRID_GAP: f32 = theme::SPACE_2;
/// Times in the span line are Mono, as in the fact strip.
const TIME_TEXT: TextToken = theme::METER_SCALE;

/// The 2 x 2 grid: MOMENTARY and SHORT-TERM on the first row, INTEGRATED and TRUE PEAK on the second.
pub fn cells(section: Rect) -> [Rect; 4] {
    let inner = section.shrink2(vec2(theme::SPACE_5, 0.0));
    let width = (inner.width() - GRID_GAP) / 2.0;
    let top =
        section.top() + theme::LOUDNESS_PAD_TOP + 2.0 * theme::LOUDNESS_CAPTION_HEIGHT + GRID_GAP;
    std::array::from_fn(|i| {
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        Rect::from_min_size(
            pos2(
                inner.left() + col * (width + GRID_GAP),
                top + row * (theme::LOUDNESS_CELL_HEIGHT + GRID_GAP),
            ),
            vec2(width, theme::LOUDNESS_CELL_HEIGHT),
        )
    })
}

/// Where the first baseline of `galley` lies below its top. Texts of different sizes sit on one
/// line when each is placed at the shared baseline minus this.
pub fn baseline_offset(galley: &egui::Galley) -> f32 {
    galley.rows.first().map_or(0.0, |row| {
        row.pos.y + row.row.glyphs.first().map_or(0.0, |g| g.pos.y)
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
        job.append(
            &rest[..at],
            0.0,
            format(&theme::LABEL, theme::now().text_muted),
        );
        job.append(t, 0.0, format(&TIME_TEXT, theme::now().text));
        rest = &rest[at + t.len()..];
    }
    job.append(rest, 0.0, format(&theme::LABEL, theme::now().text_muted));
    let galley = ui.painter().layout_job(job);
    let pos = pos2(left, cy - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, theme::now().text_muted);
}

/// What a line on the audio-over-time plot marks (SPEC 6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Target,
    ToleranceHigh,
    ToleranceLow,
    /// A true peak limit, in dBTP. The others are in LUFS.
    PeakLimit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceLine {
    pub kind: LineKind,
    pub value: f32,
    pub label: &'static str,
}

/// The lines that the audio-over-time plot draws for a target: the target with its tolerance edges,
/// and the true peak limit. The plot gets them here so the numbers have one source.
pub fn plot_reference_lines(t: &LoudnessTargetView) -> Vec<ReferenceLine> {
    vec![
        ReferenceLine {
            kind: LineKind::Target,
            value: t.integrated_lufs,
            label: labels::TARGET,
        },
        ReferenceLine {
            kind: LineKind::ToleranceHigh,
            value: t.integrated_lufs + t.tolerance_lu,
            label: labels::TARGET,
        },
        ReferenceLine {
            kind: LineKind::ToleranceLow,
            value: t.integrated_lufs - t.tolerance_lu,
            label: labels::TARGET,
        },
        ReferenceLine {
            kind: LineKind::PeakLimit,
            value: t.true_peak_dbtp,
            label: labels::LIMIT,
        },
    ]
}

/// The words at the right end of the first caption line: the cautions in amber, or the target in
/// muted text. A caution word is never the only sign, so the value turns amber as well.
fn target_line(t: &LoudnessTargetView) -> (String, Color32) {
    let mut cautions = Vec::new();
    if t.integrated_caution {
        cautions.push(labels::OUT_OF_TARGET);
    }
    if t.true_peak_caution {
        cautions.push(labels::PEAK_ABOVE_LIMIT);
    }
    if cautions.is_empty() {
        let text = [
            t.name.clone(),
            format!("{} {}", value_text(t.integrated_lufs, false), labels::LUFS),
        ]
        .join(labels::SEPARATOR);
        (text, theme::now().text_muted)
    } else {
        (cautions.join(labels::SEPARATOR), theme::now().status_warn)
    }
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
    // A camera has no frame field. Its times come from the live clock, as in the sidebar.
    let from = timecode_at(t, at);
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
    let line_y =
        |i: f32| rect.top() + theme::LOUDNESS_PAD_TOP + (i + 0.5) * theme::LOUDNESS_CAPTION_HEIGHT;
    let source = if l.source.is_empty() {
        labels::LOUDNESS.to_owned()
    } else {
        labels::loudness_source(&l.source)
    };
    caption_line(ui, left, line_y(0.0), &source, &[]);
    let target = cx.vm.loudness_target.as_ref().filter(|_| has_audio);
    if let Some(t) = target {
        let (text, color) = target_line(t);
        let galley = ui
            .painter()
            .layout_no_wrap(text, font(&theme::LABEL), color);
        let pos = pos2(
            rect.right() - theme::SPACE_5 - galley.size().x,
            line_y(0.0) - galley.size().y / 2.0,
        );
        ui.painter().galley(pos, galley, color);
    }
    if let Some((line, times)) = span_line(cx).filter(|_| has_audio) {
        caption_line(ui, left, line_y(1.0), &line, &times);
    }
    let true_peak_color = |v: f32| {
        if v > 0.0 {
            theme::now().status_error
        } else if v > limit {
            theme::now().status_warn
        } else {
            theme::now().text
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
        ui.painter()
            .rect_filled(*cell, radius, theme::now().surface_base);
        crate::widgets::border(ui.painter(), *cell, radius, theme::now().edge_soft);
        let pad = theme::READOUT_CELL_PAD;
        // The big value is centered in the cell. The caption and the unit sit on its baseline, so
        // the three read as one line.
        let reference =
            ui.painter()
                .layout_no_wrap("0".to_owned(), font(&theme::READOUT), theme::now().text);
        let baseline = cell.center().y - reference.size().y / 2.0 + baseline_offset(&reference);
        let paint = |x: f32, align_right: bool, t: &str, token: &TextToken, color: Color32| {
            let g = ui
                .painter()
                .layout_no_wrap(t.to_owned(), font(token), color);
            let x = if align_right { x - g.size().x } else { x };
            let pos = pos2(x, baseline - baseline_offset(&g));
            ui.painter().galley(pos, g, color);
        };
        paint(
            cell.left() + pad,
            false,
            caption,
            &theme::LABEL,
            theme::now().text_muted,
        );
        let integrated = caption == labels::INTEGRATED;
        let (shown, color) = match value {
            Some(v) => (
                value_text(v, is_peak),
                if is_peak {
                    let c = true_peak_color(v);
                    if c == theme::now().text && target.is_some_and(|t| t.true_peak_caution) {
                        theme::now().status_warn
                    } else {
                        c
                    }
                } else if integrated && target.is_some_and(|t| t.integrated_caution) {
                    theme::now().status_warn
                } else {
                    theme::now().text
                },
            ),
            None => (labels::NO_VALUE.to_owned(), theme::now().text_muted),
        };
        let slot_left = cell.right() - pad - theme::LOUDNESS_UNIT_SLOT;
        paint(slot_left - 4.0, true, &shown, &theme::READOUT, color);
        paint(
            slot_left,
            false,
            unit,
            &theme::LABEL,
            theme::now().text_muted,
        );
    }
}
