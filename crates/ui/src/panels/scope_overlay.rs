//! Over the picture: the scope overlay (SPEC 7.16). The overlay and the S key work only while a
//! picture shows. The picture sits in a layer that `app` paints over the shell, so the overlay has
//! its own foreground area, as the ALPHA VIEW control has.

use crate::action::Action;
use crate::model::Session;
use crate::panels::scopes_tab;
use crate::shell::Cx;
use crate::theme;
use egui::{Align2, Area, Key, Order, Rect, Ui, pos2, vec2};

pub const OVERLAY_WIDTH: f32 = 320.0;
pub const OVERLAY_HEIGHT: f32 = 200.0;

/// The bottom left corner of the picture area, clear of the ALPHA VIEW control at the top right.
pub fn overlay_rect(picture: Rect) -> Rect {
    let size = vec2(
        OVERLAY_WIDTH.min(picture.width() / 2.0),
        OVERLAY_HEIGHT.min(picture.height() / 2.0),
    );
    Rect::from_min_size(
        pos2(
            picture.left() + theme::SPACE_5,
            picture.bottom() - theme::SPACE_5 - size.y,
        ),
        size,
    )
}

pub fn show(ui: &mut Ui, cx: &mut Cx, picture: Rect) {
    let vm = cx.vm;
    // No picture, no scope: the empty state and an error in the picture area show none.
    if vm.session == Session::Empty || vm.picture.error.is_some() {
        return;
    }
    let key = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::S));
    if key {
        cx.actions.push(Action::SetScopeOverlay(!vm.scopes.overlay));
    }
    let covered = vm.settings_open || vm.drop.is_some();
    if !vm.scopes.overlay || covered {
        return;
    }
    let rect = overlay_rect(picture);
    let id = ui.scope_id().with("scope_overlay");
    Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .pivot(Align2::LEFT_TOP)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(rect);
            scopes_tab::paint(ui, rect, &vm.scopes, id.with("tex"));
        });
}
