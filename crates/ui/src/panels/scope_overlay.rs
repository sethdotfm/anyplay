//! Over the picture: the scope overlay (SPEC 7.16). The overlay and the S key work only while a
//! picture shows. The picture sits in a layer that `app` paints over the shell, so the overlay has
//! its own foreground area, as the ALPHA VIEW control has.

use crate::action::Action;
use crate::model::{Session, ViewModel};
use crate::panels::scopes_tab;
use crate::shell::Cx;
use crate::theme;
use egui::{Align2, Area, Key, Order, Rect, Ui, pos2, vec2};

/// The default width of one scope in the overlay.
pub const OVERLAY_WIDTH: f32 = 320.0;
pub const OVERLAY_HEIGHT: f32 = 200.0;

/// The default width of an overlay of `count` scopes in `room`: 320 px each, and at most
/// `count / (count + 1)` of the room, so one scope takes half of it as before.
pub fn default_width(count: usize, room: f32) -> f32 {
    let n = count.max(1) as f32;
    (OVERLAY_WIDTH * n).min(room * n / (n + 1.0))
}

/// The scopes side by side in one strip, `gap` apart.
pub fn strip_cells(body: Rect, count: usize) -> Vec<Rect> {
    let gap = theme::SPACE_1;
    let n = count.max(1) as f32;
    let w = (body.width() - gap * (n - 1.0)) / n;
    (0..count)
        .map(|i| {
            Rect::from_min_size(
                pos2(body.left() + i as f32 * (w + gap), body.top()),
                vec2(w, body.height()),
            )
        })
        .collect()
}

/// The bottom left corner of the picture area, clear of the ALPHA VIEW control at the top right.
pub fn overlay_rect(picture: Rect, count: usize) -> Rect {
    let size = vec2(
        default_width(count, picture.width()),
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

/// A picture is there to scope: not the empty state, and no error in the picture area.
pub fn has_picture(vm: &ViewModel) -> bool {
    vm.session != Session::Empty && vm.picture.error.is_none()
}

/// The overlay is on and nothing covers it (SPEC 7.16).
pub fn overlay_shows(vm: &ViewModel) -> bool {
    has_picture(vm) && vm.scopes.overlay && !vm.settings_open && vm.drop.is_none()
}

/// S shows or hides the overlay, windowed and in fullscreen.
pub fn key(ui: &Ui, cx: &mut Cx) {
    if !has_picture(cx.vm) {
        return;
    }
    let key = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::S));
    if key {
        cx.actions
            .push(Action::SetScopeOverlay(!cx.vm.scopes.overlay));
    }
}

/// The scopes in a fullscreen overlay body. The frame, the drag and HIDE belong to the shell.
pub fn paint_body(ui: &mut Ui, vm: &ViewModel, body: Rect, id: egui::Id) {
    ui.set_clip_rect(body);
    let cells = strip_cells(body, vm.scopes.kinds.len());
    scopes_tab::paint_all(ui, &cells, &vm.scopes, id);
}

pub fn show(ui: &mut Ui, cx: &mut Cx, picture: Rect) {
    let vm = cx.vm;
    key(ui, cx);
    if !overlay_shows(vm) {
        return;
    }
    let rect = overlay_rect(picture, vm.scopes.kinds.len());
    let id = ui.scope_id().with("scope_overlay");
    Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .pivot(Align2::LEFT_TOP)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(rect);
            let cells = strip_cells(rect, vm.scopes.kinds.len());
            scopes_tab::paint_all(ui, &cells, &vm.scopes, id.with("tex"));
        });
}
