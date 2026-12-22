//! The CAPTIONS tab (SPEC 7.19): the cues of the selected track. It lays out only the rows in
//! view, keeps the cue under the playhead at a steady height, and lets go when the operator
//! scrolls by hand.

use crate::action::Action;
use crate::labels;
use crate::model::{Cue, CueList, Cues, Transport};
use crate::panels::timeline::frame_timecode_at;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, focus_ring, font};
use egui::{
    Color32, CornerRadius, CursorIcon, Event, Id, Key, PointerButton, Rect, Role, ScrollArea,
    Sense, Ui, WidgetInfo, pos2, scroll_area::ScrollSource, vec2,
};
use std::sync::{Arc, Mutex};

/// The cue under the playhead sits this far down the list.
const ANCHOR: f32 = 1.0 / 3.0;
/// Seconds for the list to cover about two thirds of the way to its place.
const GLIDE_TAU: f32 = 0.09;
/// Seconds for the mark to fade between cues.
const MARK_FADE: f32 = 0.15;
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
    /// `tops[i]` is the top of row `i`; the last entry is the height of all rows.
    tops: Vec<f32>,
    offset: f32,
    follow: bool,
    /// The pressed cue, its seek time and when to give up on it. Until the player gets there,
    /// the list must not go back to the old cue.
    pressed: Option<(usize, f64, f64)>,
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
        Some(fps) => (start * fps - 1e-3).ceil().max(0.0) / fps,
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
    time: f32,
    text: f32,
    line: f32,
}

impl Columns {
    fn new(ui: &Ui, width: f32) -> Self {
        let painter = ui.painter();
        let time = painter.layout_no_wrap(
            "00:00:00:00".to_owned(),
            font(&theme::DATA),
            theme::now().text_muted,
        );
        let line = painter.layout_no_wrap("0".to_owned(), font(&theme::BODY), theme::now().text);
        let time = time.size().x.ceil();
        Self {
            time,
            text: (width - time - 3.0 * theme::SPACE_3).max(1.0),
            line: line.size().y,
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
            font(&theme::BODY),
            theme::now().text,
            self.text,
        );
        self.row(galley.size().y)
    }
}

impl State {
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
                let h = cols.measure(ui, &cues[i]);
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
                        .font(font(&theme::BODY))
                        .color(muted),
                )
                .wrap(),
            );
        }
        CueList::Empty => line(ui, labels::NO_CUES, warn),
        CueList::Ready(_) => {}
    }
}

/// Timecode and text ink over a `latch` fill at `mark` of its strength.
fn inks(colors: &theme::Palette, mark: f32) -> (Color32, Color32) {
    if mark >= INK_FLIP {
        (colors.text_on_latch, colors.text_on_latch)
    } else if mark > 0.0 {
        // The muted ink is too near the fill once it starts to show.
        (colors.text, colors.text)
    } else {
        (colors.text_muted, colors.text)
    }
}

/// Draws one row. A press gives the time it seeks to.
fn row(
    ui: &mut Ui,
    cx: &mut Cx,
    cols: &Columns,
    cue: &Cue,
    rect: Rect,
    id: Id,
    on: bool,
) -> Option<f64> {
    let go = seek_time(cue.start, &cx.vm.transport);
    let time = frame_timecode_at(&cx.vm.transport, go);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, on, format!("{time} {}", cue.text))
    });
    let mark = ui.ctx().animate_bool_with_time(id, on, MARK_FADE);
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
    let top = rect.top() + theme::SPACE_2;
    let (time_color, text_color) = inks(&colors, mark);
    let time = ui
        .painter()
        .layout_no_wrap(time, font(&theme::DATA), time_color);
    // Mono and body text differ in height: center the time on the first text line.
    let time_at = pos2(
        rect.left() + theme::SPACE_3,
        top + (cols.line - time.size().y) / 2.0,
    );
    ui.painter().galley(time_at, time, time_color);
    let text = ui
        .painter()
        .layout(cue.text.clone(), font(&theme::BODY), text_color, cols.text);
    let text_at = pos2(rect.left() + cols.time + 2.0 * theme::SPACE_3, top);
    ui.painter().galley(text_at, text, text_color);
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
    let ui = &mut child;
    let pass = ui.ctx().cumulative_pass_nr();
    let playing = cx.vm.transport.playing;
    let new_list = s.list != cues.id() || s.heights.len() != cues.len();
    // Following starts again with a new list, when the tab opens and when play starts.
    if new_list {
        s.pressed = None;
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
    let cols = Columns::new(ui, width);
    if new_list || s.width != width {
        let top = if new_list { 0 } else { s.row_at(s.offset) };
        s.list = cues.id();
        s.width = width;
        s.heights = cues.iter().map(|c| cols.estimate(c)).collect();
        s.measured = vec![false; cues.len()];
        s.sum();
        s.offset = s.tops[top];
    }
    let view = rect.height();
    let position = cx.vm.transport.position;
    let time = ui.input(|i| i.time);
    let now = current(cues, position);
    if s.pressed
        .is_some_and(|(_, go, until)| (position - go).abs() < TOLERANCE * 10.0 || time > until)
    {
        s.pressed = None;
    }
    // The cue whose place the list keeps.
    let anchor = s.pressed.map(|p| p.0).or(now);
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
    if s.follow {
        let target = anchor
            .map_or(0.0, |n| s.tops[n] - view * ANCHOR)
            .clamp(0.0, (total - view).max(0.0));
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
            let row_rect =
                Rect::from_min_size(origin + vec2(0.0, s.tops[i]), vec2(width, s.heights[i]));
            let id = state_id().with((cues.id(), i));
            if let Some(go) = row(ui, cx, &cols, cue, row_rect, id, on) {
                pressed = Some((i, go, time + PRESS_HOLD));
            }
        }
    });
    if pressed.is_some() {
        s.follow = true;
        s.pressed = pressed;
    } else if !s.follow {
        s.offset = out.state.unclamped_offset().y;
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
                    let (time, text) = inks(colors, mark);
                    for ink in [time, text] {
                        let got = contrast(ink, fill);
                        assert!(got >= 3.5, "{theme:?} mark {mark}: {got}");
                    }
                }
            }
        }
    }
}
