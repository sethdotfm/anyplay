//! The CAPTIONS tab (SPEC 7.19): the cues of the selected track. It lays out only the rows in
//! view, keeps the cue under the playhead at a steady height, and lets go when the operator
//! scrolls by hand.

use crate::action::Action;
use crate::labels;
use crate::model::{Cue, CueList, Cues, Transport};
use crate::panels::captions_rail::{Rail, hover_lines, starts_minute, time_at, y_of};
use crate::panels::timeline::{Frames, frame_timecode_at, note_seek, pending_target};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, focus_ring, font};
use egui::{
    Color32, CornerRadius, CursorIcon, Event, Frame, Id, Key, PointerButton, Rect, Response, Role,
    ScrollArea, Sense, Tooltip, Ui, WidgetInfo, pos2, scroll_area::ScrollSource, vec2,
};
use std::sync::{Arc, Mutex};

/// The cue under the playhead sits this far down the list.
const ANCHOR: f32 = 1.0 / 3.0;
/// Seconds for the list to cover about two thirds of the way to its place.
const GLIDE_TAU: f32 = 0.09;
/// Seconds for the mark to fade between cues.
const MARK_FADE: f32 = 0.15;
/// Slower under a scrub, so that cues that pass quickly only tint.
const SCRUB_FADE: f32 = 0.35;
/// The ink flips here in the fade. A blend of both inks would match the fill half way.
const INK_FLIP: f32 = 0.66;
/// Seconds a cue may start after the frame on screen and still count: millisecond timestamps.
const TOLERANCE: f64 = 0.002;
/// Seconds a pressed cue holds the list while the player seeks to it.
const PRESS_HOLD: f64 = 3.0;
/// Cues before the last started one that can still be on screen, as overlapping captions are.
const OVERLAP: usize = 16;

/// What the list keeps between frames.
#[derive(Default)]
struct State {
    list: usize,
    width: f32,
    heights: Vec<f32>,
    measured: Vec<bool>,
    /// `head[i]` is the height of the minute mark above row `i`, or 0.
    head: Vec<f32>,
    /// Whether the file timecode was known when the minute marks were placed.
    timed: bool,
    /// `tops[i]` is the top of row `i`; the last entry is the height of all rows.
    tops: Vec<f32>,
    offset: f32,
    follow: bool,
    /// The pressed cue, its seek time and when to give up on it. Until the player gets there,
    /// the list must not go back to the old cue.
    pressed: Option<(usize, f64, f64)>,
    /// A press held on the rail: the last time sent, and whether it moved.
    drag: Option<(f64, bool)>,
    was_playing: bool,
    /// The pass that drew the tab last, to see it open again.
    pass: u64,
}

fn state(ui: &Ui) -> Arc<Mutex<State>> {
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<State>>>(state_id())
            .clone()
    })
}

fn state_id() -> Id {
    Id::NULL.with("captions_tab")
}

/// The time to seek to for a cue: the first frame that shows it.
pub fn seek_time(start: f64, t: &Transport) -> f64 {
    let at = match t.frame_rate.filter(|f| *f > 0.0) {
        Some(fps) => t.first_frame + ((start - t.first_frame) * fps - 1e-3).ceil().max(0.0) / fps,
        None => start,
    };
    if t.duration > 0.0 {
        at.min(t.duration)
    } else {
        at
    }
}

/// The last cue that has started at `position`.
fn current(cues: &[Cue], position: f64) -> Option<usize> {
    cues.partition_point(|c| c.start <= position + TOLERANCE)
        .checked_sub(1)
}

/// Sizes of the two columns, from the fonts.
struct Columns {
    rail: Rail,
    text: f32,
    line: f32,
}

impl Columns {
    fn new(ui: &Ui, t: &Transport, width: f32) -> Self {
        let painter = ui.painter();
        let line = painter.layout_no_wrap("0".to_owned(), font(&theme::CUE), theme::now().text);
        let line = line.size().y;
        let rail = Rail::new(ui, t, line);
        Self {
            rail,
            text: (width - rail.width - 2.0 * theme::SPACE_3).max(1.0),
            line,
        }
    }

    fn row(&self, text_height: f32) -> f32 {
        (text_height + 2.0 * theme::SPACE_2).ceil()
    }

    fn estimate(&self, cue: &Cue) -> f32 {
        self.row(cue.text.split('\n').count() as f32 * self.line)
    }

