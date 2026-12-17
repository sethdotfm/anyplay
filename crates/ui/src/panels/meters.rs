//! The mode row, the meter channels and the track brackets (SPEC 6, 7.5; DESIGN.md meter channel).

use crate::action::Action;
use crate::labels;
use crate::model::{Channel, LoudnessTargetView, Mode, Session, Side, Track, VOLUME_OFF_DB};
use crate::panels::loudness;
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Size};
use crate::widgets::segment::Segments;
use crate::widgets::{at, focus_ring};
use egui::{
    Color32, CornerRadius, Key, Modifiers, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};

const NUMBERS_HEIGHT: f32 = 2.0 * theme::METER_NUMBER_LINE;
/// Everything under the mode row except the bars. With 120 px bars it is the 186 px that the section needs.
const METERS_FIXED: f32 = theme::METER_CLIP_ROW
    + theme::METER_NUMBERS_GAP
    + NUMBERS_HEIGHT
    + theme::METER_BRACKET_GAP
    + theme::METER_BRACKET_HEIGHT
    + theme::METER_BOTTOM_PAD;
/// Numbers alternate between two lines above this many channels.
const STAGGER_ABOVE: usize = 16;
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
    pub column: Rect,
    pub clip: Rect,
    pub bar: Rect,
    pub number: Rect,
    pub monitor: Rect,
}

#[derive(Clone, Debug)]
pub struct Layout {
    /// The joined SOLO, MUTE and MONITOR control starts at its left edge.
    pub modes: Rect,
    /// The volume fader, between the mode control and RESET.
    pub volume: Rect,
    pub reset: Rect,
    pub scale: Rect,
    /// "dBFS", level with the channel numbers.
    pub unit: Rect,
    pub channels: Vec<ChannelRects>,
    pub brackets: Rect,
}

/// Room that the SOLO, MUTE and MONITOR control takes at the left of the mode row: its measured
/// width (about 194 px) with a little to spare. What it leaves goes to the fader.
const MODES_RESERVE: f32 = 200.0;
/// Height of the fader track, and of its handle.
const VOLUME_TRACK_H: f32 = 4.0;
const VOLUME_HANDLE_W: f32 = 6.0;
/// The handle grows by this much while the pointer is on the fader, and again while it is held.
const VOLUME_HANDLE_GROW: f32 = 2.0;
/// Opacity of the wash over a channel under the pointer, and while it is pressed. Over the bar, so
/// it has to stay light enough to leave the level readable.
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

/// The wash over a channel column for the pointer state: none at rest and when disabled.
pub fn channel_wash(enabled: bool, hovered: bool, pressed: bool) -> Option<u8> {
    match (enabled, hovered, pressed) {
        (true, _, true) => Some(CHANNEL_PRESS_ALPHA),
        (true, true, false) => Some(CHANNEL_HOVER_ALPHA),
        _ => None,
    }
}

/// The shortest fader that still sets whole dB with the pointer.
const VOLUME_MIN_WIDTH: f32 = 80.0;
/// The inner width that holds the modes, a fader of that length and RESET on one row. A section
/// narrower than this, such as the fullscreen overlay of a stereo file, stacks the fader and
/// RESET under the modes.
const ONE_ROW_MIN_INNER: f32 =
    MODES_RESERVE + theme::SPACE_4 + VOLUME_MIN_WIDTH + theme::SPACE_4 + theme::METER_RESET_WIDTH;

fn stacked(section_width: f32) -> bool {
    section_width - 2.0 * theme::SPACE_5 < ONE_ROW_MIN_INNER
}

/// The mode band: one row, or two when the section is too narrow for one.
fn mode_band(section_width: f32) -> f32 {
    if stacked(section_width) {
        theme::METER_MODE_BAND + theme::CONTROL_H + theme::SPACE_2
    } else {
        theme::METER_MODE_BAND
    }
}

/// The height of a meters section whose bars are `bar_height` tall.
pub fn section_height(bar_height: f32) -> f32 {
    theme::METER_MODE_BAND + METERS_FIXED + bar_height
}

