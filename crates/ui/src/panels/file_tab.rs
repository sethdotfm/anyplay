//! The FILE tab: the ANALYZE row, the NAME row, header fields, then the results of ANALYZE FILE.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{Job, Session, Tab};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size, caret_button, caret_width, compact_width};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::readout_table::{self, caption};
use crate::widgets::{Elide, at, elide, font, graph, spinner};
use egui::text::{LayoutJob, TextFormat};
use egui::{Rect, Sense, Ui, pos2, vec2};

/// ANALYZE with its menu, or the job name, percentage and CANCEL while the jobs run. The row
/// keeps its height in both states, so the table under it does not move.
fn analyze_row(ui: &mut Ui, cx: &mut Cx) {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(
        vec2(width, theme::CONTROL_H + 2.0 * theme::SPACE_2),
        Sense::hover(),
    );
    let slot = row.shrink2(vec2(0.0, theme::SPACE_2));
    let running = match &cx.vm.job {
        Job::Running { percent } => Some(*percent),
        _ => None,
    };
    if let Some(percent) = running {
        cx.view.analyze_menu = false;
        let cancel_w = compact_width(ui, labels::CANCEL);
        let cancel = Rect::from_min_size(
            pos2(slot.right() - cancel_w, slot.top()),
            vec2(cancel_w, slot.height()),
        );
        if at(ui, cancel, |ui| {
            Button::new(labels::CANCEL)
                .size(Size::Compact)
                .show(ui)
                .pressed
        }) {
            cx.actions.push(Action::CancelJob);
        }
        let pct = ui.painter().layout_no_wrap(
            format!("{:.0} %", percent.clamp(0.0, 100.0)),
            font(&theme::DATA),
            theme::now().text,
        );
        let x = cancel.left() - theme::SPACE_4 - pct.size().x;
        ui.painter().galley(
            pos2(x, slot.center().y - pct.size().y / 2.0),
            pct,
            theme::now().text,
        );
        let job_name = if cx.vm.analyzed_range.is_some() {
            labels::ANALYZE_RANGE
        } else {
            labels::ANALYZE_FILE
        };
        let spin_w = theme::SPINNER_SIZE + theme::SPACE_4;
        let room = (x - theme::SPACE_4 - slot.left() - spin_w).max(0.0);
        let name = elide(
            ui,
            job_name,
            &theme::BODY,
            theme::now().text,
            room,
            Elide::Middle,
        );
        let nx = x - theme::SPACE_4 - name.size().x;
        ui.painter().galley(
            pos2(nx, slot.center().y - name.size().y / 2.0),
            name,
            theme::now().text,
        );
        spinner(
            ui,
            pos2(
                nx - theme::SPACE_4 - theme::SPINNER_SIZE / 2.0,
                slot.center().y,
            ),
            theme::now().text,
        );
        return;
    }
    let w = caret_width(ui, labels::ANALYZE);
    let button = Rect::from_min_size(slot.min, vec2(w, slot.height()));
    let open = cx.view.analyze_menu;
    if caret_button(
        ui,
        button,
        labels::ANALYZE,
        open,
        Some(theme::now().status_warn),
    ) {
        cx.view.analyze_menu = !open;
    }
    if cx.view.analyze_menu {
        analyze_menu(ui, cx, button);
    }
}

/// ANALYZE FILE and ANALYZE RANGE, each with the length of its work. The range row stays off
/// until a range exists.
fn analyze_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let length = cx.vm.top_bar.file_length.clone();
    let range_length = cx.vm.top_bar.range_length.clone();
    let mut file = Item::new(labels::ANALYZE_FILE).key_hint(labels::HELP_ANALYZE);
    if let Some(l) = &length {
        file = file.detail(l);
    }
    let mut range = Item::new(labels::ANALYZE_RANGE)
        .key_hint(labels::HELP_ANALYZE_RANGE)
        .enabled(range_length.is_some());
    if let Some(l) = &range_length {
        range = range.detail(l);
    }
    let out = Menu::new(ui.scope_id().with("analyze_menu"), anchor)
        .size(Size::Compact)
        .items(vec![file, range])
        .show(ui);
    match out.chosen {
        Some(0) => cx.actions.push(Action::AnalyzeFile),
        Some(1) => cx.actions.push(Action::AnalyzeRange),
        _ => {}
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.analyze_menu = false;
    }
}

