//! The control band, the meter channels with their strip rows, and the track brackets (SPEC 6, 7.5; DESIGN.md meter channel).

use crate::action::Action;
use crate::labels;
use crate::model::{Channel, LoudnessTargetView, Session, Side, Track, VOLUME_OFF_DB};
use crate::panels::loudness;
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, focus_ring};
use egui::{
    Color32, CornerRadius, Key, Modifiers, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};

/// The SOLO, MUTE and MONITOR rows under the channel numbers.
const STRIP_ROWS: usize = 3;
/// From the right end of the scale labels, the row captions and RESET to the first channel.
const CAPTION_INSET: f32 = 8.0;
const STRIP_HEIGHT: f32 =
    STRIP_ROWS as f32 * theme::METER_STRIP_ROW + (STRIP_ROWS - 1) as f32 * theme::METER_STRIP_GAP;
/// Everything under the control band except the bars. With 120 px bars it is the 210 px that the section needs.
const METERS_FIXED: f32 = theme::METER_CLIP_ROW
    + theme::METER_NUMBERS_GAP
    + STRIP_HEIGHT
    + theme::METER_BRACKET_GAP
    + theme::METER_BRACKET_HEIGHT
    + theme::METER_BOTTOM_PAD;
/// Above this many channels only odd channels show their number: two digits do not fit a cell.
const ODD_NUMBERS_ABOVE: usize = 16;
const FLOOR_DB: f32 = -60.0;
const SCALE_DB: [f32; 7] = [0.0, -6.0, -12.0, -20.0, -30.0, -40.0, -60.0];
/// Reference line of DESIGN.md.
const REFERENCE_DB: f32 = -20.0;
const MUTED_OPACITY: f32 = 0.35;
/// Length of the tick that a loudness mark has in the scale column.
const TARGET_TICK: f32 = 8.0;

const SCALE_TEXT: TextToken = theme::METER_SCALE;
const NUMBER_TEXT_STRONG: TextToken = TextToken {
    weight: 600,
    ..theme::METER_SCALE
};

/// Rectangles of one channel column and its parts.
#[derive(Clone, Copy, Debug)]
pub struct ChannelRects {
    /// The clip light and the bar: a press here clears the clip.
    pub column: Rect,
    pub clip: Rect,
    pub bar: Rect,
    /// The SOLO cell, which also carries the channel number.
    pub solo: Rect,
    /// False for an even channel above 16 channels.
    pub numbered: bool,
    pub mute: Rect,
    pub monitor: Rect,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub volume: Rect,
    /// At the foot of the scale column, away from the fader: RESET does not touch the volume.
    pub reset: Rect,
    pub scale: Rect,
    /// "dBFS", at the left of the scale, standing on the bottom line beside -60.
    pub unit: Rect,
    /// The captions of the strip rows, in the scale column.
    pub solo_caption: Rect,
    pub mute_caption: Rect,
    pub monitor_caption: Rect,
    pub channels: Vec<ChannelRects>,
    pub brackets: Rect,
}

/// Height of the fader track, and of its handle.
pub const VOLUME_TRACK_H: f32 = 4.0;
pub const VOLUME_HANDLE_W: f32 = 6.0;
/// The handle grows by this much while the pointer is on the fader, and again while it is held.
const VOLUME_HANDLE_GROW: f32 = 2.0;
/// Opacity of the wash over a strip cell or a clipped bar under the pointer, and while pressed.
/// Over the bar, so it has to stay light enough to leave the level readable.
const CHANNEL_HOVER_ALPHA: u8 = 18;
const CHANNEL_PRESS_ALPHA: u8 = 40;

/// The width of the fader handle: wider under the pointer and wider again while held, so the
/// handle answers before it moves. A disabled fader keeps the rest width.
pub fn volume_handle_width(enabled: bool, hovered: bool, pressed: bool) -> f32 {
    if !enabled {
        VOLUME_HANDLE_W
    } else if pressed {
        VOLUME_HANDLE_W + 2.0 * VOLUME_HANDLE_GROW
    } else if hovered {
        VOLUME_HANDLE_W + VOLUME_HANDLE_GROW
    } else {
        VOLUME_HANDLE_W
    }
}

