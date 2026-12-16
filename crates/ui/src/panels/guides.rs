//! The safe-area guides on the picture (SPEC 7.17). No control and no row: the G key toggles
//! them, as A does for the alpha view, and they are drawn over the video only.

use crate::action::Action;
use crate::labels;
use crate::panels::alpha_view;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::font;
use egui::{Key, LayerId, Order, Rect, Stroke, StrokeKind, Ui, pos2};

/// Share of the picture each frame keeps: action safe 90%, title safe 80% (SMPTE RP 218).
const ACTION_SAFE: f32 = 0.90;
const TITLE_SAFE: f32 = 0.80;

/// The video inset to `share` of its width and height, about the same center.
pub fn safe_rect(video: Rect, share: f32) -> Rect {
    Rect::from_center_size(video.center(), video.size() * share)
}

pub fn show(ui: &mut Ui, cx: &mut Cx, picture: Rect) {
    let p = &cx.vm.picture;
    // The sheet, the drop overlay and an error cover the picture.
    if p.error.is_some() || cx.vm.settings_open || cx.vm.drop.is_some() {
        return;
    }
    let key = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::G));
    if key {
        cx.actions.push(Action::SetGuides(!p.guides));
    }
    if !p.guides {
        return;
    }
    // The app paints the video in a layer over the shell, so the guides need a layer above it.
    let painter = ui.ctx().layer_painter(LayerId::new(
        Order::Foreground,
        ui.scope_id().with("guides"),
    ));
    let stroke = Stroke::new(theme::STROKE, theme::now().text_muted);
    for video in alpha_view::video_rects(picture, p.aspect, p.alpha_view) {
        for (share, label) in [
            (ACTION_SAFE, labels::ACTION_SAFE),
            (TITLE_SAFE, labels::TITLE_SAFE),
        ] {
            let frame = safe_rect(video, share);
            painter.rect_stroke(frame, 0.0, stroke, StrokeKind::Inside);
            painter.text(
                pos2(frame.left() + theme::SPACE_2, frame.top() + theme::SPACE_2),
                egui::Align2::LEFT_TOP,
                label,
                font(&theme::TAG),
                theme::now().text_muted,
            );
        }
    }
}
