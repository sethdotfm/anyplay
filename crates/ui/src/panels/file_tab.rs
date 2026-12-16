//! The FILE tab: the NAME row, header fields, then the results of ANALYZE FILE. The button and the progress are in the top bar.

use crate::labels;
use crate::model::{Job, Session};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::readout_table::{self, caption};
use crate::widgets::{font, graph};
use egui::text::{LayoutJob, TextFormat};
use egui::{Rect, Sense, Ui, pos2, vec2};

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
        egui::Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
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
        if let Job::Failed { reason } = &cx.vm.job {
            ui.add_space(theme::SPACE_5);
            let width = ui.available_width();
            let title = ui.painter().layout_no_wrap(
                labels::ANALYSIS_FAILED.to_owned(),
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
        }
        if let Some(m) = &cx.vm.tabs.file.measured {
            caption(ui, &crate::panels::tabs::analyzed_caption(cx.vm));
            let seconds = m.bit_rate_graph.iter().map(Vec::len).max().unwrap_or(0) as f64;
            // A scan in progress gives the first seconds only. The axis keeps the whole file.
            let duration = match &cx.vm.job {
                Job::Running { percent } if *percent > 0.0 => seconds * 100.0 / *percent as f64,
                _ => seconds,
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
                            start_s: 0.0,
                            step_s: 1.0,
                            values,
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
                },
            );
            readout_table::show_rows(ui, &m.rows);
        }
    });
}