/// The wash over a pressable part for the pointer state: none at rest and when disabled.
pub fn channel_wash(enabled: bool, hovered: bool, pressed: bool) -> Option<u8> {
    match (enabled, hovered, pressed) {
        (true, _, true) => Some(CHANNEL_PRESS_ALPHA),
        (true, true, false) => Some(CHANNEL_HOVER_ALPHA),
        _ => None,
    }
}

/// About 3 px for each whole dB, and room for the strip of the fullscreen overlay above it.
const VOLUME_MIN_WIDTH: f32 = 176.0;

/// The height of a meters section whose bars are `bar_height` tall.
pub fn section_height(bar_height: f32) -> f32 {
    theme::METER_CONTROL_BAND + METERS_FIXED + bar_height
}

/// The width that shows `channel_count` bars at their widest, with the scale, the insets and
/// room for the fader. Wider sections leave the empty space right of the bars.
pub fn content_width(channel_count: usize) -> f32 {
    let n = channel_count.max(1) as f32;
    let bars = theme::METER_SCALE_WIDTH
        + n * theme::METER_BAR_MAX_WIDTH
        + (n - 1.0) * theme::METER_CHANNEL_GAP;
    2.0 * theme::SPACE_5 + bars.max(VOLUME_MIN_WIDTH)
}

/// The bar height that fills `section`, never below the token.
fn bar_height(section: Rect) -> f32 {
    (section.height() - theme::METER_CONTROL_BAND - METERS_FIXED).max(theme::METER_BAR_MIN_HEIGHT)
}

/// Where everything goes inside the meters section. Pure, so tests can aim at it.
pub fn layout(section: Rect, channel_count: usize) -> Layout {
    let inner = section.shrink2(vec2(theme::SPACE_5, 0.0));
    let control_top = section.top() + (theme::METER_CONTROL_BAND - theme::CONTROL_H) / 2.0;
    let volume = Rect::from_min_size(
        pos2(inner.left(), control_top),
        vec2(inner.width(), theme::CONTROL_H),
    );
    let meters_top = section.top() + theme::METER_CONTROL_BAND;
    let bar_height = bar_height(section);
    let bars_bottom = meters_top + theme::METER_CLIP_ROW + bar_height;
    let strip_top = bars_bottom + theme::METER_NUMBERS_GAP;
    let row_top =
        |row: usize| strip_top + row as f32 * (theme::METER_STRIP_ROW + theme::METER_STRIP_GAP);
    let strip_bottom = strip_top + STRIP_HEIGHT;
    let scale = Rect::from_min_size(
        pos2(inner.left(), meters_top),
        vec2(theme::METER_SCALE_WIDTH, strip_bottom - meters_top),
    );
    // One more row of the strip. It ends above the meter handle, which covers the last 4 px of the
    // section, and its left edge clears the resize grip in the corner of the fullscreen overlay.
    let reset = Rect::from_min_size(
        pos2(
            scale.right() - CAPTION_INSET - theme::METER_RESET_WIDTH,
            row_top(STRIP_ROWS),
        ),
        vec2(theme::METER_RESET_WIDTH, theme::METER_STRIP_ROW),
    );
    let caption = |row: usize| {
        Rect::from_min_size(
            pos2(inner.left(), row_top(row)),
            vec2(theme::METER_SCALE_WIDTH, theme::METER_STRIP_ROW),
        )
    };
    let channels_left = inner.left() + theme::METER_SCALE_WIDTH;
    let available = inner.right() - channels_left;
    let n = channel_count.max(1) as f32;
    let width =
        ((available - (n - 1.0) * theme::METER_CHANNEL_GAP) / n).min(theme::METER_BAR_MAX_WIDTH);
    let odd_only = channel_count > ODD_NUMBERS_ABOVE;
    let channels: Vec<ChannelRects> = (0..channel_count)
        .map(|i| {
            let x = channels_left + i as f32 * (width + theme::METER_CHANNEL_GAP);
            let column = Rect::from_min_max(pos2(x, meters_top), pos2(x + width, bars_bottom));
            let clip = Rect::from_min_size(column.min, vec2(width, theme::METER_CLIP_HEIGHT));
            let bar = Rect::from_min_size(
                pos2(x, meters_top + theme::METER_CLIP_ROW),
                vec2(width, bar_height),
            );
            // A square button centered under its bar, or as wide as a narrower bar.
            let side = width.min(theme::METER_STRIP_ROW);
            let cell = |row: usize| {
                Rect::from_min_size(
                    pos2(x + (width - side) / 2.0, row_top(row)),
                    vec2(side, theme::METER_STRIP_ROW),
                )
            };
            ChannelRects {
                column,
                clip,
                bar,
                solo: cell(0),
                // Channel numbers count from 1, so index 0 is channel 1, an odd channel.
                numbered: !odd_only || i % 2 == 0,
                mute: cell(1),
                monitor: cell(2),
            }
        })
        .collect();
    let used_width = channels
        .last()
        .map_or(available, |c| c.column.right() - channels_left);
    let brackets = Rect::from_min_size(
        pos2(channels_left, strip_bottom + theme::METER_BRACKET_GAP),
        vec2(used_width, theme::METER_BRACKET_HEIGHT),
    );
    let unit = Rect::from_min_size(
        pos2(inner.left(), bars_bottom - theme::METER_SCALE_LABEL_HEIGHT),
        vec2(
            theme::METER_SCALE_WIDTH / 2.0,
            theme::METER_SCALE_LABEL_HEIGHT,
        ),
    );
    Layout {
        volume,
        reset,
        scale,
        unit,
        solo_caption: caption(0),
        mute_caption: caption(1),
        monitor_caption: caption(2),
        channels,
        brackets,
    }
}

