//! The transport band of SPEC 4.3, 4.4 and 7.7: buttons, timecode readout and speed readout.

use crate::action::Action;
use crate::caution;
use crate::labels;
use crate::model::{Session, Transport};
use crate::panels::timeline;
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Icon, Look, Size, look};
use crate::widgets::speed_dial::{self, Gesture, Release};
use crate::widgets::{at, focus_ring, font};
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Pos2, Rect, Role, Sense, Ui, Vec2,
    WidgetInfo,
};

const BUTTON_COUNT: usize = 7;

/// (label, icon or glyph text, caption, width, selected, key hint, action)
type Spec<'a> = (
    &'a str,
    Result<Icon, &'a str>,
    &'a str,
    f32,
    bool,
    String,
    Action,
);

/// Gap between the controls of the row. The seven buttons, SPEED, LOOP and the readout fit the
/// 800 px that the left column has at a 1280 px window, with no shrink rule.
const GAP: f32 = theme::SPACE_4;
/// Readout rows: caption, timecode, frame line.
const READOUT_ROWS: [f32; 3] = [14.0, 30.0, 16.0];

/// One fixed format so the box never changes: the sign column is a space when positive, which
/// is as wide as the minus sign in Mono.
pub fn speed_text(speed: f32) -> String {
    let sign = if speed < 0.0 { labels::MINUS } else { " " };
    format!("{sign}{:.2}{}", speed.abs(), labels::TIMES)
}

/// The frame number with the word FRAME. The rate is in the fact strip and DF is in the caption.
fn frame_line(t: &Transport) -> String {
    let mark = if t.frame_approximate { "~" } else { "" };
    t.frame_number
        .map(|n| format!("{} {mark}{n}", labels::FRAME))
        .unwrap_or_default()
}

/// `HH:MM:SS` of a timecode. A camera has no frame count to show (SPEC 5.3).
fn clock(timecode: &str) -> &str {
    timecode.get(..8).unwrap_or(timecode)
}

/// The caption and its color, from the state of the timecode (SPEC 4.4).
fn caption(t: &Transport, live: bool) -> (&'static str, Color32) {
    if t.still {
        (labels::STILL, theme::now().text_disabled)
    } else if live {
        (labels::TIME_SINCE_OPEN, theme::now().text_muted)
    } else if t.timecode_not_set {
        let color = caution::color(labels::TIMECODE_NOT_SET).unwrap_or(theme::now().text_muted);
        (labels::TIMECODE_NOT_SET, color)
    } else if t.drop_frame {
        (labels::TIMECODE_DF, theme::now().text_muted)
    } else {
        (labels::TIMECODE, theme::now().text_muted)
    }
}

/// Where the readout starts: after the seven buttons, SPEED and LOOP, or at the pad in live mode.
pub fn readout_left(band: Rect, live: bool) -> f32 {
    let mut x = band.left() + theme::SPACE_5;
    if !live {
        x += 5.0 * theme::BUTTON_TRANSPORT_WIDTH
            + 2.0 * theme::BUTTON_TRANSPORT_WIDE_WIDTH
            + theme::BUTTON_SPEED_WIDTH
            + theme::BUTTON_TRANSPORT_WIDTH
            + (BUTTON_COUNT + 2) as f32 * GAP;
    }
    x
}

/// The widest the readout gets, measured on a template so that what sits right of it never
/// moves with the digits.
pub fn readout_width(ui: &Ui) -> f32 {
    let width = |text: &str, token: &TextToken| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font(token), theme::now().text)
            .size()
            .x
    };
    width("00:00:00:00", &theme::TIMECODE)
        .max(width(labels::TIMECODE_NOT_SET, &theme::LABEL))
        .max(width(labels::TIME_SINCE_OPEN, &theme::LABEL))
}

/// The fullscreen band: the transport on the left, the controls in two rows at the right end,
/// and the timeline in the width between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub meters: Rect,
    pub scopes: Rect,
    pub pin: Rect,
    pub leave: Rect,
    /// `None` in live mode, which has no timeline.
    pub timeline: Option<Rect>,
}

/// METERS and SCOPES share one column; the label decides nothing, so the column never moves.
pub const BAND_TOGGLE_WIDTH: f32 = 92.0;
/// PIN and FULLSCREEN are icons, as wide as they are high.
pub const BAND_ICON_WIDTH: f32 = theme::CONTROL_H;

