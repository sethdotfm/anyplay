//! The transport band of SPEC 4.3, 4.4 and 7.7: buttons, timecode readout and speed readout.

use crate::action::Action;
use crate::caution;
use crate::labels;
use crate::model::{Session, Transport};
use crate::shell::{Cx, SpeedDrag};
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Icon, Look, Size, look};
use crate::widgets::{at, focus_ring, font};
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Key, Order, PointerButton, Pos2, Rect,
    Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};

const BUTTON_COUNT: usize = 6;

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

/// Gap between buttons. The six buttons, the readout and SPEED fit 800 px with no shrink rule.
const GAP: f32 = theme::SPACE_4;
/// Gap from the last button to the readout block.
const READOUT_GAP: f32 = theme::SPACE_6;
/// Readout rows: caption, timecode, frame line.
const READOUT_ROWS: [f32; 3] = [14.0, 30.0, 16.0];

pub const MIN_SPEED: f32 = 0.25;
pub const MAX_SPEED: f32 = 4.0;
pub const SPEED_STEP: f32 = 0.25;
/// Pixels of horizontal travel for one speed step.
pub const DRAG_STEP_PX: f32 = 12.0;
/// Less travel than this, from press to release, is a click.
pub const DRAG_THRESHOLD_PX: f32 = 4.0;
pub const MENU_SPEEDS: [f32; 6] = [0.25, 0.5, 1.0, 1.5, 2.0, 4.0];

/// One fixed format so the box never changes: the sign column is a space when positive, which
/// is as wide as the minus sign in Mono.
pub fn speed_text(speed: f32) -> String {
    let sign = if speed < 0.0 { labels::MINUS } else { " " };
    format!("{sign}{:.2}{}", speed.abs(), labels::TIMES)
}

/// The speed for a drag of `dx` px from a press at `from`. The sign of `from` stays: right is faster.
pub fn drag_speed(from: f32, dx: f32) -> f32 {
    let steps = (dx / DRAG_STEP_PX).trunc();
    let magnitude = (snap(from.abs()) + steps * SPEED_STEP).clamp(MIN_SPEED, MAX_SPEED);
    if from < 0.0 { -magnitude } else { magnitude }
}

/// Onto the 0.25x grid and into range, so that J at 8x starts a drag from 4x.
fn snap(magnitude: f32) -> f32 {
    ((magnitude / SPEED_STEP).round() * SPEED_STEP).clamp(MIN_SPEED, MAX_SPEED)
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
        (labels::STILL, theme::TEXT_DISABLED)
    } else if live {
        (labels::TIME_SINCE_OPEN, theme::TEXT_MUTED)
    } else if t.timecode_not_set {
        let color = caution::color(labels::TIMECODE_NOT_SET).unwrap_or(theme::TEXT_MUTED);
        (labels::TIMECODE_NOT_SET, color)
    } else if t.drop_frame {
        (labels::TIMECODE_DF, theme::TEXT_MUTED)
    } else {
        (labels::TIMECODE, theme::TEXT_MUTED)
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let live = cx.vm.session == Session::Live;
    let t = cx.vm.transport.clone();
    let pad = theme::SPACE_5;
    let cy = rect.center().y;
    let h = theme::AP_TRANSPORT_H;
    let top = cy - h / 2.0;
    let right = rect.right() - pad;
    let speed_rect = Rect::from_min_size(
        Pos2::new(right - theme::BUTTON_SPEED_WIDTH, top),
        Vec2::new(theme::BUTTON_SPEED_WIDTH, h),
    );

    let playing_backward = t.playing && t.speed < 0.0;
    let empty = cx.vm.session == Session::Empty;
    // A still has one frame: nothing to play, step or scrub.
    let enabled = !empty && !t.still && ui.is_enabled();
    let small = Size::Transport;
    let space = labels::KEY_SPACE;
    // Play and stop share one toggle: Space and K stop, L and Space play. L keeps its key; the
    // forward shuttle has no button.
    let (toggle_label, toggle_icon, toggle_caption, toggle_action) = if t.playing {
        (labels::STOP, Icon::Stop, labels::STOP, Action::Stop)
    } else {
        (labels::PLAY, Icon::Play, labels::PLAY, Action::Play)
    };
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
        (
            toggle_label,
            Ok(toggle_icon),
            toggle_caption,
            theme::BUTTON_TRANSPORT_PLAY_WIDTH,
            t.playing && !playing_backward,
            format!(
                "{space}, {}",
                if t.playing {
                    labels::KEY_K
                } else {
                    labels::KEY_L
                }
            ),
            toggle_action,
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
                .enabled(enabled)
                .key_hint(&key);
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
    if !live {
        x = x - GAP + READOUT_GAP;
    }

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
        caption_color = theme::TEXT_DISABLED;
        (labels::NO_TIMECODE, theme::TEXT_DISABLED)
    } else if live {
        (clock(&t.timecode), theme::TEXT)
    } else {
        (t.timecode.as_str(), theme::TEXT)
    };
    row(ui, 0, caption_text, &theme::LABEL, caption_color);
    row(ui, 1, timecode, &theme::TIMECODE, timecode_color);
    if live {
        return;
    }
    row(ui, 2, &frame_line(&t), &theme::DATA, theme::TEXT_MUTED);
    speed_button(ui, cx, speed_rect, t.speed, enabled, empty);
}

