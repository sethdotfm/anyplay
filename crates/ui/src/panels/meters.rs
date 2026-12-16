//! The mode row, the meter channels and the track brackets (SPEC 6, 7.5; DESIGN.md meter channel).

use crate::action::Action;
use crate::labels;
use crate::model::{Channel, Mode, Session, Side, Track};
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, focus_ring};
use egui::{Color32, CornerRadius, Key, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

const SCALE_WIDTH: f32 = 28.0;
const CHANNEL_GAP: f32 = 3.0;
const CLIP_HEIGHT: f32 = 10.0;
const NUMBER_HEIGHT: f32 = 22.0;
const MONITOR_HEIGHT: f32 = 14.0;
const ROW_GAP: f32 = 2.0;
/// Clip light, number and monitor marker with their gaps: the parts of a column that do not scale.
const COLUMN_FIXED: f32 = CLIP_HEIGHT + NUMBER_HEIGHT + MONITOR_HEIGHT + 3.0 * ROW_GAP;
const BRACKET_HEIGHT: f32 = 16.0;
/// Padding above the mode row, between the mode row and the meters, and below the brackets.
const PAD: f32 = theme::S2;
/// Everything in the section except the bars.
const SECTION_FIXED: f32 =
    PAD + theme::BUTTON_COMPACT_HEIGHT + PAD + COLUMN_FIXED + theme::S1 + BRACKET_HEIGHT + PAD;
const FLOOR_DB: f32 = -60.0;
const SCALE_DB: [f32; 7] = [0.0, -6.0, -12.0, -20.0, -30.0, -40.0, -60.0];
/// Reference line of DESIGN.md.
const REFERENCE_DB: f32 = -20.0;
const MUTED_OPACITY: f32 = 0.35;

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
    pub modes: [Rect; 4],
    pub scale: Rect,
    pub channels: Vec<ChannelRects>,
    pub brackets: Rect,
}

/// The height of a meters section whose bars are `bar_height` tall.
pub fn section_height(bar_height: f32) -> f32 {
    SECTION_FIXED + bar_height
}

/// The bar height that fills `section`, never below the token.
fn bar_height(section: Rect) -> f32 {
    (section.height() - SECTION_FIXED).max(theme::METER_BAR_MIN_HEIGHT)
}

/// Where everything goes inside the meters section. Pure, so tests can aim at it.
pub fn layout(section: Rect, channel_count: usize) -> Layout {
    let inner = section.shrink2(vec2(theme::S3, 0.0));
    let modes_top = section.top() + PAD;
    let mode_width = (inner.width() - 3.0 * theme::S2) / 4.0;
    let modes = std::array::from_fn(|i| {
        Rect::from_min_size(
            pos2(
                inner.left() + i as f32 * (mode_width + theme::S2),
                modes_top,
            ),
            vec2(mode_width, theme::BUTTON_COMPACT_HEIGHT),
        )
    });
    let meters_top = modes_top + theme::BUTTON_COMPACT_HEIGHT + PAD;
    let bar_height = bar_height(section);
    let meters_height = COLUMN_FIXED + bar_height;
    let scale = Rect::from_min_size(
        pos2(inner.left(), meters_top),
        vec2(SCALE_WIDTH, meters_height),
    );
    let channels_left = inner.left() + SCALE_WIDTH + theme::S1;
    let channels_width = inner.right() - channels_left;
    let n = channel_count.max(1) as f32;
    let width = (channels_width - (n - 1.0) * CHANNEL_GAP) / n;
    let channels = (0..channel_count)
        .map(|i| {
            let x = channels_left + i as f32 * (width + CHANNEL_GAP);
            let column = Rect::from_min_size(pos2(x, meters_top), vec2(width, meters_height));
            let clip = Rect::from_min_size(column.min, vec2(width, CLIP_HEIGHT));
            let bar =
                Rect::from_min_size(pos2(x, clip.bottom() + ROW_GAP), vec2(width, bar_height));
            let number =
                Rect::from_min_size(pos2(x, bar.bottom() + ROW_GAP), vec2(width, NUMBER_HEIGHT));
            let monitor = Rect::from_min_size(
                pos2(x, number.bottom() + ROW_GAP),
                vec2(width, MONITOR_HEIGHT),
            );
            ChannelRects {
                column,
                clip,
                bar,
                number,
                monitor,
            }
        })
        .collect();
    let brackets = Rect::from_min_size(
        pos2(channels_left, meters_top + meters_height + theme::S1),
        vec2(channels_width, BRACKET_HEIGHT),
    );
    Layout {
        modes,
        scale,
        channels,
        brackets,
    }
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
    p.rect_filled(bar, radius, theme::METER_TRACK);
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
            theme::METER_PEAK,
        );
        fill(
            db_to_y(bar, top_db),
            db_to_y(bar, limit_dbtp),
            0.0,
            theme::CAUTION_AMBER,
        );
    } else {
        fill(
            db_to_y(bar, ch.peak_dbfs),
            bar.bottom(),
            0.0,
            theme::METER_PEAK,
        );
    }
    fill(
        db_to_y(bar, ch.rms_dbfs),
        bar.bottom(),
        bar.width() * 0.25,
        theme::METER_RMS,
    );
    if ch.hold_dbfs.is_finite() {
        let y = db_to_y(bar, ch.hold_dbfs);
        fill(
            (y - 1.0).max(bar.top()),
            (y + 1.0).min(bar.bottom()),
            0.0,
            theme::METER_HOLD,
        );
    }
    let y = db_to_y(bar, REFERENCE_DB);
    p.line_segment(
        [pos2(bar.left(), y), pos2(bar.right(), y)],
        Stroke::new(1.0, theme::TEXT_DISABLED),
    );
    if ch.clipped {
        let top = Rect::from_min_size(bar.min, vec2(bar.width(), 4.0));
        p.rect_filled(top, 0.0, theme::WARNING_RED);
    }
}