/// The controls at the right end: two rows of compact buttons, each a full 36 px hit target,
/// centered on the band.
pub fn band_controls(band: Rect) -> (Rect, Rect, Rect, Rect) {
    let h = theme::CONTROL_H;
    let top = band.center().y - h - theme::SPACE_2 / 2.0;
    let bottom = band.center().y + theme::SPACE_2 / 2.0;
    let icon_left = band.right() - theme::SPACE_5 - BAND_ICON_WIDTH;
    let toggle_left = icon_left - theme::SPACE_3 - BAND_TOGGLE_WIDTH;
    let toggle =
        |y: f32| Rect::from_min_size(Pos2::new(toggle_left, y), Vec2::new(BAND_TOGGLE_WIDTH, h));
    let icon = |y: f32| Rect::from_min_size(Pos2::new(icon_left, y), Vec2::new(BAND_ICON_WIDTH, h));
    (toggle(top), toggle(bottom), icon(top), icon(bottom))
}

pub fn band_layout(ui: &Ui, band: Rect, live: bool) -> Band {
    let (meters, scopes, pin, leave) = band_controls(band);
    let left = readout_left(band, live) + readout_width(ui) + GAP;
    let right = meters.left() - GAP;
    let timeline = (!live && right > left).then(|| {
        Rect::from_center_size(
            Pos2::new((left + right) / 2.0, band.center().y),
            Vec2::new(right - left, theme::TIMELINE_BAND_HEIGHT),
        )
    });
    Band {
        meters,
        scopes,
        pin,
        leave,
        timeline,
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let live = cx.vm.session == Session::Live;
    // While a seek waits for mpv, the target shows, so a click never flashes the old frame.
    let t = timeline::shown_transport(ui.ctx(), &cx.vm.transport);
    let pad = theme::SPACE_5;
    let cy = rect.center().y;
    let h = theme::AP_TRANSPORT_H;
    let top = cy - h / 2.0;

    let playing_backward = t.playing && t.speed < 0.0;
    let playing_forward = t.playing && !playing_backward;
    // One button: PLAY when nothing plays forward, FORWARD while it does (J, K, L rule).
    let (forward_label, forward_icon, forward_caption) = if playing_forward {
        (labels::PLAY_FORWARD, Icon::Forward, labels::CAPTION_FORWARD)
    } else {
        (labels::PLAY, Icon::Play, labels::PLAY)
    };
    // A press while paused stops at the first frame (or IN), so the button says so.
    let (pause_label, pause_icon, pause_key) = if t.playing {
        (
            labels::PAUSE,
            Icon::Pause,
            format!("{}, {}", labels::KEY_SPACE, labels::KEY_K),
        )
    } else {
        (labels::STOP, Icon::Stop, String::new())
    };
    let empty = cx.vm.session == Session::Empty;
    // A still has one frame: nothing to play, step or scrub.
    let enabled = !empty && !t.still && ui.is_enabled();
    let small = Size::Transport;
    let step_back_glyph = format!("{}1", labels::MINUS);
    let buttons: [Spec; BUTTON_COUNT] = [
        (
            labels::GO_TO_START,
            Ok(Icon::ToStart),
            labels::CAPTION_START,
            theme::BUTTON_TRANSPORT_WIDTH,
            false,
            labels::KEY_HOME.into(),
            Action::GoToStart,
        ),
        (
            labels::STEP_BACK,
            Err(&step_back_glyph),
            labels::FRAME,
            theme::BUTTON_TRANSPORT_WIDTH,
            false,
            labels::KEY_LEFT.into(),
            Action::StepBack,
        ),
        (
            labels::PLAY_BACKWARD,
            Ok(Icon::Backward),
            labels::CAPTION_BACKWARD,
            theme::BUTTON_TRANSPORT_WIDE_WIDTH,
            playing_backward,
            labels::KEY_J.into(),
            Action::PlayBackward,
        ),
        // One button for the whole play, so the label never changes under the pointer.
        (
            pause_label,
            Ok(pause_icon),
            pause_label,
            theme::BUTTON_TRANSPORT_WIDTH,
            false,
            pause_key,
            Action::Pause,
        ),
        (
            forward_label,
            Ok(forward_icon),
            forward_caption,
            theme::BUTTON_TRANSPORT_WIDE_WIDTH,
            playing_forward,
            labels::KEY_L.into(),
            Action::ShuttleForward,
        ),
        (
            labels::STEP_FORWARD,
            Err("+1"),
            labels::FRAME,
            theme::BUTTON_TRANSPORT_WIDTH,
            false,
            labels::KEY_RIGHT.into(),
            Action::StepForward,
        ),
        (
            labels::GO_TO_END,
            Ok(Icon::ToEnd),
            labels::CAPTION_END,
            theme::BUTTON_TRANSPORT_WIDTH,
            false,
            labels::KEY_END.into(),
            Action::GoToEnd,
        ),
    ];
    let mut x = rect.left() + pad;
    for (label, face, caption, w, selected, key, action) in buttons.into_iter().filter(|_| !live) {
        let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, h));
        let out = at(ui, r, |ui| {
            let button = Button::new(label)
                .size(small)
                .width(w)
                .caption(caption)
                .selected(selected && enabled)
                .enabled(enabled);
            let button = if key.is_empty() {
                button
            } else {
                button.key_hint(&key)
            };
            match face {
                Ok(icon) => button.icon(icon),
                Err(glyph) => button.glyph_text(glyph),
            }
            .show(ui)
        });
        if out.pressed {
            cx.actions.push(action);
        }
        x += w + GAP;
    }
    // SPEED and LOOP sit left of the readout, in the same row as the buttons.
    let speed_rect =
        Rect::from_min_size(Pos2::new(x, top), Vec2::new(theme::BUTTON_SPEED_WIDTH, h));
    let loop_rect = Rect::from_min_size(
        Pos2::new(speed_rect.right() + GAP, top),
        Vec2::new(theme::BUTTON_TRANSPORT_WIDTH, h),
    );
    if !live {
        x = loop_rect.right() + GAP;
    }
    // Keep in step with `readout_left`.
    debug_assert!((x - readout_left(rect, live)).abs() < 0.01);

    // Three rows: caption, timecode, frame line. In live mode the timecode is the time since open.
    let (caption_text, mut caption_color) = caption(&t, live);
    let block_top = cy - READOUT_ROWS.iter().sum::<f32>() / 2.0;
    let rows = [
        block_top,
        block_top + READOUT_ROWS[0],
        block_top + READOUT_ROWS[0] + READOUT_ROWS[1],
    ];
    let row = |ui: &Ui, i: usize, text: &str, token: &TextToken, color: Color32| {
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font(token), color);
        let y = rows[i] + (READOUT_ROWS[i] - galley.size().y) / 2.0;
        ui.painter().galley(Pos2::new(x, y), galley, color);
    };
    let (timecode, timecode_color) = if empty || t.still {
        caption_color = theme::now().text_disabled;
        (labels::NO_TIMECODE, theme::now().text_disabled)
    } else if live {
        (clock(&t.timecode), theme::now().text)
    } else {
        (t.timecode.as_str(), theme::now().text)
    };
    row(ui, 0, caption_text, &theme::LABEL, caption_color);
    row(ui, 1, timecode, &theme::TIMECODE, timecode_color);
    if live {
        return;
    }
    row(
        ui,
        2,
        &frame_line(&t),
        &theme::DATA,
        theme::now().text_muted,
    );
    speed_button(ui, cx, rect, speed_rect, t.speed, t.playing, enabled, empty);
    loop_button(ui, cx, loop_rect, enabled);
}

