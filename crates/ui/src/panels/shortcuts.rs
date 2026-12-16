//! The shortcuts panel: every bound key with what it does, in two columns. One row for each
//! entry of the key table in `app`, so the list cannot drift from the handlers.

use crate::labels;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::{font, menu};
use egui::{
    Align2, Area, CornerRadius, Frame, Margin, Order, PointerButton, Rect, Sense, Stroke, Ui, pos2,
    vec2,
};

/// Width of one column of the panel.
const COLUMN_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 28.0;

pub fn show(ui: &mut Ui, cx: &mut Cx, window: Rect) {
    let open = cx.view.shortcuts_open;
    let ctx = ui.ctx().clone();
    let v = menu::presence(&ctx, ui.scope_id().with("shortcuts_presence"), open);
    if v <= 0.0 {
        return;
    }
    let rows = &cx.vm.shortcuts;
    let per_column = rows.len().div_ceil(2).max(1);
    let area = Area::new(ui.scope_id().with("shortcuts_panel"))
        .order(Order::Foreground)
        .fixed_pos(window.center() + vec2(0.0, menu::slide(v)))
        .pivot(Align2::CENTER_CENTER)
        .constrain(false)
        .interactable(open)
        .show(&ctx, |ui| {
            ui.multiply_opacity(menu::fade(v));
            Frame::new()
                .fill(theme::now().surface_overlay)
                .stroke(Stroke::new(theme::STROKE, theme::now().shadow_rim))
                .shadow(theme::now().overlay_shadow())
                .corner_radius(CornerRadius::same(theme::RADIUS_PANEL as u8))
                .inner_margin(Margin::symmetric(
                    theme::SPACE_6 as i8,
                    theme::SPACE_5 as i8,
                ))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let width = 2.0 * COLUMN_WIDTH + theme::SPACE_8;
                    ui.set_width(width);
                    let title = ui.painter().layout_no_wrap(
                        labels::SHORTCUTS.to_owned(),
                        font(&theme::LABEL),
                        theme::now().text,
                    );
                    let (title_rect, _) =
                        ui.allocate_exact_size(vec2(width, title.size().y), Sense::hover());
                    ui.painter()
                        .galley(title_rect.min, title, theme::now().text);
                    ui.add_space(theme::SPACE_4);
                    let (body, _) = ui.allocate_exact_size(
                        vec2(width, per_column as f32 * ROW_HEIGHT),
                        Sense::hover(),
                    );
                    for (i, row) in rows.iter().enumerate() {
                        let (column, line) = (i / per_column, i % per_column);
                        let left = body.left() + column as f32 * (COLUMN_WIDTH + theme::SPACE_8);
                        let cell = Rect::from_min_size(
                            pos2(left, body.top() + line as f32 * ROW_HEIGHT),
                            vec2(COLUMN_WIDTH, ROW_HEIGHT),
                        );
                        let what = ui.painter().layout_no_wrap(
                            row.what.clone(),
                            font(&theme::BODY),
                            theme::now().text,
                        );
                        ui.painter().galley(
                            pos2(cell.left(), cell.center().y - what.size().y / 2.0),
                            what,
                            theme::now().text,
                        );
                        let keys = ui.painter().layout_no_wrap(
                            row.keys.clone(),
                            font(&theme::DATA),
                            theme::now().text_muted,
                        );
                        ui.painter().galley(
                            pos2(
                                cell.right() - keys.size().x,
                                cell.center().y - keys.size().y / 2.0,
                            ),
                            keys,
                            theme::now().text_muted,
                        );
                    }
                })
                .response
                .rect
        });
    // A press outside the panel closes it, like the settings panel.
    let pressed_outside = open
        && ctx.input(|i| {
            i.pointer.button_pressed(PointerButton::Primary)
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.inner.contains(p))
        });
    if pressed_outside {
        cx.view.shortcuts_open = false;
    }
}