fn paint_channel(ui: &Ui, r: &ChannelRects, ch: &Channel, limit_dbtp: f32, pending_left: bool) {
    let p = ui.painter();
    let clip_color = if ch.clipped {
        theme::WARNING_RED
    } else {
        theme::METER_TRACK
    };
    p.rect_filled(r.clip, CornerRadius::same(1), clip_color);
    paint_bar(ui, r.bar, ch, limit_dbtp);

    let label = ch.number.to_string();
    let (token, color) = if ch.soloed {
        (NUMBER_TEXT_STRONG, theme::ON_SELECT)
    } else if ch.muted {
        (SCALE_TEXT, theme::TEXT_DISABLED)
    } else if ch.silent {
        (NUMBER_TEXT_STRONG, theme::CAUTION_AMBER)
    } else {
        (SCALE_TEXT, theme::TEXT_SECONDARY)
    };
    if ch.soloed {
        p.rect_filled(
            r.number,
            CornerRadius::same(theme::RADIUS_SM as u8),
            theme::SELECT_CYAN,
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
            Stroke::new(1.0, theme::TEXT_DISABLED),
        );
    }

    let side = if pending_left {
        Some(Side::Left)
    } else {
        ch.monitor
    };
    if let Some(side) = side {
        let mark = match side {
            Side::Left => labels::MONITOR_LEFT,
            Side::Right => labels::MONITOR_RIGHT,
        };
        let g = p.layout_no_wrap(
            mark.to_owned(),
            crate::widgets::font(&SCALE_TEXT),
            theme::SELECT_CYAN,
        );
        p.galley(r.monitor.center() - g.size() / 2.0, g, theme::SELECT_CYAN);
    }
}

fn paint_scale(ui: &Ui, scale: Rect, bar_top: f32, bar_bottom: f32) {
    let bar = Rect::from_min_max(pos2(scale.left(), bar_top), pos2(scale.right(), bar_bottom));
    for db in SCALE_DB {
        let y = db_to_y(bar, db);
        let label = if db == 0.0 {
            "0".to_owned()
        } else {
            format!("{}{}", labels::MINUS, -db)
        };
        let g = ui.painter().layout_no_wrap(
            label,
            crate::widgets::font(&SCALE_TEXT),
            theme::TEXT_SECONDARY,
        );
        // Keep the first and last labels inside the bar.
        let top = (y - g.size().y / 2.0).clamp(bar.top(), bar.bottom() - g.size().y);
        ui.painter().galley(
            pos2(scale.right() - 2.0 - g.size().x, top),
            g,
            theme::TEXT_SECONDARY,
        );
    }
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
            Stroke::new(1.0, theme::TEXT_DISABLED),
        );
        let g = ui.painter().layout_no_wrap(
            b.label.clone(),
            crate::widgets::font(&SCALE_TEXT),
            theme::TEXT_SECONDARY,
        );
        let width = right - left;
        // A label wider than its bracket would run into the next one, so it starts at the left edge.
        let x = if g.size().x <= width {
            (left + right) / 2.0 - g.size().x / 2.0
        } else {
            left
        };
        ui.painter()
            .galley(pos2(x, y + 2.0), g, theme::TEXT_SECONDARY);
    }
}