    fn measure(&self, ui: &Ui, cue: &Cue) -> f32 {
        let galley = ui.painter().layout(
            cue.text.clone(),
            font(&theme::CUE),
            theme::now().text,
            self.text,
        );
        self.row(galley.size().y)
    }
}

impl State {
    /// The row whose minute mark is parked at the top, and how far the next one has pushed it
    /// up.
    fn parked(&self, offset: f32, mark: f32) -> (usize, f32) {
        let mut marked = self.row_at(offset);
        while marked > 0 && self.head[marked] == 0.0 {
            marked -= 1;
        }
        let lift = (marked + 1..self.head.len())
            .take_while(|&i| self.tops[i] - offset < mark)
            .find(|&i| self.head[i] > 0.0)
            .map_or(0.0, |i| mark - (self.tops[i] - offset));
        (marked, lift)
    }

    /// Where row `i` starts in time: its top, under any minute mark. `i == len` is the end.
    fn point(&self, i: usize) -> f32 {
        self.tops[i] + self.head.get(i).copied().unwrap_or_default()
    }

    fn sum(&mut self) {
        self.tops.clear();
        self.tops.reserve(self.heights.len() + 1);
        let mut y = 0.0;
        self.tops.push(y);
        for h in &self.heights {
            y += h;
            self.tops.push(y);
        }
    }

    fn row_at(&self, y: f32) -> usize {
        self.tops
            .partition_point(|t| *t <= y)
            .saturating_sub(1)
            .min(self.heights.len().saturating_sub(1))
    }

    /// Replaces the estimates of the rows from `top` down over `height`. A row above the view
    /// that changes moves the offset with it, so nothing on screen jumps.
    fn measure(&mut self, ui: &Ui, cols: &Columns, cues: &[Cue], from: usize, height: f32) {
        let mut covered = 0.0;
        let mut moved = 0.0;
        let mut changed = false;
        let mut i = from;
        while i < cues.len() && covered < height {
            if !self.measured[i] {
                let h = self.head[i] + cols.measure(ui, &cues[i]);
                if self.tops[i + 1] <= self.offset {
                    moved += h - self.heights[i];
                }
                changed |= h != self.heights[i];
                self.heights[i] = h;
                self.measured[i] = true;
            }
            covered += self.heights[i];
            i += 1;
        }
        self.offset += moved;
        if changed {
            self.sum();
        }
    }
}

fn line(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(
        egui::RichText::new(text)
            .font(font(&theme::LABEL))
            .color(color),
    ));
}

fn action_button(ui: &mut Ui, label: &str) -> bool {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_H), Sense::hover());
    at(ui, rect, |ui| {
        Button::new(label).size(Size::Compact).show(ui).pressed
    })
}

/// The states with no list: one line that says why, and the one thing that can be done.
fn quiet(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let muted = theme::now().text_muted;
    let warn = theme::now().status_warn;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(rect);
    let ui = &mut child;
    ui.add_space(theme::SPACE_5);
    match &cx.vm.tabs.captions {
        CueList::NoCaptions => {
            line(ui, labels::NO_CAPTIONS, muted);
            if cx.vm.tabs.video.captions.enabled {
                ui.add_space(theme::SPACE_4);
                if action_button(ui, labels::OPEN_CAPTION_FILE) {
                    cx.actions.push(Action::OpenCaptionsDialog);
                }
            }
        }
        CueList::Live => line(ui, labels::NO_CAPTIONS_LIVE, muted),
        CueList::Bitmap => line(ui, labels::BITMAP_CAPTIONS, muted),
        CueList::Embedded => line(ui, labels::EMBEDDED_CAPTIONS, muted),
        CueList::NotSupported => line(ui, labels::NOT_SUPPORTED, warn),
        CueList::NotRead => {
            if action_button(ui, labels::READ_CAPTIONS) {
                cx.actions.push(Action::ReadCues);
            }
        }
        CueList::Reading => {
            line(ui, labels::READING_CAPTIONS, muted);
            ui.add_space(theme::SPACE_4);
            if action_button(ui, labels::CANCEL) {
                cx.actions.push(Action::CancelCues);
            }
        }
        CueList::Failed(reason) => {
            line(ui, labels::CANNOT_READ_CAPTIONS, warn);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(reason)
                        .font(font(&theme::CUE))
                        .color(muted),
                )
                .wrap(),
            );
        }
        CueList::Empty => line(ui, labels::NO_CUES, warn),
        CueList::Ready(_) => {}
    }
}

