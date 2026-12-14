pub mod button;

use crate::{fonts, theme::TextToken};

/// The font for a type token, with the weight mapped to the bundled face.
pub fn font(token: &TextToken) -> egui::FontId {
    egui::FontId::new(token.size, fonts::family(token.face, token.weight))
}