/// Caption over value, in the DESIGN.md button states. Drag to change, click for the menu,
/// double click for 1x (SPEC 7.7).
fn speed_button(ui: &mut Ui, cx: &mut Cx, rect: Rect, speed: f32, enabled: bool, empty: bool) {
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
    let double_click = ui.ctx().options(|o| o.input_options.max_double_click_delay);
    let hovered = enabled && response.hovered();

    if enabled {
        speed_pointer(ui, cx, hovered, speed, now, double_click);
        let key = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        if key {
            cx.view.speed_menu = !cx.view.speed_menu;
        }
    } else {
        cx.view.speed_drag = None;
        cx.view.speed_click = None;
        cx.view.speed_menu = false;
    }
    // egui reports the first click of a double click on its own, so the menu waits out the window.
    if let Some(at) = cx.view.speed_click {
        let left = at + double_click - now;
        if left < 0.0 {
            cx.view.speed_click = None;
            cx.view.speed_menu = true;
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    let held = cx.view.speed_drag.is_some();
    let look = look(cx.view.speed_menu, enabled, hovered, held);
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
    response.on_hover_text(labels::HELP_SPEED);
    if cx.view.speed_menu {
        speed_menu(ui, cx, rect, speed);
    }
}

fn speed_pointer(ui: &Ui, cx: &mut Cx, hovered: bool, speed: f32, now: f64, double_click: f64) {
    let (pressed, released, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(PointerButton::Primary),
            i.pointer.button_released(PointerButton::Primary),
            i.pointer.latest_pos(),
        )
    });
    if pressed
        && hovered
        && let Some(origin) = pos
    {
        let second = cx
            .view
            .speed_click
            .take()
            .is_some_and(|at| now - at <= double_click);
        let consumed = second || cx.view.speed_menu;
        cx.view.speed_menu = false;
        if second {
            cx.actions.push(Action::SetSpeed(1.0));
        }
        cx.view.speed_drag = Some(SpeedDrag {
            origin,
            from: speed,
            dragging: false,
            sent: if second { 1.0 } else { speed },
            consumed,
        });
    }
    let Some(mut drag) = cx.view.speed_drag else {
        return;
    };
    if let Some(p) = pos {
        let delta = p - drag.origin;
        if !drag.dragging && !drag.consumed && delta.length() >= DRAG_THRESHOLD_PX {
            drag.dragging = true;
        }
        if drag.dragging {
            let new = drag_speed(drag.from, delta.x);
            if new != drag.sent {
                cx.actions.push(Action::SetSpeed(new));
                drag.sent = new;
            }
        }
    }
    if released {
        if !drag.dragging && !drag.consumed {
            cx.view.speed_click = Some(now);
        }
        cx.view.speed_drag = None;
    } else {
        cx.view.speed_drag = Some(drag);
    }
}

fn paint_speed_button(ui: &Ui, rect: Rect, speed: f32, look: Look, empty: bool) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, look.fill);
    crate::widgets::border(painter, rect, radius, look.border);
    let caption_color = if look.text == theme::TEXT {
        theme::TEXT_MUTED
    } else {
        look.text
    };
    let caption =
        painter.layout_no_wrap(labels::SPEED.to_owned(), font(&theme::LABEL), caption_color);
    // No file, no speed: 1x would be a reading that is not true.
    let value_text = if empty {
        labels::NO_VALUE.to_owned()
    } else {
        speed_text(speed)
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

/// A menu row in Mono: the proportional button font cut "0.25×" in a 64 px row.
fn speed_row(ui: &mut Ui, value: f32, width: f32, selected: bool) -> bool {
    let text = speed_text(value);
    let text = text.trim_start();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, theme::SPEED_MENU_ROW_H), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let hovered = response.hovered();
    let pressed = hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    let look = look(
        selected,
        true,
        hovered,
        response.is_pointer_button_down_on(),
    );
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, look.fill);
    crate::widgets::border(painter, rect, radius, look.border);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font(&theme::SPEED_MENU_TEXT),
        look.text,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    pressed
}

/// The speeds of the menu, above the button: the band is at the bottom of the window.
fn speed_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect, speed: f32) {
    let mut menu_rect = None;
    Area::new(ui.scope_id().with("speed_menu"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.right(), anchor.top() - theme::SPACE_2))
        .pivot(Align2::RIGHT_BOTTOM)
        .show(ui.ctx(), |ui| {
            let inner = Frame::new()
                .fill(theme::SURFACE_RAISED)
                .stroke(Stroke::new(theme::STROKE, theme::EDGE_SOFT))
                .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL as u8))
                .inner_margin(theme::MENU_PAD as i8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(theme::SPACE_4);
                    // The frame adds the border outside the margin; the total is the button width.
                    let row_w = theme::BUTTON_SPEED_WIDTH - 2.0 * (theme::MENU_PAD + 1.0);
                    for value in MENU_SPEEDS {
                        if speed_row(ui, value, row_w, value == speed) {
                            cx.actions.push(Action::SetSpeed(value));
                            cx.view.speed_menu = false;
                        }
                    }
                });
            menu_rect = Some(inner.response.rect);
        });
    let (pressed, pos, escape) = ui.input(|i| {
        (
            i.pointer.button_pressed(PointerButton::Primary),
            i.pointer.interact_pos(),
            i.key_pressed(Key::Escape),
        )
    });
    if escape {
        cx.view.speed_menu = false;
    }
    if let (Some(menu), Some(pos)) = (menu_rect, pos)
        && pressed
        && !menu.contains(pos)
        && !anchor.contains(pos)
    {
        cx.view.speed_menu = false;
    }
}
