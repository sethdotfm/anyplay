//! The transport band of SPEC 4.3, 4.4 and 7.7: buttons, timecode readout and speed readout.

use crate::action::Action;
use crate::labels;
use crate::model::{Session, Transport};
use crate::shell::Cx;
use crate::theme::{self, TextToken};
use crate::widgets::button::{Button, Icon, Size};
use crate::widgets::{at, font};
use egui::{Pos2, Rect, Ui, Vec2};

/// Seven buttons at the DESIGN.md sizes need 592 px with 8 px gaps. The left column is 776 px
/// wide inside its padding at the smallest window, so the gaps shrink to 4 px when the readout needs the room.
const BUTTON_COUNT: usize = 7;

pub fn speed_text(speed: f32) -> String {
    let magnitude = speed.abs();
    let number = if magnitude.fract() == 0.0 {
        format!("{magnitude:.0}")
    } else {
        format!("{magnitude:.1}")
    };
    let sign = if speed < 0.0 { labels::MINUS } else { "" };
    format!("{sign}{number}{}", labels::TIMES)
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
        .layout_no_wrap(text.to_owned(), font(token), theme::TEXT_PRIMARY)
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
    let pad = theme::S3;
    let cy = rect.center().y;
    let h = theme::BUTTON_TRANSPORT_HEIGHT;
    let top = cy - h / 2.0;

    let buttons_width = 6.0 * theme::BUTTON_TRANSPORT_WIDTH + theme::BUTTON_TRANSPORT_PLAY_WIDTH;
    let avail = rect.width() - 2.0 * pad;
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
    let readout_w = timecode_w.max(detail_w);
    let roomy =
        buttons_width + (BUTTON_COUNT - 1) as f32 * theme::S2 + theme::S4 + readout_w <= avail;
    let (gap, gap_between) = if roomy {
        (theme::S2, theme::S4)
    } else {
        (theme::S1, theme::S3)
    };

    let playing_forward = t.playing && t.speed > 0.0;
    let playing_backward = t.playing && t.speed < 0.0;
    let enabled = !live;
    let transport = Size::Transport;
    // (label, icon, size, selected, key hint, action)
    let buttons: [(&str, Icon, Size, bool, String, Action); BUTTON_COUNT] = [
        (
            labels::GO_TO_START,
            Icon::ToStart,
            transport,
            false,
            labels::KEY_HOME.into(),
            Action::GoToStart,
        ),
        (
            labels::PLAY_BACKWARD,
            Icon::Backward,
            transport,
            playing_backward,
            labels::KEY_J.into(),
            Action::PlayBackward,
        ),
        (
            labels::STEP_BACK,
            Icon::StepBack,
            transport,
            false,
            labels::KEY_LEFT.into(),
            Action::StepBack,
        ),
        (
            labels::STOP,
            Icon::Stop,
            transport,
            !t.playing,
            format!("{}, {}", labels::KEY_SPACE, labels::KEY_K),
            Action::Stop,
        ),
        (
            labels::PLAY,
            Icon::Play,
            Size::TransportPlay,
            playing_forward,
            format!("{}, {}", labels::KEY_SPACE, labels::KEY_L),
            Action::Play,
        ),
        (
            labels::STEP_FORWARD,
            Icon::StepForward,
            transport,
            false,
            labels::KEY_RIGHT.into(),
            Action::StepForward,
        ),
        (
            labels::GO_TO_END,
            Icon::ToEnd,
            transport,
            false,
            labels::KEY_END.into(),
            Action::GoToEnd,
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

    // Readout: timecode over one detail line. In live mode the timecode is the time since open.
    let big = draw(
        ui,
        Pos2::new(x, cy - 26.0),
        &t.timecode,
        &theme::TIMECODE,
        theme::TEXT_PRIMARY,
    );
    if live {
        return;
    }
    let right = rect.right() - pad;
    let speed = speed_text(t.speed);
    let speed_w = width(ui, &speed, &theme::READOUT).max(width(ui, labels::SPEED, &theme::LABEL));
    let detail_pos = Pos2::new(x, big.bottom() + 2.0);
    let room_for_speed_block = x + readout_w + gap_between + speed_w <= right;
    if room_for_speed_block {
        draw(ui, detail_pos, &detail, &theme::DATA, theme::TEXT_SECONDARY);
        let sx = right - speed_w;
        draw(
            ui,
            Pos2::new(sx, cy - 24.0),
            labels::SPEED,
            &theme::LABEL,
            theme::TEXT_SECONDARY,
        );
        draw(
            ui,
            Pos2::new(sx, cy - 6.0),
            &speed,
            &theme::READOUT,
            theme::TEXT_PRIMARY,
        );
    } else {
        // Not enough room for a separate block: speed joins the detail line, and FRAME gives way if it must.
        let mut line = detail_line(&t, true);
        let join = |line: &str| {
            if line.is_empty() {
                speed.clone()
            } else {
                format!("{line}{}{speed}", labels::SEPARATOR)
            }
        };
        if x + width(ui, &join(&line), &theme::DATA) > right {
            line = detail_line(&t, false);
        }
        draw(
            ui,
            detail_pos,
            &join(&line),
            &theme::DATA,
            theme::TEXT_SECONDARY,
        );
    }
}
