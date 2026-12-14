pub mod button;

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
