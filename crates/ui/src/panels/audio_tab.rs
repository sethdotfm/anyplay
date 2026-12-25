//! The AUDIO tab: rows for each audio track, then the loudness scan results.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{ActiveTrack, AudioTrackInfo, Channel, Field, GraphSeries, Job, Session, Tab};
use crate::panels::loudness::value_text;
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use crate::widgets::{at, font, graph};
use egui::{Align2, Id, Rect, Sense, Ui, pos2, vec2};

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

/// The AUDIO TRACK list is open.
fn list_id() -> Id {
    Id::NULL.with("audio_track_list")
}

/// A group of tracks is open; the default is open below `GROUP_COLLAPSED_FROM` tracks.
fn group_id(first: usize) -> Id {
    Id::NULL.with(("audio_track_group", first))
}

/// A group of this many tracks or more starts collapsed (in step with `anyplay_probe`).
const GROUP_COLLAPSED_FROM: usize = 8;

/// A track can change: not in live mode and not while a job runs (one answer per track).
fn pick_enabled(cx: &Cx) -> bool {
    cx.vm.session != Session::Live && !matches!(cx.vm.job, Job::Running { .. })
}

/// The AUDIO TRACK row: the name, and at its right a 320 px button with the active track
/// and a caret that opens the list. Hidden with one track or none.
fn track_control(ui: &mut Ui, cx: &mut Cx) {
    let audio = &cx.vm.audio;
    if audio.track_choices.is_empty() {
        return;
    }
    let enabled = pick_enabled(cx);
    let active = audio.active_track;
    let chosen = audio
        .track_choices
        .iter()
        .position(|c| Some(c.pick) == active);
    let shown = active.map_or_else(|| labels::NO_VALUE.to_owned(), ActiveTrack::name);
    let width = ui.available_width();
    // No taller than its button: with 16 tracks the peaks then start on the first screen.
    let (row, _) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H), Sense::hover());
    ui.painter().text(
        pos2(row.left(), row.center().y),
        Align2::LEFT_CENTER,
        labels::AUDIO_TRACK,
        font(&theme::BODY),
        theme::now().text_muted,
    );
    let button_w = theme::SETTINGS_CONTROL_WIDTH.min(row.width());
    let button = Rect::from_center_size(
        pos2(row.right() - button_w / 2.0, row.center().y),
        vec2(button_w, theme::CONTROL_H),
    );
    let mut open = enabled
        && ui
            .ctx()
            .data(|d| d.get_temp::<bool>(list_id()))
            .unwrap_or(false);
    let out = at(ui, button, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            Button::new(&shown)
                .size(Size::Compact)
                .width(button.width())
                .trailing(theme::CARET_ZONE)
                .selected(open)
                .show(ui)
        })
        .inner
    });
    let color = if !enabled {
        theme::now().text_disabled
    } else if open {
        theme::now().text_on_latch
    } else {
        theme::now().text
    };
    crate::widgets::caret(
        ui.painter(),
        pos2(
            button.right() - theme::SPACE_4 - theme::CARET_WIDTH / 2.0,
            button.center().y,
        ),
        color,
    );
    if !enabled && matches!(cx.vm.job, Job::Running { .. }) {
        out.response.on_disabled_hover_text(labels::STOP_THE_JOB);
    }
    if out.pressed {
        open = !open;
    } else if open {
        let texts: Vec<&str> = audio
            .track_choices
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        let menu = Menu::new(list_id().with("menu"), button)
            .size(Size::Compact)
            .items(texts.iter().map(|t| Item::new(t)).collect())
            .selected(chosen)
            .show(ui);
        if let Some(i) = menu.chosen {
            cx.actions
                .push(Action::PickAudioTrack(audio.track_choices[i].pick));
        }
        // The shell takes the key first for a layer above this list.
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if menu.chosen.is_some() || menu.dismissed || escape {
            open = false;
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(list_id(), open));
}