/// LOOP: selected while the loop is on. With no range it loops the whole file, so it is enabled
/// whenever a file is open.
fn loop_button(ui: &mut Ui, cx: &mut Cx, rect: Rect, enabled: bool) {
    let hint = labels::shortcut(&[labels::KEY_SHIFT, labels::KEY_L]);
    let looping = cx.vm.range.looping();
    let pressed = at(ui, rect, |ui| {
        Button::new(labels::LOOP)
            .size(Size::Transport)
            .width(rect.width())
            .caption(labels::LOOP)
            .icon(Icon::Loop)
            .selected(looping && enabled)
            .enabled(enabled)
            .key_hint(&hint)
            .show(ui)
            .pressed
    });
    if pressed {
        cx.actions.push(Action::ToggleLoop);
    }
}

/// What the speed button keeps between frames.
#[derive(Clone, Copy, Debug, Default)]
struct SpeedState {
    gesture: Option<Gesture>,
    /// Release time of the last click, for the double click.
    last_click: Option<f64>,
}

/// Caption over value, in the DESIGN.md button states. Click for the next preset, hold or drag
/// sideways for the dial, double click for 1x (SPEC 7.7).
#[allow(clippy::too_many_arguments)]
fn speed_button(
    ui: &mut Ui,
    cx: &mut Cx,
    band: Rect,
    rect: Rect,
    speed: f32,
    playing: bool,
    enabled: bool,
    empty: bool,
) {
    let enabled = enabled && ui.is_enabled();
    let id = ui.scope_id().with("speed");
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, labels::SPEED));
    let now = ui.input(|i| i.time);
    let hovered = enabled && response.hovered();
    let mut state: SpeedState = ui.data(|d| d.get_temp(id)).unwrap_or_default();

    if enabled {
        speed_pointer(ui, cx, &mut state, band, hovered, speed, playing, now);
        // A focused button acts on Enter and Space like a click.
        let key = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        if key {
            cx.actions
                .push(Action::SetSpeed(speed_dial::next_preset(speed)));
        }
    } else {
        state = SpeedState::default();
    }
    let dial_open = state.gesture.is_some_and(|g| g.is_dial());
    let held = state.gesture.is_some();
    let look = look(dial_open, enabled, hovered, held);
    paint_speed_button(ui, rect, speed, look, empty);
    if enabled && response.has_focus() {
        focus_ring(ui, rect);
    }
    if hovered {
        ui.ctx().set_cursor_icon(if held {
            CursorIcon::ResizeHorizontal
        } else {
            CursorIcon::PointingHand
        });
    }
    if let Some(g) = state.gesture.filter(|g| g.is_dial()) {
        let area = dial_rect(band);
        speed_dial::show(
            ui.ctx(),
            id.with("dial"),
            area,
            g.value(speed_dial::ruler_width(area)),
        );
    } else {
        response.on_hover_text(labels::HELP_SPEED);
    }
    ui.data_mut(|d| d.insert_temp(id, state));
}