/// The fader text: "-12 dB", "0 dB" or OFF at the floor.
pub fn volume_text(db: f32) -> String {
    if db <= VOLUME_OFF_DB {
        return labels::OFF.to_owned();
    }
    let n = db.round().min(0.0) as i32;
    let sign = if n < 0 { labels::MINUS } else { "" };
    labels::with_unit(format!("{sign}{}", n.abs()), labels::DB)
}

/// The track of the fader inside its rect: where the handle can go.
fn volume_track(volume: Rect) -> Rect {
    let h = VOLUME_HANDLE_W / 2.0;
    Rect::from_min_max(
        pos2(
            volume.left() + h,
            volume.bottom() - VOLUME_TRACK_H - theme::SPACE_2,
        ),
        pos2(volume.right() - h, volume.bottom() - theme::SPACE_2),
    )
}

/// The volume under pointer `x`: whole dB, 0 dB at the right end, OFF at the left end, never above 0.
pub fn volume_at(volume: Rect, x: f32) -> f32 {
    let track = volume_track(volume);
    let fraction = ((x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return VOLUME_OFF_DB;
    }
    (VOLUME_OFF_DB * (1.0 - fraction)).round().min(0.0)
}

fn volume_x(volume: Rect, db: f32) -> f32 {
    let track = volume_track(volume);
    let fraction = 1.0 - db.clamp(VOLUME_OFF_DB, 0.0) / VOLUME_OFF_DB;
    track.left() + fraction * track.width()
}

fn volume_fader(ui: &mut Ui, cx: &mut Cx, rect: Rect, enabled: bool) {
    let db = cx.vm.audio.volume_db;
    let id = ui.scope_id().with("volume");
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, enabled, labels::VOLUME));
    // A drag that runs past the end keeps the hand.
    if enabled && (response.hovered() || response.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if enabled && response.double_clicked() {
        cx.actions.push(Action::SetVolume(0.0));
    } else if enabled
        && (response.dragged() || response.is_pointer_button_down_on())
        && let Some(p) = response.interact_pointer_pos()
    {
        let next = volume_at(rect, p.x);
        if next != db {
            cx.actions.push(Action::SetVolume(next));
        }
    }
    if enabled && response.has_focus() {
        let step = ui.input(|i| {
            i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32
        });
        if step != 0 {
            let next =
                (db.max(VOLUME_OFF_DB + 1.0).round() + step as f32).clamp(VOLUME_OFF_DB, 0.0);
            cx.actions.push(Action::SetVolume(next));
        }
        focus_ring(ui, rect);
    }
    let (caption, value, track_color, handle) = if enabled {
        (
            theme::now().text_muted,
            theme::now().text,
            theme::now().edge,
            theme::now().text,
        )
    } else {
        let d = theme::now().text_disabled;
        (d, d, theme::now().edge, d)
    };
    let p = ui.painter();
    let top = rect.top() + theme::SPACE_1;
    let cap = p.layout_no_wrap(
        labels::VOLUME.to_owned(),
        crate::widgets::font(&SCALE_TEXT),
        caption,
    );
    // Judged on the widest value, so the caption does not come and go during a drag.
    let widest = p
        .layout_no_wrap(
            volume_text(VOLUME_OFF_DB + 1.0),
            crate::widgets::font(&theme::DATA),
            value,
        )
        .size()
        .x;
    let g = p.layout_no_wrap(volume_text(db), crate::widgets::font(&theme::DATA), value);
    // The caption is smaller than the value, so both sit on the value's baseline.
    let base = top + loudness::baseline_offset(&g);
    if cap.size().x + theme::SPACE_4 + widest <= rect.width() {
        let cap_pos = pos2(rect.left(), base - loudness::baseline_offset(&cap));
        p.galley(cap_pos, cap, caption);
        p.galley(pos2(rect.right() - g.size().x, top), g, value);
    } else {
        // Too narrow for both: the value shows, and the hover text names the control.
        p.galley(pos2(rect.left(), top), g, value);
        response.clone().on_hover_text(labels::VOLUME);
    }
    let track = volume_track(rect);
    let radius = CornerRadius::same(2);
    p.rect_filled(track, radius, track_color);
    let x = volume_x(rect, db);
    // The part up to the handle is the level: neutral, because the fader is a value, not a selection.
    p.rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        radius,
        handle,
    );
    let width = volume_handle_width(
        enabled,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    let h = Rect::from_center_size(
        pos2(x, track.center().y),
        vec2(width, VOLUME_TRACK_H + 2.0 * theme::SPACE_2),
    );
    p.rect_filled(h, radius, handle);
}

