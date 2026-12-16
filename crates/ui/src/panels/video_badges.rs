//! The badges at the top left of the picture (SPEC 7.9): small outlined tags.

use crate::model::Badge;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::font;
use egui::{CornerRadius, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

const PAD_X: f32 = theme::SPACE_4;
const PAD_Y: f32 = theme::SPACE_2;

/// Draws the model's badges in a row from the top left of `video`, the letterboxed picture.
pub fn show(ui: &mut Ui, cx: &mut Cx, video: Rect) {
    paint(ui.painter(), &cx.vm.picture.badges, video);
}

/// The badges on any painter. The app calls this on the painter that drew the picture, right
/// after it, so the tags sit on the picture: shapes of one layer keep the order they were added in.
pub fn paint(painter: &Painter, badges: &[Badge], video: Rect) {
    let mut x = video.left() + theme::SPACE_5;
    let y = video.top() + theme::SPACE_5;
    for badge in badges {
        let color = if badge.caution {
            theme::STATUS_WARN
        } else {
            theme::TEXT_MUTED
        };
        let galley = painter.layout_no_wrap(badge.text.clone(), font(&theme::LABEL), color);
        let size = galley.size() + vec2(2.0 * PAD_X, 2.0 * PAD_Y);
        let rect = Rect::from_min_size(pos2(x, y), size);
        if rect.right() > video.right() - theme::SPACE_5 {
            break;
        }
        let radius = CornerRadius::same(theme::RADIUS_MARK as u8);
        painter.rect_filled(rect, radius, theme::SURFACE_RAISED);
        painter.rect_stroke(rect, radius, Stroke::new(1.0, color), StrokeKind::Inside);
        painter.galley(rect.min + vec2(PAD_X, PAD_Y), galley, color);
        x = rect.right() + theme::SPACE_2;
    }
}