/// The dial covers the transport band, never the timeline above it. The buttons under it have
/// no use during the gesture.
fn dial_rect(band: Rect) -> Rect {
    band.shrink2(Vec2::new(theme::SPACE_5, theme::SPACE_2))
}

#[allow(clippy::too_many_arguments)]
fn speed_pointer(
    ui: &Ui,
    cx: &mut Cx,
    state: &mut SpeedState,
    band: Rect,
    hovered: bool,
    speed: f32,
    playing: bool,
    now: f64,
) {
    let double_click = ui.ctx().options(|o| o.input_options.max_double_click_delay);
    let (pressed, released, down, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(PointerButton::Primary),
            i.pointer.button_released(PointerButton::Primary),
            i.pointer.button_down(PointerButton::Primary),
            i.pointer.latest_pos(),
        )
    });
    if pressed
        && hovered
        && let Some(origin) = pos
    {
        let second = state
            .last_click
            .take()
            .is_some_and(|at| now - at <= double_click);
        if second {
            cx.actions.push(Action::SetSpeed(1.0));
        }
        state.gesture = Some(Gesture::press(origin, now, speed, second));
    }
    let Some(mut gesture) = state.gesture else {
        return;
    };
    gesture.update(pos, now);
    if released || !down {
        let width = speed_dial::ruler_width(dial_rect(band));
        match gesture.release(width) {
            Release::Click => {
                cx.actions
                    .push(Action::SetSpeed(speed_dial::next_preset(speed)));
                state.last_click = Some(now);
            }
            // Zero holds the frame. SetSpeed ignores 0, and PAUSE on a paused player would play.
            Release::Commit(0.0) => {
                if playing {
                    cx.actions.push(Action::Pause);
                }
            }
            Release::Commit(value) => cx.actions.push(Action::SetSpeed(value)),
            Release::Nothing => {}
        }
        state.gesture = None;
    } else {
        // A hold opens the dial with no pointer event, so ask for the frame.
        if let Some(left) = gesture.hold_left(now) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        state.gesture = Some(gesture);
    }
}

fn paint_speed_button(ui: &Ui, rect: Rect, speed: f32, look: Look, empty: bool) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, look.fill);
    crate::widgets::border(painter, rect, radius, look.border);
    let caption_color = if look.text == theme::now().text {
        theme::now().text_muted
    } else {
        look.text
    };
    let caption =
        painter.layout_no_wrap(labels::SPEED.to_owned(), font(&theme::LABEL), caption_color);
    // No file, no speed: 1x would be a reading that is not true.
    // The visible text is centered: the sign slot of `speed_text` would push the digits right.
    let value_text = if empty {
        labels::NO_VALUE.to_owned()
    } else {
        speed_text(speed).trim_start().to_owned()
    };
    let value = painter.layout_no_wrap(value_text, font(&theme::READOUT), look.text);
    let gap = 2.0;
    let total = caption.size().y + gap + value.size().y;
    let y = rect.center().y - total / 2.0;
    let caption_pos = Pos2::new(rect.center().x - caption.size().x / 2.0, y);
    let value_pos = Pos2::new(
        rect.center().x - value.size().x / 2.0,
        y + caption.size().y + gap,
    );
    painter.galley(caption_pos, caption, caption_color);
    painter.galley(value_pos, value, look.text);
}
