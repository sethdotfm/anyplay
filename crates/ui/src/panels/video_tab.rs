//! The VIDEO tab: one block of rows for each video track, then decode and dropped frames.

use crate::labels;
use crate::model::{Field, VideoTrack};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use egui::{Rect, Ui};

/// "VFR LIKELY" is the header's guess and carries the caution style. A scan result is a fact.
fn frame_rate_type(field: &Field) -> Cell {
    match field {
        Field::Header(v) if v == labels::VFR_LIKELY => Cell::new(v.clone(), Tone::Caution),
        other => Cell::from_field(other),
    }
}

/// The rows of one track, with the frame rate type after the frame rate.
pub fn track_lines(track: &VideoTrack) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut placed = false;
    for row in &track.rows {
        lines.push(Line::from_row(row));
        if row.name == labels::FRAME_RATE {
            lines.push(Line::new(
                labels::FRAME_RATE_TYPE,
                vec![frame_rate_type(&track.frame_rate_type)],
            ));
            placed = true;
        }
    }
    if !placed {
        lines.push(Line::new(
            labels::FRAME_RATE_TYPE,
            vec![frame_rate_type(&track.frame_rate_type)],
        ));
    }
    lines
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tab = &cx.vm.tabs.video;
    scrolled(ui, rect, |ui| {
        let many = tab.tracks.len() > 1;
        for (i, track) in tab.tracks.iter().enumerate() {
            if many {
                readout_table::caption(ui, &labels::track(i + 1, labels::TAB_VIDEO));
            }
            readout_table::show(ui, &track_lines(track));
        }
        let decode = match &tab.hardware_decoder {
            Some(name) => format!("{}{}{name}", labels::HARDWARE, labels::SEPARATOR),
            None => labels::SOFTWARE.to_owned(),
        };
        let dropped = if tab.dropped_frames > 0 {
            Tone::Caution
        } else {
            Tone::Normal
        };
        readout_table::show(
            ui,
            &[
                Line::new(labels::DECODE, vec![Cell::new(decode, Tone::Normal)]),
                Line::new(
                    labels::DROPPED_FRAMES,
                    vec![Cell::new(tab.dropped_frames.to_string(), dropped)],
                ),
            ],
        );
    });
}
