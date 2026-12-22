//! The tab bar and the body below it (SPEC 7.8). Each tab draws its own rows inside `body`.

use crate::action::Action;
use crate::labels;
use crate::model::{Session, Tab};
use crate::panels::{
    audio_tab, captions_tab, color_tab, file_tab, metadata_tab, scopes_tab, video_tab,
};
use crate::shell::{Cx, ViewState};
use crate::theme;
use crate::widgets::{focus_ring, font};
use egui::{
    CornerRadius, CursorIcon, Key, PointerButton, Rect, Role, ScrollArea, Sense, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};

/// The caption over analyzed results: ANALYZED, with IN and OUT when the run read a range.
pub fn analyzed_caption(vm: &crate::model::ViewModel) -> String {
    let range = vm.analyzed_range.map(|(a, b)| {
        (
            crate::panels::timeline::timecode_at(&vm.transport, a),
            crate::panels::timeline::timecode_at(&vm.transport, b),
        )
    });
    // The results keep the name of the track they measured, also after a change of track.
    match (&vm.analyzed_track, &range) {
        (Some(t), r) => {
            labels::analyzed_track(t, r.as_ref().map(|(a, b)| (a.as_str(), b.as_str())))
        }
        (None, Some((a, b))) => labels::analyzed_range(a, b),
        (None, None) => labels::ANALYZED.to_owned(),
    }
}

/// The tab strip, with its divider on the bottom edge.
pub fn bar(tabs: Rect) -> Rect {
    Rect::from_min_size(
        pos2(tabs.left() + theme::SPACE_5, tabs.top() + theme::SPACE_2),
        vec2(tabs.width() - 2.0 * theme::SPACE_5, theme::TAB_H),
    )
}

/// The area under the strip.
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

/// The rect that a tab's rows use, inside the frame. Little vertical padding: nine rows must
/// fit at 1440 x 900.
pub fn content(tabs: Rect) -> Rect {
    body(tabs).shrink2(vec2(theme::SPACE_5, theme::SPACE_2))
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
            // The solid bar takes its width from the rows, so they stop at its left edge.
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Widths of the tabs: each label plus its padding, and the spare width shared equally. A narrow
/// column has no room for the full padding of seven labels, so there the padding shrinks.
fn widths(ui: &Ui, strip: f32) -> Vec<f32> {
    let text: Vec<f32> = Tab::ALL
        .iter()
        .map(|t| {
            ui.painter()
                .layout_no_wrap(t.label().to_owned(), font(&theme::TAB), theme::now().text)
                .size()
                .x
        })
        .collect();
    let room = (strip - text.iter().sum::<f32>()).max(0.0) / text.len() as f32;
    let pad = (room / 2.0).min(theme::TAB_PAD_X);
    let spare = room - 2.0 * pad;
    text.into_iter().map(|w| w + 2.0 * pad + spare).collect()
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let bar = bar(rect);
    // A stream has facts for FILE; a camera has none, so the view never rests on it.
    let no_file = cx.vm.session == Session::Live && cx.vm.stream.is_none();
    if no_file && cx.view.tab == Tab::File {
        cx.view.tab = Tab::Video;
    }
    ui.painter().line_segment(
        [
            pos2(bar.left(), bar.bottom() - 0.5),
            pos2(bar.right(), bar.bottom() - 0.5),
        ],
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
    let mut x = bar.left();
    for (tab, width) in Tab::ALL.into_iter().zip(widths(ui, bar.width())) {
        // The last cell ends on the strip edge: the sum of the widths can differ by a rounding error.
        let width = if (x + width - bar.right()).abs() < 0.01 {
            bar.right() - x
        } else {
            width
        };
        let cell = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
        x += width;
        let enabled = ui.is_enabled() && !(no_file && tab == Tab::File);
        let current = cx.view.tab == tab;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(cell, ui.scope_id().with(("tab", tab as u8)), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tab.label()));
        let hovered = enabled && response.hovered();
        if hovered {
            ui.painter().rect_filled(
                cell,
                CornerRadius::same(theme::RADIUS_CONTROL as u8),
                theme::now().surface_hover,
            );
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let color = match (enabled, current) {
            (false, _) => theme::now().text_disabled,
            (true, true) => theme::now().current,
            (true, false) => theme::now().text,
        };
        let galley = ui
            .painter()
            .layout_no_wrap(tab.label().to_owned(), font(&theme::TAB), color);
        ui.painter()
            .galley(cell.center() - galley.size() / 2.0, galley, color);
        if current && enabled {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    pos2(cell.left(), cell.bottom() - theme::TAB_LINE_HEIGHT),
                    cell.right_bottom(),
                ),
                CornerRadius::ZERO,
                theme::now().current,
            );
        }
        if enabled && response.has_focus() {
            focus_ring(ui, cell);
        }
        // The press counts when the pointer goes down, as for a button.
        let pressed = hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
            || enabled
                && response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        if pressed {
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
    }
    crate::widgets::graph::clear_zoom_without_results(ui.ctx(), cx.vm);
    let inner = content(rect);
    match cx.view.tab {
        Tab::File => file_tab::show(ui, cx, inner),
        Tab::Video => video_tab::show(ui, cx, inner),
        Tab::Audio => audio_tab::show(ui, cx, inner),
        Tab::Color => color_tab::show(ui, cx, inner),
        Tab::Metadata => metadata_tab::show(ui, cx, inner),
        Tab::Scopes => scopes_tab::show(ui, cx, inner),
        Tab::Captions => captions_tab::show(ui, cx, inner),
    }
}
