//! The speed control: a click cycles the presets, a hold or a sideways drag opens a dial.
//! The dial is a shuttle: 0 in the middle, backward to the left, forward to the right.
//!
//! The model is pure (no egui input), so the gesture rules have fast tests. The panel feeds it
//! the pointer and draws it.

use crate::{labels, theme, widgets::font};
use egui::{Align2, Area, Context, CornerRadius, Id, Order, Pos2, Rect, Sense, Stroke};

pub const MIN_SPEED: f32 = 0.25;
pub const MAX_SPEED: f32 = 4.0;
/// A press that lasts this long, in seconds, opens the dial.
pub const HOLD_SECS: f64 = 0.26;
/// Sideways travel that opens the dial, in pixels.
pub const MOVE_PX: f32 = 8.0;
/// The click presets in rising order. The click goes to the next one above the speed.
pub const PRESETS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 4.0];
/// Long ticks and their labels, and short ticks, in speed.
pub const LONG_TICK: f32 = 0.5;
pub const SHORT_TICK: f32 = 0.05;
const QUARTER: f32 = 0.25;
/// A value this close to a quarter step snaps to it. The small extra makes the limit inclusive
/// in f32.
const SNAP: f32 = 0.03 + 1e-4;

/// The next preset above `speed`, with the sign of `speed`. Above the last preset it wraps to
/// the first.
pub fn next_preset(speed: f32) -> f32 {
    let magnitude = speed.abs();
    let next = PRESETS
        .iter()
        .copied()
        .find(|p| *p > magnitude + 1e-3)
        .unwrap_or(PRESETS[0]);
    if speed < 0.0 { -next } else { next }
}

/// Onto the quarter steps when within 0.03 of one, otherwise to 0.01. In range.
pub fn snap(magnitude: f32) -> f32 {
    let quarter = (magnitude / QUARTER).round() * QUARTER;
    let value = if (magnitude - quarter).abs() <= SNAP {
        quarter
    } else {
        (magnitude * 100.0).round() / 100.0
    };
    value.clamp(MIN_SPEED, MAX_SPEED)
}

/// The signed speed of a dial that started at `from` and moved `dx` px. A move of `width` px
/// sweeps the whole ruler, -4x to 4x. Within the snap of 0 it is 0 (a hold); between that and
/// 0.25x it rises to 0.25x, the slowest play, so the sign always picks the direction.
pub fn dial_value(from: f32, dx: f32, width: f32) -> f32 {
    let sweep = if width > 0.0 { dx / width } else { 0.0 };
    let raw = (from + sweep * 2.0 * MAX_SPEED).clamp(-MAX_SPEED, MAX_SPEED);
    if raw.abs() <= SNAP {
        0.0
    } else {
        snap(raw.abs()).copysign(raw)
    }
}

/// What a release means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Release {
    /// Cycle to the next preset.
    Click,
    /// The dial closes on this speed. 0 means hold the frame.
    Commit(f32),
    /// The press did its work at the press (a double click) or closed something.
    Nothing,
}

/// One press on the control, from the press to the release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    origin: Pos2,
    since: f64,
    /// Signed speed at the press.
    pub from: f32,
    dx: f32,
    dial: bool,
    /// The press is already handled, so it never opens a dial and its release does nothing.
    consumed: bool,
}

impl Gesture {
    pub fn press(origin: Pos2, now: f64, from: f32, consumed: bool) -> Self {
        Self {
            origin,
            since: now,
            from,
            dx: 0.0,
            dial: false,
            consumed,
        }
    }

    /// Call each frame while the button is down. A hold or a sideways move opens the dial.
    pub fn update(&mut self, pos: Option<Pos2>, now: f64) {
        if let Some(p) = pos {
            self.dx = p.x - self.origin.x;
        }
        if !self.dial
            && !self.consumed
            && (now - self.since >= HOLD_SECS || self.dx.abs() >= MOVE_PX)
        {
            self.dial = true;
        }
    }

    pub fn is_dial(&self) -> bool {
        self.dial
    }

    /// Seconds until a hold opens the dial, while it has not.
    pub fn hold_left(&self, now: f64) -> Option<f64> {
        (!self.dial && !self.consumed).then(|| (self.since + HOLD_SECS - now).max(0.0))
    }

    /// The speed under the pointer, for a dial `width` px wide.
    pub fn value(&self, width: f32) -> f32 {
        dial_value(self.from, self.dx, width)
    }

    pub fn release(self, width: f32) -> Release {
        if self.consumed {
            Release::Nothing
        } else if self.dial {
            let value = self.value(width);
            if value == self.from {
                Release::Nothing
            } else {
                Release::Commit(value)
            }
        } else {
            Release::Click
        }
    }
}

/// The width in px of the whole ruler, -4x to 4x, for a dial in `rect`.
pub fn ruler_width(rect: Rect) -> f32 {
    rect.width() - 2.0 * theme::SPEED_DIAL_INSET
}

/// The label of a long tick: "1" and "1.5", with no trailing zero, and the minus sign for
/// backward.
fn tick_label(speed: f32) -> String {
    let sign = if speed < 0.0 { labels::MINUS } else { "" };
    format!("{sign}{}", speed.abs())
}

