//! The VIDEO tab: one block of rows for each video track, then decode, frames missing in the file and frames the player dropped.

use crate::labels;
use crate::model::{CaptionRow, CaptionsView, VideoTrack};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::font;
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use egui::{Rect, Sense, Ui, vec2};

fn caption_line(row: &CaptionRow) -> Line {
    let cell = Cell::from_field(&row.value);
    let cell = match row.tag {
        Some(tag) => cell.tagged(tag),
        None => cell,
    };
    Line::new(row.name, vec![cell])
}

/// `readout_table::caption`, or the same room with nothing painted when it is off screen.
fn caption_line_head(ui: &mut Ui, text: &str) -> Rect {
    let h = ui
        .painter()
        .layout_no_wrap(
            text.to_owned(),
            font(&theme::LABEL),
            theme::now().text_muted,
        )
        .size()
        .y
        + theme::SPACE_2
        + theme::SPACE_5;
    let next = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), h));
    if ui.is_rect_visible(next) {
        readout_table::caption(ui, text)
    } else {
        ui.allocate_exact_size(next.size(), Sense::hover()).0
    }
}

/// The CAPTIONS section: the facts of each caption track. The cues and OPEN CAPTION FILE are on
/// the CAPTIONS tab, the pick is in the top bar.
fn captions(ui: &mut Ui, cx: &mut Cx) {
    let view: &CaptionsView = &cx.vm.tabs.video.captions;
    if !view.enabled || view.tracks.is_empty() {
        return;
    }
    caption_line_head(ui, labels::CAPTIONS_NAME);
    for track in &view.tracks {
        caption_line_head(ui, &track.heading);
        let lines: Vec<Line> = track.rows.iter().map(caption_line).collect();
        readout_table::show(ui, &lines);
        if view.analyzed {
            caption_line_head(ui, labels::ANALYZED);
        }
        let cues: Vec<Line> = track.cue_rows.iter().map(caption_line).collect();
        readout_table::show(ui, &cues);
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
        captions(ui, cx);
    });
}
