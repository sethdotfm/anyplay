pub mod button;
pub mod graph;
pub mod menu;
pub mod readout_table;
pub mod rule;
pub mod segment;
pub mod speed_dial;

use crate::{fonts, theme::TextToken};

/// The font for a type token, with the weight mapped to the bundled face.
pub fn font(token: &TextToken) -> egui::FontId {
    egui::FontId::new(token.size, fonts::family(token.face, token.weight))
}

/// The focus ring of DESIGN.md: 2 px accent, 2 px outside the control.
pub fn focus_ring(ui: &egui::Ui, rect: egui::Rect) {
    use crate::theme;
    // The stroke is centered, so 3 px out puts its inner edge 2 px from the control.
    let ring = rect.expand(3.0);
    ui.painter().with_clip_rect(ring.expand(2.0)).rect_stroke(
        ring,
        egui::CornerRadius::same((theme::RADIUS_CONTROL + 3.0) as u8),
        egui::Stroke::new(theme::STROKE_THICK, theme::now().accent),
        egui::StrokeKind::Middle,
    );
}

/// The 1 px rim inside `rect`, the border of a box. Draw the fill first.
pub fn border(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: impl Into<egui::CornerRadius>,
    color: egui::Color32,
) {
    use crate::theme;
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(theme::STROKE, color),
        egui::StrokeKind::Inside,
    );
}

/// The caret of a control that opens a menu, centered on `center`.
pub fn caret(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    use crate::theme;
    let (w, h) = (theme::CARET_WIDTH / 2.0, theme::CARET_HEIGHT / 2.0);
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(center.x - w, center.y - h),
            egui::pos2(center.x + w, center.y - h),
            egui::pos2(center.x, center.y + h),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

/// A quarter-turn arc that goes round once a second. It asks for a repaint at 20 Hz, not for every
/// frame, so a long job does not hold the render loop at full speed.
pub fn spinner(ui: &egui::Ui, center: egui::Pos2, color: egui::Color32) {
    use crate::theme;
    const ARC_POINTS: usize = 12;
    let radius = theme::SPINNER_SIZE / 2.0 - theme::STROKE_THICK;
    let start = ui.input(|i| i.time).rem_euclid(1.0) as f32 * std::f32::consts::TAU;
    let points = (0..=ARC_POINTS)
        .map(|k| {
            let a = start + 1.5 * std::f32::consts::PI * k as f32 / ARC_POINTS as f32;
            center + egui::vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    ui.painter().add(egui::Shape::line(
        points,
        egui::Stroke::new(theme::STROKE_THICK, color),
    ));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(50));
}

/// Runs `add` in a child Ui over `rect`, laid out left to right and centered vertically.
pub fn at<R>(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        add,
    )
    .inner
}

/// Paints one line of text with its top-left at `pos` and returns its rect.
pub fn text(
    ui: &egui::Ui,
    pos: egui::Pos2,
    text: &str,
    token: &TextToken,
    color: egui::Color32,
) -> egui::Rect {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(token), color);
    let rect = egui::Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

/// Whether a label that does not fit is cut. The fit rule: AnyPlay labels are never cut, so only
/// the name of a file is. Other names grow their control or wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Elide {
    /// The control grows to the label.
    #[default]
    None,
    /// The end of a file name tells two of them apart.
    Middle,
    /// For a room of a few characters, where a kept end leaves no start.
    End,
}

/// Marks the cut in an elided label. A character, not a word.
pub const ELLIPSIS: char = '\u{2026}';

/// Characters kept after the cut of a middle elision, enough for an extension or "1-2".
const MIDDLE_TAIL: usize = 6;

/// One line of `text`, cut with an ellipsis so that it is no wider than `width`.
/// The galley text is the cut text, so a reader of the painted shapes sees what the operator sees.
pub fn elide(
    ui: &egui::Ui,
    text: &str,
    token: &TextToken,
    color: egui::Color32,
    width: f32,
    how: Elide,
) -> std::sync::Arc<egui::Galley> {
    let layout = |s: String| ui.painter().layout_no_wrap(s, font(token), color);
    let full = layout(text.to_owned());
    if how == Elide::None || full.size().x <= width {
        return full;
    }
    let chars: Vec<char> = text.chars().collect();
    let tail = match how {
        Elide::End => 0,
        _ => MIDDLE_TAIL.min(chars.len() / 2),
    };
    let candidate = |head: usize| -> String {
        chars[..head]
            .iter()
            .chain(std::iter::once(&ELLIPSIS))
            .chain(&chars[chars.len() - tail..])
            .collect()
    };
    // Width grows with the head, so the longest head that fits is found by bisection.
    let (mut lo, mut hi) = (0, chars.len() - tail);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if layout(candidate(mid)).size().x <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let best = layout(candidate(lo));
    if best.size().x <= width {
        best
    } else {
        layout(ELLIPSIS.to_string())
    }
}
