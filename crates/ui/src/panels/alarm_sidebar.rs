//! The alarm sidebar of SPEC 7.4: every active annunciator in one column, newest at the top.

use crate::action::Action;
use crate::labels;
use crate::model::{Evidence, Fault, Level};
use crate::shell::Cx;
use crate::theme::{self, Face, TextToken};
use crate::widgets::{focus_ring, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, Galley, Key, Pos2, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo,
};
use std::sync::Arc;

const ANNUNCIATOR_TEXT: TextToken = TextToken {
    face: Face::Next,
    size: 14.0,
    weight: 600,
    letter_spacing: 0.04,
    line_height: None,
};

/// The view model lists faults in order of first occurrence, so the newest is the last.
pub fn newest_first(faults: &[Fault]) -> Vec<&Fault> {
    faults.iter().rev().collect()
}

/// `HH:MM:SS` of the first occurrence. A press seeks to the exact time, so whole seconds are enough here.
pub fn time_text(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.0) as u64
    } else {
        0
    };
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn level_color(level: Level) -> Color32 {
    match level {
        Level::Caution => theme::CAUTION_AMBER,
        Level::Warning => theme::WARNING_RED,
    }
}

fn wrapped(ui: &Ui, text: &str, token: &TextToken, color: Color32, width: f32) -> Arc<Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat::simple(font(token), color));
    job.wrap.max_width = width.max(0.0);
    ui.painter().layout_job(job)
}

fn go_to_evidence(cx: &mut Cx, fault: &Fault) {
    match fault.evidence() {
        Evidence::Time(t) => cx.actions.push(Action::SeekTo(t)),
        Evidence::Tab(tab) => {
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
        Evidence::Nothing => {}
    }
}

/// The dark "NO ALARM" annunciator. It holds the column so that the picture does not move.
fn no_alarm(ui: &mut Ui, width: f32) {
    let (row, _) =
        ui.allocate_exact_size(Vec2::new(width, theme::ANNUNCIATOR_HEIGHT), Sense::hover());
    let response = ui.interact(row, ui.scope_id().with("no_alarm"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, false, labels::NO_ALARM));
    let radius = CornerRadius::same(theme::RADIUS_MD as u8);
    let painter = ui.painter();
    painter.rect_filled(row, radius, theme::WINDOW);
    painter.rect_stroke(
        row,
        radius,
        Stroke::new(1.0, theme::DIVIDER),
        StrokeKind::Inside,
    );
    let g = painter.layout_no_wrap(
        labels::NO_ALARM.to_owned(),
        font(&ANNUNCIATOR_TEXT),
        theme::TEXT_DISABLED,
    );
    painter.galley(row.center() - g.size() / 2.0, g, theme::TEXT_DISABLED);
}

/// One annunciator row. Returns true on the frame it is pressed.
fn row(ui: &mut Ui, fault: &Fault, width: f32) -> bool {
    let label = fault.label();
    let pad = theme::S2;
    let text_left = theme::ALARM_LEVEL_BAR_WIDTH + pad;
    let text_w = width - text_left - pad;
    let name = wrapped(ui, &label, &ANNUNCIATOR_TEXT, theme::TEXT_PRIMARY, text_w);
    let time = fault.first_time.map(|t| {
        wrapped(
            ui,
            &time_text(t),
            &theme::DATA,
            theme::TEXT_SECONDARY,
            text_w,
        )
    });
    let content_h = name.size().y + time.as_ref().map_or(0.0, |g| theme::S1 + g.size().y);
    let height = (content_h + 2.0 * pad).max(theme::ANNUNCIATOR_HEIGHT);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("alarm", &label)), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));

    let fill = if enabled && response.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL
    };
    let r = theme::RADIUS_MD as u8;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(r), fill);
    let bar = Rect::from_min_size(
        rect.min,
        Vec2::new(theme::ALARM_LEVEL_BAR_WIDTH, rect.height()),
    );
    let bar_radius = CornerRadius {
        nw: r,
        sw: r,
        ne: 0,
        se: 0,
    };
    painter.rect_filled(bar, bar_radius, level_color(fault.level()));
    let mut y = rect.center().y - content_h / 2.0;
    let x = rect.left() + text_left;
    let name_h = name.size().y;
    painter.galley(Pos2::new(x, y), name, theme::TEXT_PRIMARY);
    if let Some(time) = time {
        y += name_h + theme::S1;
        painter.galley(Pos2::new(x, y), time, theme::TEXT_SECONDARY);
    }

    if !enabled {
        return false;
    }
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let key = response.has_focus()
        && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let pointer =
        response.hovered() && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    pointer || key
}

/// Draws the sidebar inside `rect`. The column scrolls when the rows do not fit.
pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let pad = theme::ALARM_SIDEBAR_PAD;
    let width = (rect.width() - 2.0 * pad).max(0.0);
    ScrollArea::vertical()
        .id_salt("alarm_sidebar")
        .auto_shrink([false, false])
        .max_height(rect.height())
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(pad);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    if cx.vm.faults.is_empty() {
                        no_alarm(ui, width);
                        return;
                    }
                    for (i, fault) in newest_first(&cx.vm.faults).into_iter().enumerate() {
                        if i > 0 {
                            ui.add_space(theme::S2);
                        }
                        if row(ui, fault, width) {
                            go_to_evidence(cx, fault);
                        }
                    }
                });
            });
            ui.add_space(pad);
        });
}
