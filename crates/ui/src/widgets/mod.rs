pub mod button;
pub mod graph;
pub mod readout_table;

use crate::{fonts, theme::TextToken};

/// The font for a type token, with the weight mapped to the bundled face.
pub fn font(token: &TextToken) -> egui::FontId {
    egui::FontId::new(token.size, fonts::family(token.face, token.weight))
}

/// The focus ring of DESIGN.md: 2 px select-cyan, 2 px outside the control.
pub fn focus_ring(ui: &egui::Ui, rect: egui::Rect) {
    use crate::theme;
    // The stroke is centered, so 3 px out puts its inner edge 2 px from the control.
    let ring = rect.expand(3.0);
    ui.painter().with_clip_rect(ring.expand(2.0)).rect_stroke(
        ring,
        egui::CornerRadius::same((theme::RADIUS_MD + 3.0) as u8),
        egui::Stroke::new(2.0, theme::SELECT_CYAN),
        egui::StrokeKind::Middle,
    );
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
