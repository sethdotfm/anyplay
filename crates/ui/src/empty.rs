//! The Empty state: the picture area holds OPEN FILE, OPEN CAMERA and one line of help and the version (SPEC 7.2).

use crate::action::Action;
use crate::labels;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::font;
use egui::{Align, Layout, Rect, RichText, Ui, UiBuilder};

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center)),
    );
    let ui = &mut child;
    let version = &cx.vm.top_bar.version;
    let lines = if version.is_empty() { 1.0 } else { 2.0 };
    let content_height =
        theme::AP_TRANSPORT_H + lines * (theme::SPACE_6 + theme::BODY.size * 1.4) - theme::SPACE_6;
    ui.add_space(((rect.height() - content_height) / 2.0).max(0.0));
    ui.spacing_mut().item_spacing = egui::vec2(theme::SPACE_6, theme::SPACE_6);
    // Both buttons side by side, centered. Measure first so the pair stays centered.
    let widths = [labels::OPEN_FILE, labels::OPEN_CAMERA].map(|l| {
        let g = ui
            .painter()
            .layout_no_wrap(l.to_owned(), font(&theme::BUTTON), theme::TEXT);
        g.size().x + 2.0 * theme::SPACE_8
    });
    let row = widths[0] + widths[1] + theme::SPACE_6;
    ui.horizontal(|ui| {
        ui.add_space(((rect.width() - row) / 2.0).max(0.0));
        if Button::new(labels::OPEN_FILE)
            .size(Size::Large)
            .key_hint(&cx.key_open_file)
            .show(ui)
            .pressed
        {
            cx.actions.push(Action::OpenFileDialog);
        }
        if Button::new(labels::OPEN_CAMERA)
            .size(Size::Large)
            .key_hint(&cx.key_open_camera)
            .show(ui)
            .pressed
        {
            cx.actions.push(Action::OpenCamera);
        }
    });
    ui.label(
        RichText::new(labels::HELP_EMPTY)
            .font(font(&theme::BODY))
            .color(theme::TEXT_MUTED),
    );
    if !version.is_empty() {
        ui.label(
            RichText::new(version)
                .font(font(&theme::BODY))
                .color(theme::TEXT_MUTED),
        );
    }
}