pub fn db_to_y(bar: Rect, db: f32) -> f32 {
    let fraction = ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
    // NaN and minus infinity both mean no level.
    let fraction = if fraction.is_nan() { 0.0 } else { fraction };
    bar.bottom() - fraction * bar.height()
}

/// One bracket of the track row: a label over a run of channels.
#[derive(Clone, Debug, PartialEq)]
pub struct Bracket {
    pub label: String,
    pub first_channel: usize,
    pub channel_count: usize,
}

/// Mono tracks that sit next to each other share one bracket (SPEC 7.5).
pub fn brackets(tracks: &[Track]) -> Vec<Bracket> {
    let mut out: Vec<Bracket> = Vec::new();
    let mut channel = 0;
    let mut run: Option<(usize, usize, usize)> = None; // first track, last track, first channel
    let flush =
        |run: &mut Option<(usize, usize, usize)>, channel: usize, out: &mut Vec<Bracket>| {
            if let Some((first, last, start)) = run.take() {
                let label = if first == last {
                    labels::track(first, labels::MONO)
                } else {
                    labels::mono_tracks(first, last)
                };
                out.push(Bracket {
                    label,
                    first_channel: start,
                    channel_count: channel - start,
                });
            }
        };
    for track in tracks {
        if track.channel_count == 1 {
            run = match run {
                Some((first, _, start)) => Some((first, track.number, start)),
                None => Some((track.number, track.number, channel)),
            };
        } else {
            flush(&mut run, channel, &mut out);
            out.push(Bracket {
                label: labels::track(
                    track.number,
                    &labels::layout_name(&track.layout, track.channel_count),
                ),
                first_channel: channel,
                channel_count: track.channel_count,
            });
        }
        channel += track.channel_count;
    }
    flush(&mut run, channel, &mut out);
    out
}

fn muted(color: Color32, is_muted: bool) -> Color32 {
    if is_muted {
        color.gamma_multiply(MUTED_OPACITY)
    } else {
        color
    }
}

