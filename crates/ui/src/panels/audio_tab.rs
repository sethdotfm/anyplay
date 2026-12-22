//! The AUDIO tab: rows for each audio track, then the loudness scan results.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{Channel, Field, GraphSeries, Tab};
use crate::panels::loudness::value_text;
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::widgets::graph;
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use egui::{Rect, Ui};

/// SPEC 9: a sample peak at or above this is a clip.
const CLIP_DBFS: f32 = -0.1;

fn with_unit(value: Option<f32>, signed: bool, unit: &str) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{} {unit}", value_text(v, signed)),
        _ => labels::NO_VALUE.to_owned(),
    }
}

/// The layout from the track's rows, for the caption.
fn layout(rows: &[crate::model::Row]) -> String {
    let text = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .and_then(|r| match &r.value {
                Field::Header(v) | Field::Measured(v) => Some(v.clone()),
                _ => None,
            })
    };
    let channels = text(labels::CHANNELS).and_then(|c| c.trim().parse().ok());
    labels::layout_name(
        &text(labels::LAYOUT).unwrap_or_default(),
        channels.unwrap_or(0),
    )
}

/// SPEC 6.2: the highest sample peak of each channel since RESET. A level at the clip level is a warning.
fn highest_peaks(ui: &mut Ui, channels: &[Channel]) {
    if channels.is_empty() {
        return;
    }
    readout_table::caption(ui, labels::HIGHEST_PEAK);
    let lines: Vec<Line> = channels
        .iter()
        .map(|c| {
            let tone = if c.highest_dbfs >= CLIP_DBFS {
                Tone::Warning
            } else {
                Tone::Normal
            };
            Line::new(
                labels::ch(c.number),
                vec![Cell::new(
                    with_unit(Some(c.highest_dbfs), false, labels::DBFS),
                    tone,
                )],
            )
        })
        .collect();
    readout_table::show(ui, &lines);
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tab = &cx.vm.tabs.audio;
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    scrolled(ui, rect, |ui| {
        for (i, rows) in tab.tracks.iter().enumerate() {
            readout_table::caption(ui, &labels::track(i + 1, &layout(rows)));
            readout_table::show_rows(ui, rows);
        }
        highest_peaks(ui, &cx.vm.audio.channels);
        if tab.channel_peaks.is_empty() && tab.sources.is_empty() {
            return;
        }
        readout_table::caption(ui, &crate::panels::tabs::analyzed_caption(cx.vm));
        if !tab.channel_peaks.is_empty() {
            let lines: Vec<Line> = tab
                .channel_peaks
                .iter()
                .map(|&(channel, peak, has_signal)| {
                    let cell = if has_signal {
                        Cell::new(with_unit(Some(peak), false, labels::DBFS), Tone::Normal)
                    } else {
                        Cell::new(labels::NO_VALUE, Tone::Caution).tagged(labels::NO_SIGNAL)
                    };
                    Line::new(
                        format!("{} {}", labels::SAMPLE_PEAK, labels::ch(channel)),
                        vec![cell],
                    )
                })
                .collect();
            readout_table::show(ui, &lines);
        }
        for source in &tab.sources {
            readout_table::caption(ui, &source.source);
            let peak_tone = match source.true_peak_dbtp {
                Some(v) if v > 0.0 => Tone::Warning,
                Some(v) if v > limit => Tone::Caution,
                _ => Tone::Normal,
            };
            readout_table::show(
                ui,
                &[
                    Line::new(
                        labels::INTEGRATED,
                        vec![Cell::new(
                            with_unit(source.integrated_lufs, false, labels::LUFS),
                            Tone::Normal,
                        )],
                    ),
                    Line::new(
                        labels::LOUDNESS_RANGE,
                        vec![Cell::new(
                            with_unit(source.loudness_range_lu, false, labels::LU),
                            Tone::Normal,
                        )],
                    ),
                    Line::new(
                        labels::TRUE_PEAK,
                        vec![Cell::new(
                            with_unit(source.true_peak_dbtp, true, labels::DBTP),
                            peak_tone,
                        )],
                    ),
                ],
            );
        }
        let (position, playing) = (cx.vm.transport.position, cx.vm.transport.playing);
        let duration = cx.vm.transport.duration;
        if tab.peak_series.is_empty() && tab.momentary_series.is_empty() {
            return;
        }
        let owner = (cx.vm.session, cx.vm.top_bar.path.as_str());
        let smoothing = cx.vm.settings.smoothing;
        if let Some(s) = graph::smoothing_row(ui, smoothing) {
            cx.actions.push(Action::SetSetting(Setting::Smoothing(s)));
        }
        let mut zoom = graph::zoom_of(ui.ctx(), Tab::Audio, owner);
        for (caption, series, unit) in [
            (labels::SAMPLE_PEAK, &tab.peak_series, labels::DBFS),
            (
                labels::MOMENTARY_LOUDNESS,
                &tab.momentary_series,
                labels::LUFS,
            ),
        ] {
            if series.is_empty() {
                continue;
            }
            readout_table::caption(ui, caption);
            graph::show(
                ui,
                &graph::Graph {
                    lines: lines_of(series),
                    axis: graph::Axis {
                        unit,
                        min: LEVEL_FLOOR_DB,
                        max: 0.0,
                    },
                    duration,
                    position: Some(position),
                    playing,
                    smoothing,
                    frames: crate::panels::timeline::Frames::of(&cx.vm.transport),
                },
                &mut zoom,
            );
        }
        graph::set_zoom(ui.ctx(), Tab::Audio, owner, zoom);
    });
}

/// SPEC 8: the loudness scan keeps one value for each 100 ms. A longer step means it thinned the
/// series. Keep in step with the scan in the meters crate.
const SERIES_STEP_S: f64 = 0.1;

/// The bottom of the level graphs. A lower value draws on the bottom line.
const LEVEL_FLOOR_DB: f32 = -60.0;

fn lines_of(series: &[GraphSeries]) -> Vec<graph::Line<'_>> {
    series
        .iter()
        .map(|s| graph::Line {
            name: s.name.clone(),
            start_s: s.start_s,
            step_s: s.step_s,
            values: &s.values,
            thinned: s.step_s > SERIES_STEP_S * 1.5,
        })
        .collect()
}
