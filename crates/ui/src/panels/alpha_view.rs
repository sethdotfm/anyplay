//! The ALPHA VIEW control at the top right of the picture, and where each view puts the picture
//! (SPEC 7.15).

use crate::action::Action;
use crate::labels;
use crate::model::AlphaView;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::at;
use crate::widgets::button::{Button, Size};
use egui::{Align2, Area, Key, Order, Rect, Ui, pos2, vec2};

/// The control, inset from the top right corner of the picture area.
pub fn control_rect(picture: Rect) -> Rect {
    Rect::from_min_size(
        pos2(
            picture.right() - theme::S3 - theme::ALPHA_VIEW_WIDTH,
            picture.top() + theme::S3,
        ),
        vec2(theme::ALPHA_VIEW_WIDTH, theme::BUTTON_COMPACT_HEIGHT),
    )
}

fn fit(area: Rect, aspect: f32) -> Rect {
    if aspect <= 0.0 || area.width() <= 0.0 || area.height() <= 0.0 {
        return area;
    }
    let size = if area.width() / area.height() > aspect {
        vec2(area.height() * aspect, area.height())
    } else {
        vec2(area.width(), area.width() / aspect)
    };
    Rect::from_center_size(area.center(), size)
}

/// Where the picture goes in `area` for `view`. FILL + KEY gives the fill rect, then the key rect,
/// each letterboxed in its half.
pub fn video_rects(area: Rect, aspect: f32, view: AlphaView) -> Vec<Rect> {
    match view {
        AlphaView::Fill | AlphaView::Key => vec![fit(area, aspect)],
        AlphaView::FillKey => {
            let mid = area.center().x;
            let left = Rect::from_min_max(area.min, pos2(mid, area.bottom()));
            let right = Rect::from_min_max(pos2(mid, area.top()), area.max);
            vec![fit(left, aspect), fit(right, aspect)]
        }
    }
}

/// The control sits above the picture, which the app paints in a layer over the shell, so it
/// has its own foreground area. It reads its own key, as the meters read 1 to 0.
pub fn show(ui: &mut Ui, cx: &mut Cx, picture: Rect) {
    let p = &cx.vm.picture;
    // The sheet, the drop overlay and the fault list cover this corner.
    let covered = cx.vm.settings_open || cx.vm.drop.is_some() || cx.view.fault_list_open;
    if !p.alpha || p.error.is_some() || covered {
        return;
    }
    let view = p.alpha_view;
    let key = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::A));
    let rect = control_rect(picture);
    let pressed = Area::new(ui.scope_id().with("alpha_view"))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .pivot(Align2::LEFT_TOP)
        .show(ui.ctx(), |ui| {
            at(ui, rect, |ui| {
                Button::new(view.label())
                    .size(Size::Compact)
                    .width(theme::ALPHA_VIEW_WIDTH)
                    .selected(view != AlphaView::Fill)
                    .key_hint(labels::KEY_A)
                    .show(ui)
                    .pressed
            })
        })
        .inner;
    if pressed || key {
        cx.actions.push(Action::SetAlphaView(view.next()));
    }
}