fn paint_bar(ui: &Ui, bar: Rect, ch: &Channel, limit_dbtp: f32) {
    let p = ui.painter();
    let radius = CornerRadius::same(1);
    p.rect_filled(bar, radius, theme::AP_METER_TRACK);
    let fill = |top: f32, bottom: f32, inset: f32, color: Color32| {
        if bottom - top > 0.0 {
            let r = Rect::from_min_max(
                pos2(bar.left() + inset, top),
                pos2(bar.right() - inset, bottom),
            );
            p.rect_filled(r, 0.0, muted(color, ch.muted));
        }
    };
    let top_db = ch.peak_dbfs.max(ch.true_peak_dbtp);
    if top_db > limit_dbtp {
        // Grey up to the limit, amber above it.
        fill(
            db_to_y(bar, limit_dbtp),
            bar.bottom(),
            0.0,
            theme::AP_METER_PEAK,
        );
        fill(
            db_to_y(bar, top_db),
            db_to_y(bar, limit_dbtp),
            0.0,
            theme::now().status_warn,
        );
    } else {
        fill(
            db_to_y(bar, ch.peak_dbfs),
            bar.bottom(),
            0.0,
            theme::AP_METER_PEAK,
        );
    }
    fill(
        db_to_y(bar, ch.rms_dbfs),
        bar.bottom(),
        bar.width() * 0.25,
        theme::AP_METER_RMS,
    );
    if ch.hold_dbfs.is_finite() {
        let y = db_to_y(bar, ch.hold_dbfs);
        fill(
            (y - 1.0).max(bar.top()),
            (y + 1.0).min(bar.bottom()),
            0.0,
            theme::AP_METER_HOLD,
        );
    }
    let y = db_to_y(bar, REFERENCE_DB);
    p.line_segment(
        [pos2(bar.left(), y), pos2(bar.right(), y)],
        Stroke::new(theme::STROKE, theme::now().text_disabled),
    );
    if ch.clipped {
        let top = Rect::from_min_size(bar.min, vec2(bar.width(), 4.0));
        p.rect_filled(top, 0.0, theme::now().status_error);
    }
}

/// The loudness target and the true peak limit as lines across a bar. The scale column gets a
/// short tick for each, so the mark reads against the numbers. A mark outside the scale is not drawn.
fn paint_target_marks(ui: &Ui, scale: Rect, bar: Rect, t: &LoudnessTargetView, with_tick: bool) {
    let p = ui.painter();
    for (db, color) in [
        (t.integrated_lufs, theme::now().edge),
        (t.true_peak_dbtp, theme::now().text_muted),
    ] {
        if !(FLOOR_DB..=0.0).contains(&db) {
            continue;
        }
        let y = db_to_y(bar, db);
        p.line_segment(
            [pos2(bar.left(), y), pos2(bar.right(), y)],
            Stroke::new(theme::STROKE, color),
        );
        if with_tick {
            p.line_segment(
                [pos2(scale.right() - TARGET_TICK, y), pos2(scale.right(), y)],
                Stroke::new(theme::STROKE_THICK, color),
            );
        }
    }
}

fn paint_channel(ui: &Ui, r: &ChannelRects, ch: &Channel, limit_dbtp: f32) {
    let p = ui.painter();
    let clip_color = if ch.clipped {
        theme::now().status_error
    } else {
        theme::AP_METER_TRACK
    };
    p.rect_filled(r.clip, CornerRadius::same(1), clip_color);
    paint_bar(ui, r.bar, ch, limit_dbtp);
}

/// The route that the audio uses, in `current`. A channel with no route has a blank button.
fn route_text(route: Option<Side>) -> Option<(String, Color32)> {
    let text = match route? {
        Side::Left => labels::ROUTE_LEFT,
        Side::Right => labels::ROUTE_RIGHT,
        Side::Mono => labels::ROUTE_MONO,
    };
    Some((text.to_owned(), theme::now().current))
}

/// The channel number in its SOLO cell: latch ink when soloed, amber when silent.
fn number_color(ch: &Channel, soloed: bool) -> Color32 {
    if soloed {
        theme::now().text_on_latch
    } else if ch.muted {
        theme::now().text_disabled
    } else if ch.silent {
        theme::now().status_warn
    } else {
        theme::now().text_muted
    }
}

