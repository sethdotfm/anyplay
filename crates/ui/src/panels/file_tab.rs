//! The FILE tab: the NAME row, header fields, then MEASURE FILE with progress, CANCEL and its results.

use crate::action::Action;
use crate::labels;
use crate::model::{Job, Session};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::readout_table::{self, caption};
use crate::widgets::{at, font, graph};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Rect, Sense, Ui, pos2, vec2};

/// Room for the MEASURE FILE row: the button and two lines of help beside it.
const ACTION_ROW_HEIGHT: f32 = theme::CONTROL_H;

/// A wrapped line of body text at the top left of `rect`.
fn wrapped(ui: &Ui, rect: Rect, text: &str, color: Color32) {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat::simple(font(&theme::BODY), color),
    );
    job.wrap.max_width = rect.width();
    let galley = ui.painter().layout_job(job);
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(pos2(rect.left(), y), galley, color);
}

/// The row where the button sits, with help or the job state beside it.
fn action_row(ui: &mut Ui) -> Rect {
    ui.add_space(theme::SPACE_5);
    let (row, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), ACTION_ROW_HEIGHT),
        Sense::hover(),
    );
    row
}

fn measure_button(ui: &mut Ui, cx: &mut Cx, row: Rect) -> f32 {
    let width = {
        let g = ui.painter().layout_no_wrap(
            labels::MEASURE_FILE.to_owned(),
            font(&theme::BUTTON),
            theme::TEXT,
        );
        g.size().x + 2.0 * theme::BUTTON_COMPACT_PAD_X
    };
    let rect = Rect::from_min_size(row.min, vec2(width, row.height()));
    let pressed = at(ui, rect, |ui| {
        Button::new(labels::MEASURE_FILE)
            .size(Size::Compact)
            .show(ui)
            .pressed
    });
    if pressed {
        cx.actions.push(Action::MeasureFile);
    }
    rect.right()
}

/// The NAME row. The name comes from outside AnyPlay, so it wraps and shows whole.
fn name_row(ui: &mut Ui, name: &str) {
    let width = ui.available_width();
    let label = ui.painter().layout_no_wrap(
        labels::NAME.to_owned(),
        font(&theme::BODY),
        theme::TEXT_MUTED,
    );
    let mut job = LayoutJob::single_section(
        name.to_owned(),
        TextFormat::simple(font(&theme::DATA), theme::TEXT),
    );
    job.wrap.max_width = width * (1.0 - readout_table::NAME_FRACTION) - theme::SPACE_4;
    job.wrap.break_anywhere = true;
    job.halign = egui::Align::RIGHT;
    let value = ui.painter().layout_job(job);
    let height = (value.size().y + 2.0 * theme::SPACE_3).max(readout_table::ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().galley(
        pos2(
            row.left(),
            row.top() + (readout_table::ROW_HEIGHT - label.size().y) / 2.0,
        ),
        label,
        theme::TEXT_MUTED,
    );
    // A right-aligned galley is anchored at its right edge.
    ui.painter().galley(
        pos2(row.right(), row.center().y - value.size().y / 2.0),
        value,
        theme::TEXT,
    );
    ui.painter().line_segment(
        [row.left_bottom(), row.right_bottom()],
        egui::Stroke::new(1.0, theme::AP_METER_TRACK),
    );
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let live = cx.vm.session == Session::Live;
    let tab = &cx.vm.tabs.file;
    scrolled(ui, rect, |ui| {
        name_row(ui, &cx.vm.top_bar.name);
        readout_table::show_rows(ui, &tab.rows);
        if live {
            return;
        }
        match &cx.vm.job {
            Job::Running { percent } => {
                let row = action_row(ui);
                let shown = format!("{:.0} %", percent.clamp(0.0, 100.0));
                let galley = ui
                    .painter()
                    .layout_no_wrap(shown, font(&theme::READOUT), theme::TEXT);
                let size = galley.size();
                ui.painter().galley(
                    pos2(row.left(), row.center().y - size.y / 2.0),
                    galley,
                    theme::TEXT,
                );
                let cancel_w = ui
                    .painter()
                    .layout_no_wrap(labels::CANCEL.to_owned(), font(&theme::BUTTON), theme::TEXT)
                    .size()
                    .x
                    + 2.0 * theme::BUTTON_COMPACT_PAD_X;
                let cancel = Rect::from_min_size(
                    pos2(row.left() + size.x + theme::SPACE_5, row.top()),
                    vec2(cancel_w, row.height()),
                );
                if at(ui, cancel, |ui| {
                    Button::new(labels::CANCEL)
                        .size(Size::Compact)
                        .show(ui)
                        .pressed
                }) {
                    cx.actions.push(Action::CancelJob);
                }
            }
            Job::Failed { reason } => {
                ui.add_space(theme::SPACE_5);
                let width = ui.available_width();
                let title = ui.painter().layout_no_wrap(
                    labels::MEASUREMENT_FAILED.to_owned(),
                    font(&theme::LABEL),
                    theme::STATUS_ERROR,
                );
                let (area, _) = ui.allocate_exact_size(vec2(width, title.size().y), Sense::hover());
                ui.painter().galley(area.min, title, theme::STATUS_ERROR);
                let mut job = LayoutJob::single_section(
                    reason.clone(),
                    TextFormat::simple(font(&theme::BODY), theme::STATUS_ERROR),
                );
                job.wrap.max_width = width;
                let galley = ui.painter().layout_job(job);
                let (line, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                ui.painter().galley(line.min, galley, theme::STATUS_ERROR);
                let row = action_row(ui);
                measure_button(ui, cx, row);
            }
            Job::Idle | Job::Done => {
                if cx.vm.tabs.file.measured.is_none() {
                    let row = action_row(ui);
                    let right = measure_button(ui, cx, row);
                    let help = Rect::from_min_max(
                        pos2(right + theme::SPACE_4, row.top()),
                        row.right_bottom(),
                    );
                    wrapped(ui, help, labels::HELP_MEASURE, theme::TEXT_MUTED);
                }
            }
        }
        if let Some(m) = &cx.vm.tabs.file.measured {
            caption(ui, labels::MEASURED);
            let seconds = m.bit_rate_graph.iter().map(Vec::len).max().unwrap_or(0) as f64;
            // A scan in progress gives the first seconds only. The axis keeps the whole file.
            let duration = match &cx.vm.job {
                Job::Running { percent } if *percent > 0.0 => seconds * 100.0 / *percent as f64,
                _ => seconds,
            };
            graph::show(ui, &m.bit_rate_graph, duration);
            readout_table::show_rows(ui, &m.rows);
        }
    });
}