/// What a press on channel `number` does in the selected mode.
fn press_channel(cx: &mut Cx, number: usize) {
    match cx.view.mode {
        Mode::Solo => cx.actions.push(Action::ToggleSolo(number)),
        Mode::Mute => cx.actions.push(Action::ToggleMute(number)),
        Mode::Monitor => match cx.view.monitor_first.take() {
            None => cx.view.monitor_first = Some(number),
            Some(left) => cx.actions.push(Action::SetMonitorPair(left, number)),
        },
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

fn mode_row(ui: &mut Ui, cx: &mut Cx, rects: &[Rect; 4], enabled: bool) {
    let modes = [
        (labels::SOLO, Some(Mode::Solo)),
        (labels::MUTE, Some(Mode::Mute)),
        (labels::MONITOR, Some(Mode::Monitor)),
        (labels::RESET, None),
    ];
    for (rect, (label, mode)) in rects.iter().zip(modes) {
        let selected = mode == Some(cx.view.mode);
        let out = at(ui, *rect, |ui| {
            Button::new(label)
                .size(Size::Compact)
                .width(rect.width())
                .selected(selected)
                .enabled(enabled)
                .show(ui)
        });
        if !out.pressed {
            continue;
        }
        match mode {
            Some(mode) => {
                if cx.view.mode != mode {
                    cx.view.monitor_first = None;
                }
                cx.view.mode = mode;
            }
            None => cx.actions.push(Action::ResetMeters),
        }
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let count = cx.vm.audio.channels.len();
    let l = layout(rect, count);
    let has_audio = count > 0;
    mode_row(ui, cx, &l.modes, has_audio && ui.is_enabled());

    if !has_audio {
        let caption = if cx.vm.session == Session::Live {
            labels::NO_AUDIO
        } else {
            labels::NO_AUDIO_IN_FILE
        };
        let area = Rect::from_min_max(
            l.scale.left_top(),
            pos2(rect.right() - theme::S3, l.scale.bottom()),
        );
        let g = ui.painter().layout_no_wrap(
            caption.to_owned(),
            crate::widgets::font(&theme::LABEL),
            theme::TEXT_SECONDARY,
        );
        ui.painter()
            .galley(area.center() - g.size() / 2.0, g, theme::TEXT_SECONDARY);
        return;
    }

    paint_scale(
        ui,
        l.scale,
        l.channels[0].bar.top(),
        l.channels[0].bar.bottom(),
    );
    let limit = cx.vm.audio.true_peak_limit_dbtp;
    let enabled = ui.is_enabled();
    let channels = cx.vm.audio.channels.clone();
    for (ch, r) in channels.iter().zip(&l.channels) {
        let pending_left = cx.view.monitor_first == Some(ch.number);
        paint_channel(ui, r, ch, limit, pending_left);
        // The whole column is the click target.
        let id = ui.scope_id().with(("channel", ch.number));
        let response = ui.interact(
            r.column,
            id,
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, labels::ch(ch.number)));
        if enabled && response.has_focus() {
            focus_ring(ui, r.column);
        }
        let pressed = enabled
            && response.hovered()
            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        if pressed {
            press_channel(cx, ch.number);
        }
    }

    // Keys 1 to 9 and 0 act on channels 1 to 10, unless the operator is typing.
    if enabled && !ui.ctx().egui_wants_keyboard_input() {
        for (i, key) in NUMBER_KEYS.iter().enumerate() {
            if i < count && ui.input(|input| input.key_pressed(*key)) {
                press_channel(cx, i + 1);
            }
        }
    }
    paint_brackets(ui, &l, &cx.vm.audio.tracks);
}