/// Text ink over a `latch` fill at `mark` of its strength.
fn ink(colors: &theme::Palette, mark: f32) -> Color32 {
    if mark >= INK_FLIP {
        colors.text_on_latch
    } else {
        colors.text
    }
}

/// A flat box in the app's own face, smaller than the cue text.
fn hover_text(response: &Response, t: &Transport, cue: &Cue, colors: &theme::Palette) {
    let mut tooltip = Tooltip::for_enabled(response);
    tooltip.popup = tooltip.popup.frame(
        Frame::new()
            .fill(colors.surface_overlay)
            .stroke((1.0, colors.edge_soft))
            .inner_margin(theme::SPACE_2),
    );
    tooltip.show(|ui| {
        ui.spacing_mut().item_spacing.y = theme::SPACE_1;
        for line in hover_lines(t, cue) {
            ui.label(egui::RichText::new(line).font(font(&theme::METER_SCALE)));
        }
    });
}

/// Draws one row. A press gives the time it seeks to.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut Ui,
    cx: &mut Cx,
    cols: &Columns,
    cue: &Cue,
    rect: Rect,
    id: Id,
    on: bool,
    fade: f32,
) -> Option<f64> {
    let go = seek_time(cue.start, &cx.vm.transport);
    let time = frame_timecode_at(&cx.vm.transport, go);
    // The rail has its own press.
    let rect = rect.with_min_x(rect.left() + cols.rail.width);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, on, format!("{time} {}", cue.text))
    });
    let mark = ui.ctx().animate_bool_with_time(id, on, fade);
    let colors = theme::now();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    if response.hovered() {
        ui.painter().rect_filled(rect, radius, colors.surface_hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if mark > 0.0 {
        ui.painter()
            .rect_filled(rect, radius, colors.latch.gamma_multiply(mark));
    }
    let text = ui.painter().layout(
        cue.text.clone(),
        font(&theme::CUE),
        ink(&colors, mark),
        cols.text,
    );
    let text_at = pos2(rect.left() + theme::SPACE_3, rect.top() + theme::SPACE_2);
    ui.painter().galley(text_at, text, ink(&colors, mark));
    hover_text(&response, &cx.vm.transport, cue, &colors);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    // The press counts when the pointer goes down, as for a button.
    let pressed = response.hovered()
        && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
        || response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if pressed {
        cx.actions.push(Action::SeekTo(go));
    }
    pressed.then_some(go)
}

/// A wheel or trackpad turn over the list, or a press on its scroll bar.
fn scrolled_by_hand(ui: &Ui, rect: Rect) -> bool {
    let bar = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin;
    ui.input(|i| {
        let over = i.pointer.hover_pos().is_some_and(|p| rect.contains(p));
        let wheel = i
            .events
            .iter()
            .any(|e| matches!(e, Event::MouseWheel { .. }));
        let on_bar = i.pointer.primary_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| rect.contains(p) && p.x >= rect.right() - bar);
        over && wheel || on_bar
    })
}