/// A track heading as a button: latched for the active track, a press picks the track.
fn heading_button(ui: &mut Ui, text: &str, latched: bool, enabled: bool) -> bool {
    ui.add_space(theme::SPACE_3);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_H), Sense::hover());
    at(ui, rect, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            Button::new(text)
                .size(Size::Compact)
                .selected(latched)
                .width(rect.width())
                .show(ui)
                .pressed
        })
        .inner
    })
}

/// The lines of one track. TITLE with no title is a grey `--`; an unknown language code is
/// yellow with UNKNOWN CODE after it.
fn track_lines(rows: &[crate::model::Row], info: Option<&AudioTrackInfo>) -> Vec<Line> {
    rows.iter()
        .map(|row| {
            let mut line = Line::from_row(row);
            if row.name == labels::TRACK_TITLE && row.value == Field::None {
                line.cells = vec![Cell::new(labels::NO_VALUE, Tone::Secondary)];
            }
            if row.name == labels::LANGUAGE && info.is_some_and(|i| i.unknown_code) {
                for c in &mut line.cells {
                    c.tone = Tone::Caution;
                    c.tag = Some(labels::UNKNOWN_CODE);
                }
            }
            line
        })
        .collect()
}

/// One block for each track, or one group for a run of like mono tracks, in file order.
fn track_blocks(ui: &mut Ui, cx: &mut Cx) {
    let tab = &cx.vm.tabs.audio;
    let active = cx.vm.audio.active_track;
    let can_pick = !cx.vm.audio.track_choices.is_empty() && pick_enabled(cx);
    let mut i = 0;
    while i < tab.tracks.len() {
        if let Some(g) = tab.groups.iter().find(|g| g.first == i) {
            let last = g.last.min(tab.tracks.len() - 1);
            let count = last + 1 - g.first;
            let id = group_id(g.first);
            let mut open = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(id))
                .unwrap_or(count < GROUP_COLLAPSED_FROM);
            if heading_button(ui, &g.heading, active == Some(ActiveTrack::All), true) {
                open = !open;
                ui.ctx().data_mut(|d| d.insert_temp(id, open));
            }
            let mut lines = Vec::new();
            let mut latched = None;
            for t in g.first..=last {
                let n = t + 1;
                let is_active = active == Some(ActiveTrack::Track(n));
                if !open && !is_active {
                    continue;
                }
                if is_active {
                    latched = Some(lines.len());
                }
                let summary = tab.track_info.get(t).map_or("", |x| x.summary.as_str());
                let tone = if summary.contains(labels::UNDEFINED) {
                    Tone::Caution
                } else {
                    Tone::Normal
                };
                lines.push(Line::new(
                    labels::track_short(n),
                    vec![Cell::new(summary, tone)],
                ));
            }
            let rects = readout_table::show(ui, &lines);
            if let Some(r) = latched.and_then(|l| rects.get(l)) {
                let mark = Rect::from_min_size(r.min, vec2(theme::SPACE_1, r.height()));
                ui.painter().rect_filled(mark, 0.0, theme::now().latch);
            }
            i = last + 1;
            continue;
        }
        let rows = &tab.tracks[i];
        let info = tab.track_info.get(i);
        let n = i + 1;
        match info {
            Some(info) => {
                let latched = active == Some(ActiveTrack::Track(n));
                if heading_button(ui, &info.heading, latched, can_pick) && !latched {
                    cx.actions
                        .push(Action::PickAudioTrack(ActiveTrack::Track(n)));
                }
            }
            None => {
                readout_table::caption(ui, &labels::track(n, &layout(rows)));
            }
        }
        readout_table::show(ui, &track_lines(rows, info));
        i += 1;
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tab = &cx.vm.tabs.audio;
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    scrolled(ui, rect, |ui| {
        track_control(ui, cx);
        track_blocks(ui, cx);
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
