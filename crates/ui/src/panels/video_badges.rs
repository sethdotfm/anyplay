//! The badges at the top left of the picture (SPEC 7.9): small outlined tags.

use crate::shell::Cx;
use crate::theme;
use crate::widgets::font;
use egui::{CornerRadius, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

const PAD_X: f32 = theme::S2;
const PAD_Y: f32 = theme::S1;

/// Draws the model's badges in a row from the top left of `video`, the letterboxed picture.
pub fn show(ui: &mut Ui, cx: &mut Cx, video: Rect) {
    let mut x = video.left() + theme::S3;
    let y = video.top() + theme::S3;
    for badge in &cx.vm.picture.badges {
        let color = if badge.caution {
            theme::CAUTION_AMBER
        } else {
            theme::TEXT_SECONDARY
        };
        let galley = ui
            .painter()
            .layout_no_wrap(badge.text.clone(), font(&theme::LABEL), color);
        let size = galley.size() + vec2(2.0 * PAD_X, 2.0 * PAD_Y);
        let rect = Rect::from_min_size(pos2(x, y), size);
        if rect.right() > video.right() - theme::S3 {
            break;
        }
        let radius = CornerRadius::same(theme::RADIUS_SM as u8);
        ui.painter().rect_filled(rect, radius, theme::PANEL);
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.0, color), StrokeKind::Inside);
        ui.painter()
            .galley(rect.min + vec2(PAD_X, PAD_Y), galley, color);
        x = rect.right() + theme::S1;
    }
}
