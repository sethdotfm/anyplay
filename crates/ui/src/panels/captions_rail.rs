//! The vertical timeline beside the cue list (SPEC 7.19). A row covers the time from its cue to
//! the next one, so the playhead moves down the list without a jump, and silence shows as bare
//! track. A row has seconds and frames only; the hour and minute come from the mark above the
//! first cue of each minute, the latest of which stays at the top.

use crate::clock;
use crate::labels;
use crate::model::{Cue, Transport};
use crate::panels::captions_tab::seek_time;
use crate::panels::timeline::{Frames, frame_timecode_at, timecode_at};
use crate::theme;
use crate::widgets::font;
use egui::{CornerRadius, Rect, Ui, pos2, vec2};

/// The widths of the gutter, from the left edge of the list.
#[derive(Clone, Copy)]
pub(super) struct Rail {
    label: f32,
    pub width: f32,
    /// From the top of a row to the point of its start time: the middle of the first text line.
    pub lead: f32,
    /// Height of a minute mark and of the pinned time.
    pub mark: f32,
}

impl Rail {
    pub fn new(ui: &Ui, t: &Transport, line: f32) -> Self {
        // The widest a row label gets: seconds and frames, or milliseconds without a frame rate.
        let widest = if Frames::of(t).is_some() {
            split(&clock::hms_frames(0, ':', 0)).1
        } else {
            split(&clock::hms_millis(0)).1
        };
        let galley =
            ui.painter()
                .layout_no_wrap(widest, font(&theme::CUE_TIME), theme::now().text_muted);
        let label = galley.size().x.ceil();
        Self {
            label,
            width: label + theme::SPACE_2 + 2.0 * theme::SPACE_3,
            lead: theme::SPACE_2 + line / 2.0,
            mark: galley.size().y.ceil() + theme::SPACE_2,
        }
    }

    fn x(&self, left: f32) -> f32 {
        left + self.label + theme::SPACE_2 + theme::SPACE_3
    }

    /// The track, behind all the rows.
    pub fn track(&self, ui: &Ui, rect: Rect) {
        ui.painter().vline(
            self.x(rect.left()),
            rect.y_range(),
            (theme::TIMELINE_PLAYHEAD_WIDTH, theme::now().edge_soft),
        );
    }

    /// The label, tick and cue bar of row `i`. A label that would reach above `clear`, under
    /// the pinned time, is left out.
    #[allow(clippy::too_many_arguments)]
    pub fn row(
        &self,
        ui: &Ui,
        t: &Transport,
        cues: &[Cue],
        i: usize,
        row: Rect,
        on: bool,
        clear: f32,
    ) {
        let colors = theme::now();
        let x = self.x(row.left());
        let start = row.top() + self.lead;
        ui.painter().hline(
            x - theme::SPACE_3..=x,
            start,
            (theme::TIMELINE_TICK_WIDTH, colors.text_muted),
        );
        let (_, time) = clock_parts(t, &cues[i]);
        let galley = ui
            .painter()
            .layout_no_wrap(time, font(&theme::CUE_TIME), colors.text_muted);
        let at = pos2(
            row.left() + self.label - galley.size().x,
            start - galley.size().y / 2.0,
        );
        if at.y >= clear {
            ui.painter().galley(at, galley, colors.text_muted);
        }
        let (from, next) = span(cues, i);
        let share = ((cues[i].end - from) / (next - from).max(MIN_SPAN)).clamp(0.0, 1.0);
        let length = (row.height() * share as f32 - theme::SPACE_1).max(theme::SPACE_2);
        let color = if on {
            colors.latch
        } else {
            colors.text_disabled
        };
        let bar = Rect::from_min_size(
            pos2(x - theme::SPACE_2 / 2.0, start),
            vec2(theme::SPACE_2, length),
        );
        ui.painter().rect_filled(bar, CornerRadius::ZERO, color);
    }

    /// The full timecode of a new minute, on a line across the list above its first cue.
    pub fn minute_mark(&self, ui: &Ui, t: &Transport, cue: &Cue, area: Rect, clear: f32) {
        // Left out whole under the pinned time, which shows the same.
        if area.top() < clear {
            return;
        }
        let colors = theme::now();
        let y = area.center().y;
        let galley = ui.painter().layout_no_wrap(
            minute_timecode(t, cue),
            font(&theme::CUE_TIME),
            colors.text,
        );
        let left = area.left() + self.width + theme::SPACE_3;
        let text = pos2(left, y - galley.size().y / 2.0);
        let after = left + galley.size().x + theme::SPACE_3;
        ui.painter().galley(text, galley, colors.text);
        ui.painter().hline(
            after..=area.right(),
            y,
            (theme::TIMELINE_TICK_WIDTH, colors.edge),
        );
    }

