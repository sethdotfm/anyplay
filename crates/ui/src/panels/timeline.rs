//! The timeline of SPEC 7.7: track, played part, playhead and fault marks.

use crate::action::Action;
use crate::model::{Level, Session};
use crate::panels::live_bar;
use crate::shell::{Cx, Scrub};
use crate::theme;
use crate::widgets::font;
use egui::{CornerRadius, Pos2, Rect, Sense, Ui, Vec2};

const PLAYHEAD_WIDTH: f32 = 3.0;
const PLAYHEAD_OVERHANG: f32 = 4.0;
const MARK_WIDTH: f32 = 3.0;
const MARK_HEIGHT: f32 = 8.0;
/// Labels under the track: both ends and five more, as the mock has.
pub const TICK_COUNT: usize = 7;
const TICK_BOTTOM_PAD: f32 = 3.0;

/// The 40 px track inside the 56 px band.
pub fn track_rect(band: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(band.left() + theme::S3, band.top() + theme::S2),
        Pos2::new(
            band.right() - theme::S3,
            band.top() + theme::S2 + theme::TIMELINE_HEIGHT,
        ),
    )
}

/// The tick labels for a duration in seconds: `TICK_COUNT` evenly spaced times from 0 to the
/// duration, as `MM:SS`, or `H:MM:SS` for a file of an hour or more. Empty with no duration.
pub fn tick_labels(duration: f64) -> Vec<String> {
    if duration.is_nan() || duration <= 0.0 || duration.is_infinite() {
        return Vec::new();
    }
    let hours = duration >= 3600.0;
    (0..TICK_COUNT)
        .map(|i| {
            let t = (duration * i as f64 / (TICK_COUNT - 1) as f64).round() as u64;
            let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
            if hours {
                format!("{h}:{m:02}:{s:02}")
            } else {
                format!("{:02}:{s:02}", t / 60)
            }
        })
        .collect()
}

/// Labels spread over the track like the mock: first at the left edge, last at the right edge,
/// equal gaps between them, inside the track's side padding.
fn paint_ticks(ui: &Ui, track: Rect, duration: f64) {
    let labels = tick_labels(duration);
    if labels.is_empty() {
        return;
    }
    let galleys: Vec<_> = labels
        .into_iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap(l, font(&theme::METER_SCALE), theme::TEXT_SECONDARY)
        })
        .collect();
    let inner = track.shrink2(Vec2::new(theme::S2, 0.0));
    let total: f32 = galleys.iter().map(|g| g.size().x).sum();
    let gap = (inner.width() - total) / (galleys.len() - 1) as f32;
    if gap < theme::S1 {
        return;
    }
    let mut x = inner.left();
    for g in galleys {
        let y = track.bottom() - TICK_BOTTOM_PAD - g.size().y;
        let w = g.size().x;
        ui.painter()
            .galley(Pos2::new(x, y), g, theme::TEXT_SECONDARY);
        x += w + gap;
    }
}

pub fn x_at(track: Rect, seconds: f64, duration: f64) -> f32 {
    if duration <= 0.0 {
        return track.left();
    }
    track.left() + (seconds / duration).clamp(0.0, 1.0) as f32 * track.width()
}

fn seconds_at(track: Rect, x: f32, duration: f64) -> f64 {
    let fraction = ((x - track.left()) / track.width()).clamp(0.0, 1.0);
    f64::from(fraction) * duration
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    // In live mode the band holds the input bar instead.
    if cx.vm.session == Session::Live {
        live_bar::show(ui, cx, rect);
        return;
    }
    let track = track_rect(rect);
    let duration = cx.vm.transport.duration;
    let radius = CornerRadius::same(theme::RADIUS_MD as u8);
    let painter = ui.painter().clone();
    painter.rect_filled(track, radius, theme::CONTROL);

    let playhead_x = x_at(track, cx.vm.transport.position, duration);
    let played = Rect::from_min_max(track.min, Pos2::new(playhead_x, track.bottom()));
    if played.width() > 0.0 {
        let left_only = CornerRadius {
            ne: 0,
            se: 0,
            ..radius
        };
        painter.rect_filled(
            played,
            if played.width() >= track.width() {
                radius
            } else {
                left_only
            },
            theme::CONTROL_HOVER,
        );
    }

    paint_ticks(ui, track, duration);

    for mark in &cx.vm.marks {
        let x = x_at(track, mark.seconds, duration);
        let color = match mark.level {
            Level::Caution => theme::CAUTION_AMBER,
            Level::Warning => theme::WARNING_RED,
        };
        let r = Rect::from_min_size(
            Pos2::new(x - MARK_WIDTH / 2.0, track.top()),
            Vec2::new(MARK_WIDTH, MARK_HEIGHT),
        );
        painter.rect_filled(r, 0.0, color);
    }

    let head = Rect::from_min_max(
        Pos2::new(
            playhead_x - PLAYHEAD_WIDTH / 2.0,
            track.top() - PLAYHEAD_OVERHANG,
        ),
        Pos2::new(
            playhead_x + PLAYHEAD_WIDTH / 2.0,
            track.bottom() + PLAYHEAD_OVERHANG,
        ),
    );
    painter.rect_filled(head, 0.0, theme::TEXT_PRIMARY);

    if duration > 0.0 && ui.is_enabled() {
        interact(ui, cx, track, duration);
    }
}

/// A press seeks at once. Moves while the button is held scrub, and the lift seeks to where it ended.
fn interact(ui: &mut Ui, cx: &mut Cx, track: Rect, duration: f64) {
    let response = ui.interact(
        track,
        ui.scope_id().with("timeline"),
        Sense::click_and_drag(),
    );
    let (pressed, down, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Primary),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
        )
    });
    if pressed && response.hovered() {
        if let Some(pos) = pos {
            let t = seconds_at(track, pos.x, duration);
            cx.actions.push(Action::SeekTo(t));
            cx.view.scrub = Some(Scrub {
                last: t,
                moved: false,
            });
        }
        return;
    }
    let Some(mut scrub) = cx.view.scrub else {
        return;
    };
    if down {
        if let Some(pos) = pos {
            let t = seconds_at(track, pos.x, duration);
            if t != scrub.last {
                cx.actions.push(Action::Scrub(t));
                scrub = Scrub {
                    last: t,
                    moved: true,
                };
            }
        }
        cx.view.scrub = Some(scrub);
    } else {
        if scrub.moved {
            cx.actions.push(Action::SeekTo(scrub.last));
        }
        cx.view.scrub = None;
    }
}