fn paint_strip_captions(ui: &Ui, l: &Layout, enabled: bool) {
    let color = if enabled {
        theme::now().text_muted
    } else {
        theme::now().text_disabled
    };
    let right = l.scale.right() - CAPTION_INSET;
    for (text, rect) in [
        (labels::SOLO, l.solo_caption),
        (labels::MUTE, l.mute_caption),
        (labels::MONITOR, l.monitor_caption),
    ] {
        let g =
            ui.painter()
                .layout_no_wrap(text.to_owned(), crate::widgets::font(&theme::CAP), color);
        let pos = pos2(right - g.size().x, rect.center().y - g.size().y / 2.0);
        ui.painter().galley(pos, g, color);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StripRow {
    Solo,
    Mute,
    Monitor,
}

/// One cell of the channel strip: a small button. Returns true on a press.
fn strip_cell(
    ui: &mut Ui,
    rect: Rect,
    ch: &Channel,
    row: StripRow,
    numbered: bool,
    enabled: bool,
) -> bool {
    let id = ui.scope_id().with(("strip", row as u8, ch.number));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let latched = match row {
        StripRow::Solo => ch.soloed,
        StripRow::Mute => ch.muted,
        StripRow::Monitor => false,
    };
    let t = theme::now();
    let radius = CornerRadius::same(theme::RADIUS_MARK as u8);
    let fill = if latched {
        t.latch
    } else if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
        t.surface_hover
    } else {
        t.surface_control
    };
    let p = ui.painter();
    p.rect_filled(rect, radius, fill);
    if !latched {
        p.rect_stroke(
            rect,
            radius,
            Stroke::new(theme::STROKE, t.edge_soft),
            egui::StrokeKind::Inside,
        );
    }
    let text = match row {
        StripRow::Monitor => route_text(ch.route),
        StripRow::Solo if numbered => Some((ch.number.to_string(), number_color(ch, latched))),
        _ => None,
    };
    if let Some((text, color)) = text {
        let color = if enabled { color } else { t.text_disabled };
        let token = if row == StripRow::Solo && (latched || ch.silent) {
            NUMBER_TEXT_STRONG
        } else {
            SCALE_TEXT
        };
        let g = p.layout_no_wrap(text, crate::widgets::font(&token), color);
        p.galley(rect.center() - g.size() / 2.0, g, color);
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let name = match row {
        StripRow::Solo => labels::ch_solo(ch.number),
        StripRow::Mute => labels::ch_mute(ch.number),
        StripRow::Monitor => labels::ch_output(ch.number),
    };
    response.widget_info(|| {
        if row == StripRow::Monitor {
            WidgetInfo::labeled(Role::Button, enabled, &name)
        } else {
            WidgetInfo::selected(Role::CheckBox, enabled, latched, &name)
        }
    });
    if enabled && response.has_focus() {
        focus_ring(ui, rect);
    }
    let clicked = enabled && response.clicked();
    response.on_hover_text(name);
    clicked
}

fn paint_scale(ui: &Ui, l: &Layout) {
    let bar = l.channels[0].bar;
    let right = l.scale.right() - CAPTION_INSET;
    let p = ui.painter();
    for db in SCALE_DB {
        let label = if db == 0.0 {
            "0".to_owned()
        } else {
            format!("{}{}", labels::MINUS, -db)
        };
        let g = p.layout_no_wrap(
            label,
            crate::widgets::font(&SCALE_TEXT),
            theme::now().text_muted,
        );
        let y = db_to_y(bar, db) - g.size().y / 2.0;
        p.galley(pos2(right - g.size().x, y), g, theme::now().text_muted);
    }
    let g = p.layout_no_wrap(
        labels::DBFS.to_owned(),
        crate::widgets::font(&SCALE_TEXT),
        theme::now().text_muted,
    );
    let pos = pos2(l.unit.left(), l.unit.center().y - g.size().y / 2.0);
    p.galley(pos, g, theme::now().text_muted);
}

fn paint_brackets(ui: &Ui, layout: &Layout, tracks: &[Track]) {
    for b in brackets(tracks) {
        let Some(start) = layout.channels.get(b.first_channel) else {
            continue;
        };
        let Some(end) = layout.channels.get(b.first_channel + b.channel_count - 1) else {
            continue;
        };
        let (left, right) = (start.column.left(), end.column.right());
        let y = layout.brackets.top();
        ui.painter().line_segment(
            [pos2(left, y), pos2(right, y)],
            Stroke::new(theme::STROKE, theme::now().text_disabled),
        );
        let g = ui.painter().layout_no_wrap(
            b.label.clone(),
            crate::widgets::font(&SCALE_TEXT),
            theme::now().text_muted,
        );
        let width = right - left;
        // A label wider than its bracket would run into the next one, so it starts at the left edge.
        let x = if g.size().x <= width {
            (left + right) / 2.0 - g.size().x / 2.0
        } else {
            left
        };
        ui.painter()
            .galley(pos2(x, y + 2.0), g, theme::now().text_muted);
    }
}

const NUMBER_KEYS: [Key; 10] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
];

fn controls(ui: &mut Ui, cx: &mut Cx, l: &Layout, enabled: bool) {
    volume_fader(ui, cx, l.volume, enabled);
    let out = at(ui, l.reset, |ui| {
        Button::new(labels::RESET)
            .size(Size::Strip)
            .width(l.reset.width())
            .enabled(enabled)
            .show(ui)
    });
    if out.pressed {
        cx.actions.push(Action::ResetMeters);
    }
}

/// Alt+1 to Alt+9 and Alt+0 solo channels 1 to 10, unless the operator is typing. Plain number
/// keys jump through the file and the app takes them first. The shell calls this by itself while
/// the meters are in a window of their own: the keys of every window arrive in the main one.
pub fn solo_keys(ui: &mut Ui, cx: &mut Cx) {
    if !ui.is_enabled() || crate::focus::typing(ui.ctx()) {
        return;
    }
    let count = cx.vm.audio.channels.len();
    for (i, key) in NUMBER_KEYS.iter().enumerate() {
        if i < count && ui.input_mut(|input| input.consume_key(Modifiers::ALT, *key)) {
            cx.actions.push(Action::ToggleSolo(i + 1));
        }
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let count = cx.vm.audio.channels.len();
    let l = layout(rect, count);
    let has_audio = count > 0;
    controls(ui, cx, &l, has_audio && ui.is_enabled());

    if !has_audio {
        // No file, no note: NO AUDIO is a fact about an open file.
        if cx.vm.session == Session::Empty {
            return;
        }
        let area = Rect::from_min_max(
            l.scale.left_top(),
            pos2(rect.right() - theme::SPACE_5, l.scale.bottom()),
        );
        let g = ui.painter().layout_no_wrap(
            labels::NO_AUDIO.to_owned(),
            crate::widgets::font(&theme::LABEL),
            theme::now().text_muted,
        );
        ui.painter()
            .galley(area.center() - g.size() / 2.0, g, theme::now().text_muted);
        return;
    }

    paint_scale(ui, &l);
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    let enabled = ui.is_enabled();
    paint_strip_captions(ui, &l, enabled);
    let channels = cx.vm.audio.channels.clone();
    let target = cx.vm.loudness_target.clone();
    for (i, (ch, r)) in channels.iter().zip(&l.channels).enumerate() {
        paint_channel(ui, r, ch, limit);
        if let Some(t) = &target {
            paint_target_marks(ui, l.scale, r.bar, t, i == 0);
        }
        // A press on a bar only clears clip lights: its own, or with Shift every one (SPEC 7.5).
        let id = ui.scope_id().with(("channel", ch.number));
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(r.column, id, sense);
        if enabled && response.clicked() {
            if ui.input(|i| i.modifiers.shift) {
                cx.actions.push(Action::ClearClip(None));
            } else if ch.clipped {
                cx.actions.push(Action::ClearClip(Some(ch.number)));
            }
        }
        if enabled && ch.clipped {
            let wash = channel_wash(
                true,
                response.hovered(),
                response.is_pointer_button_down_on(),
            );
            if let Some(alpha) = wash {
                ui.painter().rect_filled(
                    r.column,
                    CornerRadius::same(1),
                    theme::now().text.gamma_multiply(f32::from(alpha) / 255.0),
                );
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, labels::ch(ch.number)));
            if response.has_focus() {
                focus_ring(ui, r.column);
            }
            response.on_hover_text(labels::reset_ch_hover(ch.number));
        }
        if strip_cell(ui, r.solo, ch, StripRow::Solo, r.numbered, enabled) {
            cx.actions.push(Action::ToggleSolo(ch.number));
        }
        if strip_cell(ui, r.mute, ch, StripRow::Mute, r.numbered, enabled) {
            cx.actions.push(Action::ToggleMute(ch.number));
        }
        if strip_cell(ui, r.monitor, ch, StripRow::Monitor, r.numbered, enabled) {
            cx.actions.push(Action::CycleRoute(ch.number));
        }
    }

    solo_keys(ui, cx);
    paint_brackets(ui, &l, &cx.vm.audio.tracks);
}