fn list(ui: &mut Ui, cx: &mut Cx, rect: Rect, cues: &Cues) {
    let state = state(ui);
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(rect);
    // Flat: no gradient over the first and last rows.
    child.spacing_mut().scroll.fade.strength = 0.0;
    let ui = &mut child;
    let pass = ui.ctx().cumulative_pass_nr();
    let playing = cx.vm.transport.playing;
    let new_list = s.list != cues.id() || s.heights.len() != cues.len();
    // Following starts again with a new list, when the tab opens and when play starts.
    if new_list {
        s.pressed = None;
        s.drag = None;
    }
    if new_list || pass > s.pass + 1 || playing && !s.was_playing {
        s.follow = true;
    }
    let jump = new_list || pass > s.pass + 1;
    s.pass = pass;
    s.was_playing = playing;
    let hand = scrolled_by_hand(ui, rect);
    if hand {
        s.follow = false;
        s.pressed = None;
    }
    let bar = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin;
    let width = rect.width() - bar;
    let cols = Columns::new(ui, &cx.vm.transport, width);
    let timed = Frames::of(&cx.vm.transport).is_some_and(|f| f.has_timecode());
    if new_list || s.width != width || s.timed != timed {
        s.timed = timed;
        let top = if new_list { 0 } else { s.row_at(s.offset) };
        s.list = cues.id();
        s.width = width;
        s.head = (0..cues.len())
            .map(|i| {
                let marked = starts_minute(&cx.vm.transport, cues, i);
                if marked { cols.rail.mark } else { 0.0 }
            })
            .collect();
        s.heights = cues
            .iter()
            .zip(&s.head)
            .map(|(c, head)| head + cols.estimate(c))
            .collect();
        s.measured = vec![false; cues.len()];
        s.sum();
        s.offset = s.tops[top];
    }
    let view = rect.height();
    // Under a scrub on the timeline the player reports keyframes, which jump back and forth, so
    // the list goes by where the operator is.
    let sought = cx
        .view
        .scrub
        .map(|scrub| scrub.last)
        .or_else(|| pending_target(ui.ctx(), &cx.vm.transport));
    let position = sought.unwrap_or(cx.vm.transport.position);
    let time = ui.input(|i| i.time);
    let now = current(cues, position);
    if s.pressed.is_some_and(|(_, go, until)| {
        // The player's own position: a pending seek is at `go` before the player is.
        (cx.vm.transport.position - go).abs() < TOLERANCE * 10.0 || time > until
    }) {
        s.pressed = None;
    }
    // The cue whose place the list keeps.
    let anchor = s.pressed.map(|p| p.0).or(now);
    // While the player seeks, the playhead shows where it was sent.
    let shown = s
        .drag
        .map(|d| d.0)
        .or(s.pressed.map(|p| p.1))
        .unwrap_or(position);
    // The rows around the current cue first, so that its place is the measured one.
    let before = s.offset;
    if s.follow {
        let from = anchor.map_or(0, |n| n.saturating_sub((view / cols.line) as usize));
        s.measure(ui, &cols, cues, from, 3.0 * view);
    }
    // A view's height above too: a scroll up must meet measured rows.
    let from = s.row_at(s.offset - view);
    s.measure(ui, &cols, cues, from, 3.0 * view);
    // Room under the last cue, so that it too can reach the steady place.
    let total = s.tops[cues.len()] + view * (1.0 - ANCHOR);
    // A row above the view that grew moved the offset: the area must take it.
    let mut glide = (s.offset != before).then_some(s.offset);
    // The rows must hold still under a press on the rail.
    if s.follow && s.drag.is_none() {
        // Under a scrub the list slides with the time itself, not from cue to cue.
        let want = if sought.is_some() {
            y_of(cues, |i| s.point(i), position)
        } else {
            anchor.map_or(0.0, |n| s.point(n))
        };
        let target = (want - view * ANCHOR).clamp(0.0, (total - view).max(0.0));
        // A scrub keeps the last screen of a long way, so that the list is seen to move one
        // way.
        if sought.is_some() && (target - s.offset).abs() > view {
            s.offset = target - view * (target - s.offset).signum();
        }
        let gap = target - s.offset;
        // A long way is a jump: thousands of rows must not roll past.
        if jump || gap.abs() > view {
            s.offset = target;
        } else {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            s.offset += gap * (1.0 - (-dt / GLIDE_TAU).exp());
            if (target - s.offset).abs() < 0.5 {
                s.offset = target;
            } else {
                ui.ctx().request_repaint();
            }
        }
        glide = Some(s.offset);
    }
    let mut area = ScrollArea::vertical()
        .id_salt("cues")
        .auto_shrink([false, false])
        // A drag on a row would fight the press that seeks.
        .scroll_source(ScrollSource::SCROLL_BAR | ScrollSource::MOUSE_WHEEL);
    if let Some(offset) = glide {
        area = area.vertical_scroll_offset(offset);
    }
    cols.rail.track(ui, rect);
    let mut pressed = None;
    let out = area.show_viewport(ui, |ui, viewport| {
        let origin = ui.cursor().min;
        ui.set_width(width);
        ui.set_height(total);
        let first = s.row_at(viewport.min.y);
        s.measure(ui, &cols, cues, first, viewport.height());
        for i in first..cues.len() {
            if s.tops[i] > viewport.max.y {
                break;
            }
            let cue = &cues[i];
            // On screen now: started, not ended, and near enough the last one started.
            let on =
                now.is_some_and(|n| i <= n && n - i <= OVERLAP && position + TOLERANCE < cue.end);
            let head = s.head[i];
            if head > 0.0 {
                let above = Rect::from_min_size(origin + vec2(0.0, s.tops[i]), vec2(width, head));
                cols.rail.minute_mark(ui, &cx.vm.transport, cue, above);
            }
            let row_rect = Rect::from_min_size(
                origin + vec2(0.0, s.point(i)),
                vec2(width, s.heights[i] - head),
            );
            let id = state_id().with((cues.id(), i));
            cols.rail.row(ui, &cx.vm.transport, cues, i, row_rect, on);
            let fade = if sought.is_some() {
                SCRUB_FADE
            } else {
                MARK_FADE
            };
            if let Some(go) = row(ui, cx, &cols, cue, row_rect, id, on, fade) {
                pressed = Some((i, go, time + PRESS_HOLD));
            }
        }
        let y = origin.y + cols.rail.lead + y_of(cues, |i| s.point(i), shown);
        cols.rail.playhead(ui, origin.x, y);
    });
    let offset = out.state.unclamped_offset().y;
    let (marked, lift) = s.parked(offset, cols.rail.mark);
    let parked = Rect::from_min_size(rect.min - vec2(0.0, lift), vec2(width, cols.rail.mark));
    cols.rail
        .minute_mark(ui, &cx.vm.transport, &cues[marked], parked);
    rail_input(
        ui,
        cx,
        &mut s,
        &cols,
        cues,
        rect,
        out.state.unclamped_offset().y,
    );
    if pressed.is_some() {
        s.follow = true;
        s.pressed = pressed;
    } else if !s.follow {
        s.offset = out.state.unclamped_offset().y;
    }
}

