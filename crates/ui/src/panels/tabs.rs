//! The tab bar and the body below it (SPEC 7.8). Each tab draws its own rows inside `body`.

use crate::action::Action;
use crate::model::Tab;
use crate::panels::{audio_tab, color_tab, file_tab, metadata_tab, video_tab};
use crate::shell::{Cx, ViewState};
use crate::theme;
use crate::widgets::at;
use crate::widgets::button::{Button, Size};
use egui::{CornerRadius, Rect, ScrollArea, Stroke, StrokeKind, Ui, pos2, vec2};

/// The tab buttons, as one row of equal widths.
pub fn bar(tabs: Rect) -> Rect {
    Rect::from_min_size(
        pos2(tabs.left() + theme::SPACE_5, tabs.top() + theme::SPACE_4),
        vec2(tabs.width() - 2.0 * theme::SPACE_5, theme::CONTROL_H),
    )
}

/// The framed area under the bar.
pub fn body(tabs: Rect) -> Rect {
    let bar = bar(tabs);
    Rect::from_min_max(
        pos2(bar.left(), bar.bottom() + theme::SPACE_2),
        pos2(
            bar.right(),
            (tabs.bottom() - theme::SPACE_5).max(bar.bottom() + theme::SPACE_2),
        ),
    )
}

/// The rect that a tab's rows use, inside the frame.
pub fn content(tabs: Rect) -> Rect {
    body(tabs).shrink(theme::SPACE_5)
}

/// An action that shows a tab from outside the panel, such as a press on a fault. The panels
/// that send it set the view themselves, and `app` calls this for the ones that it sends.
pub fn apply(view: &mut ViewState, action: &Action) {
    if let Action::ShowTab(tab) = action {
        view.tab = *tab;
    }
}

/// Lays `add` out in `rect` with a vertical scroll when the rows are taller than the rect.
pub fn scrolled(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(rect);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.set_width(rect.width());
            add(ui);
        });
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let bar = bar(rect);
    let gap = theme::SPACE_2;
    let width = (bar.width() - gap * (Tab::ALL.len() - 1) as f32) / Tab::ALL.len() as f32;
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(bar.left() + i as f32 * (width + gap), bar.top()),
            vec2(width, bar.height()),
        );
        let pressed = at(ui, cell, |ui| {
            Button::new(tab.label())
                .size(Size::Compact)
                .width(width)
                .current(cx.view.tab == tab)
                .show(ui)
                .pressed
        });
        if pressed {
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
    }
    let frame = body(rect);
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    ui.painter().rect_filled(frame, radius, theme::SURFACE_BASE);
    ui.painter().rect_stroke(
        frame,
        radius,
        Stroke::new(1.0, theme::EDGE_SOFT),
        StrokeKind::Inside,
    );
    let inner = content(rect);
    match cx.view.tab {
        Tab::File => file_tab::show(ui, cx, inner),
        Tab::Video => video_tab::show(ui, cx, inner),
        Tab::Audio => audio_tab::show(ui, cx, inner),
        Tab::Color => color_tab::show(ui, cx, inner),
        Tab::Metadata => metadata_tab::show(ui, cx, inner),
    }
}