/// The NAME row. The name comes from outside AnyPlay, so it wraps and shows whole.
fn name_row(ui: &mut Ui, name: &str) {
    let width = ui.available_width();
    let label = ui.painter().layout_no_wrap(
        labels::NAME.to_owned(),
        font(&theme::BODY),
        theme::now().text_muted,
    );
    let mut job = LayoutJob::single_section(
        name.to_owned(),
        TextFormat::simple(font(&theme::DATA), theme::now().text),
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
        theme::now().text_muted,
    );
    // A right-aligned galley is anchored at its right edge.
    ui.painter().galley(
        pos2(row.right(), row.center().y - value.size().y / 2.0),
        value,
        theme::now().text,
    );
    ui.painter().line_segment(
        [row.left_bottom(), row.right_bottom()],
        egui::Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
    );
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let live = cx.vm.session == Session::Live;
    let tab = &cx.vm.tabs.file;
    scrolled(ui, rect, |ui| {
        if cx.vm.session == Session::File {
            analyze_row(ui, cx);
        } else {
            cx.view.analyze_menu = false;
        }
        name_row(ui, &cx.vm.top_bar.name);
        readout_table::show_rows(ui, &tab.rows);
        if !tab.photo.is_empty() {
            caption(ui, labels::PHOTO);
            readout_table::show_rows(ui, &tab.photo);
        }
        if live {
            return;
        }
        if let Job::Failed { reason } = &cx.vm.job {
            ui.add_space(theme::SPACE_5);
            let width = ui.available_width();
            let title = ui.painter().layout_no_wrap(
                labels::ANALYSIS_FAILED.to_owned(),
                font(&theme::LABEL),
                theme::now().status_error,
            );
            let (area, _) = ui.allocate_exact_size(vec2(width, title.size().y), Sense::hover());
            ui.painter()
                .galley(area.min, title, theme::now().status_error);
            let mut job = LayoutJob::single_section(
                reason.clone(),
                TextFormat::simple(font(&theme::BODY), theme::now().status_error),
            );
            job.wrap.max_width = width;
            let galley = ui.painter().layout_job(job);
            let (line, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter()
                .galley(line.min, galley, theme::now().status_error);
        }
        if let Some(m) = &cx.vm.tabs.file.measured {
            let owner = (cx.vm.session, cx.vm.top_bar.path.as_str());
            caption(ui, &crate::panels::tabs::analyzed_caption(cx.vm));
            let smoothing = cx.vm.settings.smoothing;
            if let Some(s) = graph::smoothing_row(ui, smoothing) {
                cx.actions.push(Action::SetSetting(Setting::Smoothing(s)));
            }
            let mut zoom = graph::zoom_of(ui.ctx(), Tab::File, owner);
            let seconds = m.bit_rate_graph.iter().map(Vec::len).max().unwrap_or(0) as f64;
            // The scan counts from IN of its range, and the axis is the whole file.
            let start_s = cx.vm.analyzed_range.map_or(0.0, |(start, _)| start);
            let file = cx.vm.transport.duration;
            let duration = if file.is_finite() && file > 0.0 {
                file
            } else {
                start_s + seconds
            };
            let names: Vec<String> = (1..=m.bit_rate_graph.len())
                .map(labels::track_name)
                .collect();
            let top = graph::axis_max(&m.bit_rate_graph);
            graph::show(
                ui,
                &graph::Graph {
                    lines: m
                        .bit_rate_graph
                        .iter()
                        .zip(&names)
                        .map(|(values, name)| graph::Line {
                            name: name.clone(),
                            start_s,
                            step_s: 1.0,
                            values,
                            thinned: false,
                        })
                        .collect(),
                    axis: graph::Axis {
                        unit: labels::MBPS,
                        min: 0.0,
                        max: top,
                    },
                    duration,
                    position: Some(cx.vm.transport.position),
                    playing: cx.vm.transport.playing,
                    smoothing,
                    frames: crate::panels::timeline::Frames::of(&cx.vm.transport),
                },
                &mut zoom,
            );
            graph::set_zoom(ui.ctx(), Tab::File, owner, zoom);
            readout_table::show_rows(ui, &m.rows);
        }
    });
}