    /// The latest minute mark, held at the top of the list while its rows are in view.
    pub fn pinned(&self, ui: &Ui, t: &Transport, cue: &Cue, list: Rect) {
        let colors = theme::now();
        let area = Rect::from_min_size(list.min, vec2(list.width(), self.mark));
        ui.painter()
            .rect_filled(area, CornerRadius::ZERO, colors.surface_raised);
        let galley = ui.painter().layout_no_wrap(
            minute_timecode(t, cue),
            font(&theme::CUE_TIME),
            colors.text,
        );
        let at = pos2(area.left(), area.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, colors.text);
        ui.painter().hline(
            area.x_range(),
            area.bottom(),
            (theme::TIMELINE_TICK_WIDTH, colors.edge),
        );
    }

    /// The playhead line over the track at height `y`. It starts after the row times, so that
    /// it strikes none of them through.
    pub fn playhead(&self, ui: &Ui, left: f32, y: f32) {
        ui.painter().hline(
            left + self.label + theme::SPACE_1..=self.x(left) + theme::SPACE_3,
            y,
            (theme::TIMELINE_PLAYHEAD_WIDTH, theme::now().text),
        );
    }
}

/// Seconds. Cues that start together still take a share of the rail.
const MIN_SPAN: f64 = 1e-3;

/// The time row `i` covers: from its cue to the next one.
fn span(cues: &[Cue], i: usize) -> (f64, f64) {
    let from = cues[i].start;
    let next = cues.get(i + 1).map_or(cues[i].end, |c| c.start);
    (from, next.max(from))
}

/// Whether cue `i` is the first of its minute, so it has a mark above it.
pub(super) fn starts_minute(t: &Transport, cues: &[Cue], i: usize) -> bool {
    i == 0 || clock_parts(t, &cues[i - 1]).0 != clock_parts(t, &cues[i]).0
}

/// The first frame's time, split into `HH:MM` and the rest.
fn clock_parts(t: &Transport, cue: &Cue) -> (String, String) {
    split(&frame_timecode_at(t, seek_time(cue.start, t)))
}

fn split(time: &str) -> (String, String) {
    let time = time.trim_start_matches('~');
    let (minute, rest) = time.split_at(time.len().min(5));
    (
        minute.to_owned(),
        rest.get(1..).unwrap_or_default().to_owned(),
    )
}

/// The timecode of the start of the cue's minute.
fn minute_timecode(t: &Transport, cue: &Cue) -> String {
    let (minute, rest) = clock_parts(t, cue);
    let zero: String = rest
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    let mut time = format!("{minute}:{zero}");
    // Drop frame has no frames 0 and 1 (0 to 3 at 59.94) at the start of nine minutes in ten.
    if let Some(f) = Frames::of(t)
        && t.drop_frame
        && f.per_second().is_multiple_of(30)
        && !minute.ends_with('0')
    {
        time.truncate(time.len() - 2);
        time.push_str(&format!("{:02}", f.per_second() / 15));
    }
    time
}

/// The height of `position` below the top of the list. `point(i)` is where row `i` starts in
/// time, and `point(len)` the end of the last row.
pub(super) fn y_of(cues: &[Cue], point: impl Fn(usize) -> f32, position: f64) -> f32 {
    let Some(i) = cues.partition_point(|c| c.start <= position).checked_sub(1) else {
        return point(0);
    };
    let (from, next) = span(cues, i);
    let share = ((position - from) / (next - from).max(MIN_SPAN)).clamp(0.0, 1.0);
    point(i) + (point(i + 1) - point(i)) * share as f32
}

/// The time at height `y`, the reverse of `y_of`.
pub(super) fn time_at(cues: &[Cue], point: impl Fn(usize) -> f32, y: f32) -> f64 {
    // The last row that starts at or above `y`.
    let (mut low, mut high) = (0, cues.len());
    while high - low > 1 {
        let mid = (low + high) / 2;
        if point(mid) <= y {
            low = mid;
        } else {
            high = mid;
        }
    }
    let share = ((y - point(low)) / (point(low + 1) - point(low)).max(1.0)).clamp(0.0, 1.0);
    let (from, next) = span(cues, low);
    from + (next - from) * f64::from(share)
}

/// The first and the last frame that show the cue, for the hover text.
pub(super) fn hover_lines(t: &Transport, cue: &Cue) -> [String; 2] {
    let Some(f) = Frames::of(t) else {
        return [
            format!("{} {}", labels::FRAME_FROM, timecode_at(t, cue.start)),
            format!("{} {}", labels::FRAME_TO, timecode_at(t, cue.end)),
        ];
    };
    // A frame shows the cue from its start time on, and not at the end time.
    let first_at = |s: f64| (s * f.rate - 1e-3).ceil() as i64;
    let first = f.shown_index(f.seconds_of(first_at(cue.start)), t.duration);
    let last = f
        .shown_index(f.seconds_of(first_at(cue.end) - 1), t.duration)
        .max(first);
    [(labels::FRAME_FROM, first), (labels::FRAME_TO, last)].map(|(word, n)| {
        let time = f
            .timecode(n)
            .unwrap_or_else(|| timecode_at(t, f.seconds_of(n)));
        format!("{word} {time}")
    })
}
