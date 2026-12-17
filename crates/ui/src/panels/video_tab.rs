//! The VIDEO tab: one block of rows for each video track, then decode, frames missing in the file and frames the player dropped.

use crate::action::Action;
use crate::labels;
use crate::model::{CaptionRow, CaptionsView, VideoTrack};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use crate::widgets::segment::Segments;
use crate::widgets::{at, font};
use egui::{Align, Align2, Context, Id, Rect, Sense, Ui, pos2, vec2};

/// Set by a press on the CC tag of the fact strip: the next frame of this tab scrolls to CAPTIONS.
fn scroll_id() -> Id {
    Id::NULL.with("video_tab_scroll_to_captions")
}

/// Asks the VIDEO tab to bring the CAPTIONS section into view.
pub fn request_captions(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(scroll_id(), true));
}

/// True while a scroll to CAPTIONS waits for the tab to draw.
pub fn captions_requested(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(scroll_id()).unwrap_or(false))
}

fn caption_line(row: &CaptionRow) -> Line {
    let cell = Cell::from_field(&row.value);
    let cell = match row.tag {
        Some(tag) => cell.tagged(tag),
        None => cell,
    };
    Line::new(row.name, vec![cell])
}

/// Room for `height` at the cursor; `add` draws in it only when it is on screen, so a long tab
/// paints nothing outside its scroll window.
fn slot<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui, Rect) -> Option<R>) -> Option<R> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if ui.is_rect_visible(rect) {
        add(ui, rect)
    } else {
        None
    }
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

/// The CAPTIONS section: SHOW, one block for each caption track, and OPEN CAPTIONS.
fn captions(ui: &mut Ui, cx: &mut Cx) {
    let view: &CaptionsView = &cx.vm.tabs.video.captions;
    let head = caption_line_head(ui, labels::CAPTIONS_NAME);
    if captions_requested(ui.ctx()) {
        ui.scroll_to_rect(head, Some(Align::Min));
        ui.ctx().data_mut(|d| d.remove::<bool>(scroll_id()));
    }
    let mut actions = Vec::new();
    ui.add_enabled_ui(view.enabled, |ui| {
        let shown = slot(ui, theme::CONTROL_H + theme::SPACE_3, |ui, row| {
            ui.painter().text(
                pos2(row.left(), row.center().y),
                Align2::LEFT_CENTER,
                labels::SHOW,
                font(&theme::BODY),
                theme::now().text_muted,
            );
            let names = [labels::OFF, labels::ON];
            let seg = Segments::new(ui.scope_id().with("captions_show"), &names)
                .chosen(Some(usize::from(view.show)))
                .widths(&[theme::SETTINGS_SWITCH_SEGMENT_WIDTH; 2]);
            let width: f32 = seg.measure(ui).iter().sum();
            let slot = Rect::from_min_max(pos2(row.right() - width, row.top()), row.max);
            at(ui, slot, |ui| seg.show(ui))
        });
        if let Some(i) = shown {
            actions.push(Action::ShowCaptions(i == 1));
        }
        for track in &view.tracks {
            ui.add_space(theme::SPACE_3);
            let selected = view.show && view.selected == Some(track.id);
            let pressed = slot(ui, theme::CONTROL_H, |ui, rect| {
                at(ui, rect, |ui| {
                    Button::new(&track.heading)
                        .size(Size::Compact)
                        .selected(selected)
                        .width(rect.width())
                        .show(ui)
                        .pressed
                })
                .then_some(())
            });
            if pressed.is_some() {
                actions.push(Action::SelectCaptionTrack(track.id));
            }
            let lines: Vec<Line> = track.rows.iter().map(caption_line).collect();
            readout_table::show(ui, &lines);
            if view.analyzed {
                caption_line_head(ui, labels::ANALYZED);
            }
            let cues: Vec<Line> = track.cue_rows.iter().map(caption_line).collect();
            readout_table::show(ui, &cues);
        }
        ui.add_space(theme::SPACE_4);
        let open = slot(ui, theme::CONTROL_H, |ui, rect| {
            at(ui, rect, |ui| {
                Button::new(labels::OPEN_CAPTIONS)
                    .size(Size::Compact)
                    .show(ui)
                    .pressed
            })
            .then_some(())
        });
        if open.is_some() {
            actions.push(Action::OpenCaptionsDialog);
        }
    });
    cx.actions.extend(actions);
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