/// A press on the rail seeks there, and a drag scrubs, as on the timeline.
fn rail_input(
    ui: &mut Ui,
    cx: &mut Cx,
    s: &mut State,
    cols: &Columns,
    cues: &[Cue],
    rect: Rect,
    offset: f32,
) {
    let gutter = rect.with_max_x(rect.left() + cols.rail.width);
    let response = ui.interact(gutter, state_id().with("rail"), Sense::click_and_drag());
    let (pressed, down, pointer, now) = ui.input(|i| {
        (
            i.pointer.button_pressed(PointerButton::Primary),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            i.time,
        )
    });
    let time = pointer.map(|p| {
        let y = p.y.clamp(rect.top(), rect.bottom()) - rect.top() + offset - cols.rail.lead;
        let time = time_at(cues, |i| s.point(i), y);
        // A frame start, as the player lands on one.
        let t = &cx.vm.transport;
        Frames::of(t).map_or(time, |f| f.seconds_of(f.shown_index(time, t.duration)))
    });
    if pressed && response.hovered() {
        if let Some(t) = time {
            cx.actions.push(Action::SeekTo(t));
            note_seek(ui.ctx(), t);
            s.drag = Some((t, false));
            s.pressed = None;
        }
    } else if let Some((last, moved)) = s.drag {
        if down {
            if let Some(t) = time.filter(|t| *t != last) {
                cx.actions.push(Action::Scrub(t));
                s.drag = Some((t, true));
            }
        } else {
            if moved {
                cx.actions.push(Action::SeekTo(last));
                note_seek(ui.ctx(), last);
            }
            s.drag = None;
            s.follow = true;
            let row = cues.partition_point(|c| c.start <= last).saturating_sub(1);
            s.pressed = Some((row, last, now + PRESS_HOLD));
        }
        ui.ctx().request_repaint();
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    match &cx.vm.tabs.captions {
        CueList::Ready(cues) => {
            let cues = cues.clone();
            list(ui, cx, rect, &cues);
        }
        _ => quiet(ui, cx, rect),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn captions_tab_rows_stay_readable_while_the_mark_fades() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let colors = theme::palette(theme);
            for surface in [colors.surface_base, colors.surface_raised] {
                for step in 0..=100 {
                    let mark = step as f32 / 100.0;
                    let fill = surface.lerp_to_gamma(colors.latch, mark);
                    let got = contrast(ink(colors, mark), fill);
                    assert!(got >= 3.5, "{theme:?} mark {mark}: {got}");
                }
            }
        }
    }
}
