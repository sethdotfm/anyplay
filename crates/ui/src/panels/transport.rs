//! The transport band of SPEC 4.3, 4.4 and 7.7: buttons, timecode readout and speed readout.

use crate::action::Action;
use crate::labels;
use crate::model::{Session, Transport};
use crate::shell::{Cx, SpeedDrag};
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Icon, Look, Size, look};
use crate::widgets::{at, focus_ring, font};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, Frame, Key, Order, PointerButton, Pos2, Rect, Role,
    Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

const BUTTON_COUNT: usize = 6;

/// (gap between buttons, gap on each side of the readout). The left column is 776 px wide inside
/// its padding at the smallest window, so the gaps shrink until the timecode fits.
const GAPS: [(f32, f32); 3] = [
    (theme::SPACE_4, theme::SPACE_6),
    (theme::SPACE_2, theme::SPACE_4),
    (theme::SPACE_2, theme::SPACE_2),
];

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

fn rate_text(rate: f64) -> String {
    let text = format!("{rate:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Frame number, frame rate and DF in one line. `caption` adds the word FRAME.
fn detail_line(t: &Transport, caption: bool) -> String {
    let mut parts = Vec::new();
    if let Some(n) = t.frame_number {
        let mark = if t.frame_approximate { "~" } else { "" };
        parts.push(if caption {
            format!("{} {mark}{n}", labels::FRAME)
        } else {
            format!("{mark}{n}")
        });
    }
    if let Some(rate) = t.frame_rate {
        parts.push(format!("{} {}", rate_text(rate), labels::FPS));
    }
    if t.drop_frame {
        parts.push(labels::DF.to_owned());
    }
    parts.join(labels::SEPARATOR)
}

fn width(ui: &Ui, text: &str, token: &TextToken) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font(token), theme::TEXT)
        .size()
        .x
}

fn draw(ui: &Ui, pos: Pos2, text: &str, token: &TextToken, color: egui::Color32) -> Rect {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(token), color);
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let live = cx.vm.session == Session::Live;
    let t = cx.vm.transport.clone();
    let pad = theme::SPACE_5;
    let cy = rect.center().y;
    let h = theme::AP_TRANSPORT_H;
    let top = cy - h / 2.0;

    let timecode_w = width(
        ui,
        if t.timecode.is_empty() {
            "00:00:00:00"
        } else {
            &t.timecode
        },
        &theme::TIMECODE,
    );
    let detail = if live {
        String::new()
    } else {
        detail_line(&t, true)
    };
    let detail_w = width(ui, &detail, &theme::DATA);
    let buttons_w = theme::BUTTON_TRANSPORT_WIDTH * (BUTTON_COUNT - 1) as f32
        + theme::BUTTON_TRANSPORT_PLAY_WIDTH;
    let right = rect.right() - pad;
    let speed_rect = Rect::from_min_size(
        Pos2::new(right - theme::BUTTON_SPEED_WIDTH, top),
        Vec2::new(theme::BUTTON_SPEED_WIDTH, h),
    );
    // Live has no speed button, so the timecode gets the room.
    let readout_right = if live { right } else { speed_rect.left() };
    let fits = |(gap, side): (f32, f32)| {
        let x = rect.left() + pad + buttons_w + gap * (BUTTON_COUNT - 1) as f32 + side;
        x + timecode_w + side <= readout_right
    };
    let (gap, gap_between) = GAPS
        .into_iter()
        .find(|g| fits(*g))
        .unwrap_or(GAPS[GAPS.len() - 1]);

    let playing_backward = t.playing && t.speed < 0.0;
    let shuttling_forward = t.playing && t.speed > 1.0;
    let enabled = !live;
    let small = Size::Transport;
    let space = labels::KEY_SPACE;
    // The mock's six buttons. Play and stop share one toggle: Space and K stop, L and Space play.
    // (label, icon, size, selected, key hint, action)
    let (toggle_label, toggle_icon, toggle_action) = if t.playing {
        (labels::STOP, Icon::Pause, Action::Stop)
    } else {
        (labels::PLAY, Icon::Play, Action::Play)
    };
    let buttons: [(&str, Icon, Size, bool, String, Action); BUTTON_COUNT] = [
        (
            labels::GO_TO_START,
            Icon::ToStart,
            small,
            false,
            labels::KEY_HOME.into(),
            Action::GoToStart,
        ),
        (
            labels::STEP_BACK,
            Icon::StepBack,
            small,
            false,
            labels::KEY_LEFT.into(),
            Action::StepBack,
        ),
        (
            labels::PLAY_BACKWARD,
            Icon::Backward,
            small,
            playing_backward,
            labels::KEY_J.into(),
            Action::PlayBackward,
        ),
        (
            toggle_label,
            toggle_icon,
            Size::TransportPlay,
            t.playing && !playing_backward && !shuttling_forward,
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
            labels::PLAY_FORWARD,
            Icon::Forward,
            small,
            shuttling_forward,
            labels::KEY_L.into(),
            Action::ShuttleForward,
        ),
        (
            labels::STEP_FORWARD,
            Icon::StepForward,
            small,
            false,
            labels::KEY_RIGHT.into(),
            Action::StepForward,
        ),
    ];
    let mut x = rect.left() + pad;
    for (label, icon, size, selected, key, action) in buttons {
        let w = if size == Size::TransportPlay {
            theme::BUTTON_TRANSPORT_PLAY_WIDTH
        } else {
            theme::BUTTON_TRANSPORT_WIDTH
        };
        let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, h));
        let out = at(ui, r, |ui| {
            Button::new(label)
                .size(size)
                .icon(icon)
                .selected(selected && enabled)
                .enabled(enabled)
                .key_hint(&key)
                .show(ui)
        });
        if out.pressed {
            cx.actions.push(action);
        }
        x += w + gap;
    }
    x = x - gap + gap_between;

    // Readout: timecode over one detail line, 56 px together. In live mode the timecode is the time since open.
    let top_y = cy - 28.0;
    let big = draw(
        ui,
        Pos2::new(x, top_y),
        &t.timecode,
        &theme::TIMECODE,
        theme::TEXT,
    );
    if live {
        return;
    }
    let detail_pos = Pos2::new(x, big.bottom() + 2.0);
    // FRAME gives way when the line does not fit.
    let line = if x + detail_w + gap_between <= readout_right {
        detail
    } else {
        detail_line(&t, false)
    };
    draw(ui, detail_pos, &line, &theme::DATA, theme::TEXT_MUTED);
    speed_button(ui, cx, speed_rect, t.speed, enabled);
}

/// Caption over value, in the DESIGN.md button states. Drag to change, click for the menu,
/// double click for 1x (SPEC 7.7).
fn speed_button(ui: &mut Ui, cx: &mut Cx, rect: Rect, speed: f32, enabled: bool) {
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
    paint_speed_button(ui, rect, speed, look);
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

fn paint_speed_button(ui: &Ui, rect: Rect, speed: f32, look: Look) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, look.fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, look.border),
        StrokeKind::Inside,
    );
    let caption_color = if look.text == theme::TEXT {
        theme::TEXT_MUTED
    } else {
        look.text
    };
    let caption =
        painter.layout_no_wrap(labels::SPEED.to_owned(), font(&theme::LABEL), caption_color);
    let value_text = speed_text(speed);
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
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, look.border),
        StrokeKind::Inside,
    );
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
                .stroke(Stroke::new(1.0, theme::EDGE_SOFT))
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