/// As `section_height`, for a section `width` wide: it is taller when the mode row stacks.
pub fn section_height_at(width: f32, bar_height: f32) -> f32 {
    mode_band(width) + METERS_FIXED + bar_height
}

/// The width that shows `channel_count` bars at their widest, with the scale, the insets and
/// room for the mode control. Wider sections leave the empty space right of the bars.
pub fn content_width(channel_count: usize) -> f32 {
    let n = channel_count.max(1) as f32;
    let bars = theme::METER_SCALE_WIDTH
        + n * theme::METER_BAR_MAX_WIDTH
        + (n - 1.0) * theme::METER_CHANNEL_GAP;
    2.0 * theme::SPACE_5 + bars.max(MODES_RESERVE)
}

/// The bar height that fills `section`, never below the token.
fn bar_height(section: Rect) -> f32 {
    (section.height() - mode_band(section.width()) - METERS_FIXED).max(theme::METER_BAR_MIN_HEIGHT)
}

/// Where everything goes inside the meters section. Pure, so tests can aim at it.
pub fn layout(section: Rect, channel_count: usize) -> Layout {
    let inner = section.shrink2(vec2(theme::SPACE_5, 0.0));
    let mode_top = section.top() + (theme::METER_MODE_BAND - theme::CONTROL_H) / 2.0;
    let (modes, volume, reset);
    if stacked(section.width()) {
        let row2 = mode_top + theme::CONTROL_H + theme::SPACE_2;
        modes = Rect::from_min_size(
            pos2(inner.left(), mode_top),
            vec2(MODES_RESERVE, theme::CONTROL_H),
        );
        reset = Rect::from_min_size(
            pos2(inner.right() - theme::METER_RESET_WIDTH, row2),
            vec2(theme::METER_RESET_WIDTH, theme::CONTROL_H),
        );
        let volume_right = (reset.left() - theme::SPACE_4).max(inner.left());
        volume = Rect::from_min_max(
            pos2(inner.left(), row2),
            pos2(volume_right, row2 + theme::CONTROL_H),
        );
    } else {
        reset = Rect::from_min_size(
            pos2(inner.right() - theme::METER_RESET_WIDTH, mode_top),
            vec2(theme::METER_RESET_WIDTH, theme::CONTROL_H),
        );
        let volume_left = inner.left() + MODES_RESERVE + theme::SPACE_4;
        modes = Rect::from_min_max(
            pos2(inner.left(), mode_top),
            pos2(volume_left - theme::SPACE_4, mode_top + theme::CONTROL_H),
        );
        let volume_right = (reset.left() - theme::SPACE_4).max(volume_left);
        volume = Rect::from_min_max(
            pos2(volume_left, mode_top),
            pos2(volume_right, mode_top + theme::CONTROL_H),
        );
    }
    let meters_top = section.top() + mode_band(section.width());
    let bar_height = bar_height(section);
    let meters_height =
        theme::METER_CLIP_ROW + bar_height + theme::METER_NUMBERS_GAP + NUMBERS_HEIGHT;
    let scale = Rect::from_min_size(
        pos2(inner.left(), meters_top),
        vec2(theme::METER_SCALE_WIDTH, meters_height),
    );
    let channels_left = inner.left() + theme::METER_SCALE_WIDTH;
    let available = inner.right() - channels_left;
    let n = channel_count.max(1) as f32;
    let width =
        ((available - (n - 1.0) * theme::METER_CHANNEL_GAP) / n).min(theme::METER_BAR_MAX_WIDTH);
    let staggered = channel_count > STAGGER_ABOVE;
    let channels: Vec<ChannelRects> = (0..channel_count)
        .map(|i| {
            let x = channels_left + i as f32 * (width + theme::METER_CHANNEL_GAP);
            let column = Rect::from_min_size(pos2(x, meters_top), vec2(width, meters_height));
            let clip = Rect::from_min_size(column.min, vec2(width, theme::METER_CLIP_HEIGHT));
            let bar = Rect::from_min_size(
                pos2(x, meters_top + theme::METER_CLIP_ROW),
                vec2(width, bar_height),
            );
            let numbers_top = bar.bottom() + theme::METER_NUMBERS_GAP;
            let line = |l: f32| {
                Rect::from_min_size(
                    pos2(x, numbers_top + l * theme::METER_NUMBER_LINE),
                    vec2(width, theme::METER_NUMBER_LINE),
                )
            };
            // Staggered numbers: odd channels on the first line, even on the second. The monitor marker takes the other line.
            let number_line = if staggered && i % 2 == 1 { 1.0 } else { 0.0 };
            ChannelRects {
                column,
                clip,
                bar,
                number: line(number_line),
                monitor: line(1.0 - number_line),
            }
        })
        .collect();
    let used_width = channels
        .last()
        .map_or(available, |c| c.column.right() - channels_left);
    let brackets = Rect::from_min_size(
        pos2(
            channels_left,
            meters_top + meters_height + theme::METER_BRACKET_GAP,
        ),
        vec2(used_width, theme::METER_BRACKET_HEIGHT),
    );
    let unit = Rect::from_min_size(
        pos2(
            inner.left(),
            meters_top + theme::METER_CLIP_ROW + bar_height + 6.0,
        ),
        vec2(theme::METER_SCALE_WIDTH, theme::METER_SCALE_LABEL_HEIGHT),
    );
    Layout {
        modes,
        volume,
        reset,
        scale,
        unit,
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
    if enabled {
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

    let label = ch.number.to_string();
    let (token, color) = if ch.soloed {
        (NUMBER_TEXT_STRONG, theme::now().text_on_latch)
    } else if ch.muted {
        (SCALE_TEXT, theme::now().text_disabled)
    } else if ch.silent {
        (NUMBER_TEXT_STRONG, theme::now().status_warn)
    } else {
        (SCALE_TEXT, theme::now().text_muted)
    };
    if ch.soloed {
        p.rect_filled(
            r.number,
            CornerRadius::same(theme::RADIUS_MARK as u8),
            theme::now().latch,
        );
    }
    let galley = p.layout_no_wrap(label.clone(), crate::widgets::font(&token), color);
    let pos = r.number.center() - galley.size() / 2.0;
    p.galley(pos, galley.clone(), color);
    if ch.muted {
        let y = r.number.center().y;
        let half = galley.size().x / 2.0;
        p.line_segment(
            [
                pos2(r.number.center().x - half, y),
                pos2(r.number.center().x + half, y),
            ],
            Stroke::new(theme::STROKE, theme::now().text_disabled),
        );
    }

    paint_route(ui, r.monitor, ch.route);
}

/// The marker shows the route that the audio uses: white for L, R and M, grey for X.
fn paint_route(ui: &Ui, rect: Rect, route: Option<Side>) {
    let (text, color) = match route {
        Some(Side::Left) => (labels::ROUTE_LEFT, theme::now().current),
        Some(Side::Right) => (labels::ROUTE_RIGHT, theme::now().current),
        Some(Side::Mono) => (labels::ROUTE_MONO, theme::now().current),
        None => (labels::ROUTE_OFF, theme::now().text_muted),
    };
    let p = ui.painter();
    let g = p.layout_no_wrap(text.to_owned(), crate::widgets::font(&SCALE_TEXT), color);
    p.galley(rect.center() - g.size() / 2.0, g, color);
}

fn paint_scale(ui: &Ui, l: &Layout) {
    let bar = l.channels[0].bar;
    let right = l.scale.right() - 8.0;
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
    let pos = pos2(right - g.size().x, l.unit.center().y - g.size().y / 2.0);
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

/// What a press on channel `number` does in the selected mode.
fn press_channel(cx: &mut Cx, number: usize) {
    match cx.view.mode {
        Mode::Solo => cx.actions.push(Action::ToggleSolo(number)),
        Mode::Mute => cx.actions.push(Action::ToggleMute(number)),
        Mode::Monitor => cx.actions.push(Action::CycleRoute(number)),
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

fn mode_row(ui: &mut Ui, cx: &mut Cx, l: &Layout, enabled: bool) {
    let names = [labels::SOLO, labels::MUTE, labels::MONITOR];
    let current = match cx.view.mode {
        Mode::Solo => 0,
        Mode::Mute => 1,
        Mode::Monitor => 2,
    };
    let pressed = at(ui, l.modes, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            Segments::new(ui.scope_id().with("modes"), &names)
                .chosen(Some(current))
                .show(ui)
        })
        .inner
    });
    if let Some(i) = pressed {
        let mode = [Mode::Solo, Mode::Mute, Mode::Monitor][i];
        cx.view.mode = mode;
    }
    volume_fader(ui, cx, l.volume, enabled);
    let out = at(ui, l.reset, |ui| {
        Button::new(labels::RESET)
            .size(Size::Compact)
            .width(l.reset.width())
            .enabled(enabled)
            .show(ui)
    });
    if out.pressed {
        // RESET also resets the patching, and SOLO is the mode at open.
        cx.view.mode = Mode::Solo;
        cx.actions.push(Action::ResetMeters);
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let count = cx.vm.audio.channels.len();
    let l = layout(rect, count);
    let has_audio = count > 0;
    mode_row(ui, cx, &l, has_audio && ui.is_enabled());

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
    let channels = cx.vm.audio.channels.clone();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let target = cx.vm.loudness_target.clone();
    for (i, (ch, r)) in channels.iter().zip(&l.channels).enumerate() {
        // The whole column is the click target.
        let id = ui.scope_id().with(("channel", ch.number));
        let response = ui.interact(r.column, id, sense);
        // The marker cycles the route in every mode. Registered after the column, so it wins.
        let tag_id = ui.scope_id().with(("route", ch.number));
        let tag = ui.interact(r.monitor, tag_id, sense);
        let on_tag = tag.hovered() || tag.is_pointer_button_down_on();
        if on_tag && enabled {
            // The marker is its own control, so it gets its own plate under its letter.
            ui.painter().rect_filled(
                r.monitor,
                CornerRadius::same(theme::RADIUS_MARK as u8),
                theme::now().surface_hover,
            );
        }
        paint_channel(ui, r, ch, limit);
        if let Some(t) = &target {
            paint_target_marks(ui, l.scale, r.bar, t, i == 0);
        }
        let wash = channel_wash(
            enabled,
            response.hovered() && !on_tag,
            response.is_pointer_button_down_on() && !on_tag,
        );
        if let Some(alpha) = wash {
            ui.painter().rect_filled(
                r.column,
                CornerRadius::same(1),
                theme::now().text.gamma_multiply(f32::from(alpha) / 255.0),
            );
        }
        if enabled && (response.hovered() || tag.hovered()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, labels::ch(ch.number)));
        if enabled && response.has_focus() {
            focus_ring(ui, r.column);
        }
        let pressed = enabled
            && response.hovered()
            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        if pressed {
            let shift = ui.input(|i| i.modifiers.shift);
            if shift {
                cx.actions.push(Action::ClearClip(None));
            } else if ch.clipped {
                // A latched channel only clears. The next press does the mode action.
                cx.actions.push(Action::ClearClip(Some(ch.number)));
            } else {
                press_channel(cx, ch.number);
            }
        }
        if enabled && ch.clipped {
            response.on_hover_text(labels::reset_ch_hover(ch.number));
        }

        tag.widget_info(|| {
            WidgetInfo::labeled(Role::Button, enabled, labels::ch_output(ch.number))
        });
        if enabled && tag.has_focus() {
            focus_ring(ui, r.monitor);
        }
        if enabled && tag.clicked() {
            cx.actions.push(Action::CycleRoute(ch.number));
        }
    }

    // Alt+1 to Alt+9 and Alt+0 act on channels 1 to 10, unless the operator is typing. Plain
    // number keys jump through the file and the app takes them first.
    if enabled && !ui.ctx().egui_wants_keyboard_input() {
        for (i, key) in NUMBER_KEYS.iter().enumerate() {
            if i < count && ui.input_mut(|input| input.consume_key(Modifiers::ALT, *key)) {
                press_channel(cx, i + 1);
            }
        }
    }
    paint_brackets(ui, &l, &cx.vm.audio.tracks);
}