/// Ticks in 0.05x steps from -4x to 4x, as (speed, is long). Counted in integers so the sides
/// mirror exactly.
fn ticks() -> impl Iterator<Item = (f32, bool)> {
    let half = (MAX_SPEED / SHORT_TICK).round() as i32;
    let per_long = (LONG_TICK / SHORT_TICK).round() as i32;
    (-half..=half).map(move |i| (i as f32 * SHORT_TICK, i % per_long == 0))
}

/// The labels of the long ticks, left to right.
pub fn long_labels() -> Vec<String> {
    ticks()
        .filter(|(_, long)| *long)
        .map(|(speed, _)| tick_label(speed))
        .collect()
}

/// The x of `speed` on the ruler in `rect`. 0 is the center.
pub fn x_at(rect: Rect, speed: f32) -> f32 {
    rect.center().x + speed.clamp(-MAX_SPEED, MAX_SPEED) / (2.0 * MAX_SPEED) * ruler_width(rect)
}

/// Draws the dial in `rect` over everything else. `value` is the signed speed under the thumb.
pub fn show(ctx: &Context, id: Id, rect: Rect, value: f32) {
    Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::hover());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Slider, true, labels::SPEED_DIAL)
            });
            paint(ui.painter(), rect, value);
        });
}

fn paint(painter: &egui::Painter, rect: Rect, value: f32) {
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    painter.rect_filled(rect, radius, theme::now().surface_overlay);
    crate::widgets::border(painter, rect, radius, theme::now().edge_hard);
    let at = |speed: f32| x_at(rect, speed);
    let base = rect.center().y + theme::SPEED_DIAL_TICK_LONG / 2.0;
    for (speed, long) in ticks() {
        let h = if long {
            theme::SPEED_DIAL_TICK_LONG
        } else {
            theme::SPEED_DIAL_TICK_SHORT
        };
        let color = if long {
            theme::now().text_muted
        } else {
            theme::now().edge
        };
        let x = at(speed);
        painter.line_segment(
            [Pos2::new(x, base - h), Pos2::new(x, base)],
            Stroke::new(theme::STROKE, color),
        );
        if long {
            painter.text(
                Pos2::new(x, base + theme::SPACE_2),
                Align2::CENTER_TOP,
                tick_label(speed),
                font(&theme::LABEL),
                theme::now().text_muted,
            );
        }
    }
    // The thumb and its value: the cyan of a selection.
    let x = at(value);
    painter.line_segment(
        [
            Pos2::new(x, rect.top() + theme::SPACE_8 + theme::SPACE_2),
            Pos2::new(x, base),
        ],
        Stroke::new(theme::STROKE_THICK, theme::now().accent),
    );
    painter.text(
        Pos2::new(x, rect.top() + theme::SPACE_2),
        Align2::CENTER_TOP,
        crate::panels::transport::speed_text(value)
            .trim_start()
            .to_owned(),
        font(&theme::SPEED_DIAL_TEXT),
        theme::now().accent,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_cycle_and_wrap() {
        let mut seen = vec![1.0];
        for _ in 0..8 {
            seen.push(next_preset(*seen.last().unwrap()));
        }
        assert_eq!(seen, [1.0, 1.25, 1.5, 2.0, 4.0, 0.5, 0.75, 1.0, 1.25]);
    }

    #[test]
    fn off_list_goes_to_the_next_above_and_keeps_the_sign() {
        assert_eq!(next_preset(1.1), 1.25);
        assert_eq!(next_preset(0.25), 0.5);
        assert_eq!(next_preset(3.0), 4.0);
        assert_eq!(next_preset(8.0), 0.5);
        assert_eq!(next_preset(-1.1), -1.25);
    }

    #[test]
    fn dial_snaps_and_rounds() {
        assert_eq!(snap(1.27), 1.25);
        assert_eq!(snap(1.28), 1.25, "0.03 is inside");
        assert_eq!(snap(1.29), 1.29);
        assert_eq!(snap(1.294), 1.29);
        assert_eq!(snap(9.0), MAX_SPEED);
        assert_eq!(snap(0.0), MIN_SPEED);
    }

    /// px of move for `speed` units on a ruler `width` px wide.
    fn dx(speed: f32, width: f32) -> f32 {
        speed / (2.0 * MAX_SPEED) * width
    }

    #[test]
    fn dial_is_relative_and_clamped() {
        assert_eq!(dial_value(1.0, 0.0, 400.0), 1.0);
        assert_eq!(dial_value(1.0, dx(1.0, 400.0), 400.0), 2.0);
        assert_eq!(dial_value(-1.0, dx(-1.0, 400.0), 400.0), -2.0);
        assert_eq!(dial_value(1.0, 4000.0, 400.0), MAX_SPEED);
        assert_eq!(dial_value(1.0, -4000.0, 400.0), -MAX_SPEED);
        assert_eq!(dial_value(1.0, 10.0, 0.0), 1.0, "no width, no change");
    }

    #[test]
    fn dial_centers_zero() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 0.0), egui::vec2(500.0, 80.0));
        assert_eq!(x_at(rect, 0.0), rect.center().x);
        let w = ruler_width(rect);
        assert_eq!(x_at(rect, MAX_SPEED), rect.center().x + w / 2.0);
        assert_eq!(x_at(rect, -MAX_SPEED), rect.center().x - w / 2.0);
        assert!(x_at(rect, -1.0) < x_at(rect, 0.0) && x_at(rect, 0.0) < x_at(rect, 1.0));
        // The thumb at 0 sits on the 0 label's tick.
        assert_eq!(x_at(rect, -9.0), x_at(rect, -MAX_SPEED), "clamped");
    }

    #[test]
    fn dial_left_of_center_sets_a_backward_speed() {
        assert_eq!(dial_value(1.0, dx(-2.0, 400.0), 400.0), -1.0);
        assert_eq!(dial_value(1.0, dx(-1.5, 400.0), 400.0), -0.5);
        assert_eq!(dial_value(0.0, dx(-2.0, 400.0), 400.0), -2.0);
        assert_eq!(dial_value(-1.0, 0.0, 400.0), -1.0, "a backward start stays");
        // Between 0 and the slowest play, the direction still follows the side.
        assert_eq!(dial_value(0.0, dx(-0.1, 400.0), 400.0), -MIN_SPEED);
    }

    #[test]
    fn dial_right_of_center_sets_a_forward_speed() {
        assert_eq!(dial_value(-1.0, dx(2.0, 400.0), 400.0), 1.0);
        assert_eq!(dial_value(0.0, dx(2.0, 400.0), 400.0), 2.0);
        assert_eq!(dial_value(0.0, dx(1.27, 400.0), 400.0), 1.25, "snaps");
        assert_eq!(dial_value(0.0, dx(0.1, 400.0), 400.0), MIN_SPEED);
    }

    #[test]
    fn dial_labels_mirror_on_both_sides() {
        let labels = long_labels();
        assert_eq!(labels.len(), 17);
        assert_eq!(labels[8], "0");
        for i in 1..=8 {
            let right = &labels[8 + i];
            let left = &labels[8 - i];
            assert_eq!(
                *left,
                format!("{}{right}", crate::labels::MINUS),
                "step {i}"
            );
        }
        assert_eq!(labels[9], "0.5");
        assert_eq!(labels[16], "4");
        assert_eq!(labels[0], format!("{}4", crate::labels::MINUS));
        let all: Vec<_> = ticks().collect();
        assert_eq!(all.len(), 161);
        for (i, (speed, long)) in all.iter().enumerate() {
            let (mirror, mlong) = all[160 - i];
            assert_eq!(*speed, -mirror, "tick {i}");
            assert_eq!(*long, mlong, "tick {i}");
        }
    }

    #[test]
    fn dial_release_at_zero_pauses() {
        let at = Pos2::new(100.0, 50.0);
        let mut g = Gesture::press(at, 0.0, 1.0, false);
        g.update(Some(Pos2::new(100.0 - dx(1.0, 400.0), 50.0)), 0.05);
        assert!(g.is_dial());
        assert_eq!(g.release(400.0), Release::Commit(0.0));
        // Inside the snap of 0 counts as 0.
        let mut g = Gesture::press(at, 0.0, 1.0, false);
        g.update(Some(Pos2::new(100.0 - dx(1.0 - 0.03, 400.0), 50.0)), 0.05);
        assert_eq!(g.release(400.0), Release::Commit(0.0));
        // A dial that started at 0 and stays there changes nothing.
        let mut g = Gesture::press(at, 0.0, 0.0, false);
        g.update(Some(at), 0.3);
        assert_eq!(g.release(400.0), Release::Nothing);
    }

    #[test]
    fn gesture_opens_on_hold_or_sideways_move() {
        let at = Pos2::new(100.0, 50.0);
        let mut g = Gesture::press(at, 0.0, 1.0, false);
        g.update(Some(at), 0.25);
        assert!(!g.is_dial());
        g.update(Some(at), 0.26);
        assert!(g.is_dial());

        let mut g = Gesture::press(at, 0.0, 1.0, false);
        g.update(Some(Pos2::new(107.0, 50.0)), 0.05);
        assert!(!g.is_dial());
        assert_eq!(g.release(400.0), Release::Click);

        let mut g = Gesture::press(at, 0.0, 1.0, false);
        g.update(Some(Pos2::new(100.0, 90.0)), 0.05);
        assert!(!g.is_dial(), "a vertical move is not sideways");
        g.update(Some(Pos2::new(92.0, 50.0)), 0.06);
        assert!(g.is_dial(), "8 px to the left opens it");
    }

    #[test]
    fn consumed_press_never_opens_or_acts() {
        let at = Pos2::new(0.0, 0.0);
        let mut g = Gesture::press(at, 0.0, 1.0, true);
        g.update(Some(Pos2::new(50.0, 0.0)), 1.0);
        assert!(!g.is_dial());
        assert_eq!(g.release(400.0), Release::Nothing);
    }
}
