//! The VIDEO tab: one block of rows for each video track, then decode, frames missing in the file and frames the player dropped.

use crate::labels;
use crate::model::VideoTrack;
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use egui::{Rect, Ui};

/// The rows of one track, with the frame rate type after the frame rate.
pub fn track_lines(track: &VideoTrack) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut placed = false;
    for row in &track.rows {
        lines.push(Line::from_row(row));
        if row.name == labels::FRAME_RATE {
            lines.push(Line::new(
                labels::FRAME_RATE_TYPE,
                vec![Cell::from_field(&track.frame_rate_type)],
            ));
            placed = true;
        }
    }
    if !placed {
        lines.push(Line::new(
            labels::FRAME_RATE_TYPE,
            vec![Cell::from_field(&track.frame_rate_type)],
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
        // The file count is a fault of the recording. The player count is only a fact of this play.
        let (missing, missing_tone) = match tab.file_missing_frames {
            Some(n) => (
                n.to_string(),
                if n > 0 { Tone::Caution } else { Tone::Normal },
            ),
            None => (labels::NOT_ANALYZED.to_owned(), Tone::Normal),
        };
        readout_table::show(
            ui,
            &[
                Line::new(labels::DECODE, vec![Cell::new(decode, Tone::Normal)]),
                Line::new(
                    labels::FRAMES_MISSING_IN_FILE,
                    vec![Cell::new(missing, missing_tone)],
                ),
                Line::new(
                    labels::PLAYER_DROPPED_FRAMES,
                    vec![Cell::new(
                        tab.player_dropped_frames.to_string(),
                        Tone::Normal,
                    )],
                ),
            ],
        );
    });
}
