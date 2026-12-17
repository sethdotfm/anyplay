use anyplay_ui::theme;
use anyplay_ui::widgets::button::{Button, Size, look};
use anyplay_ui::{fonts, labels};
use egui::{Color32, Rect, Shape, Stroke};
use egui_kittest::{Harness, kittest::Queryable};

#[derive(Default)]
struct State {
    presses: u32,
    selected: bool,
    enabled: bool,
}

fn harness<'a>(selected: bool, enabled: bool) -> Harness<'a, State> {
    Harness::builder()
        .with_size([480.0, 420.0])
        .with_step_dt(0.1)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, state| {
                ui.spacing_mut().item_spacing = egui::vec2(16.0, 16.0);
                let out = Button::new(labels::OPEN)
                    .selected(state.selected)
                    .enabled(state.enabled)
                    .key_hint(labels::KEY_HOME)
                    .show(ui);
                state.presses += u32::from(out.pressed);
                Button::new(labels::CLOSE).size(Size::Compact).show(ui);
                Button::new(labels::STOP).size(Size::Transport).show(ui);
                Button::new(labels::PLAY).size(Size::TransportPlay).show(ui);
            },
            State {
                presses: 0,
                selected,
                enabled,
            },
        )
}

fn flatten<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| flatten(s, out)),
        other => out.push(other),
    }
}

struct Painted {
    fill: Option<Color32>,
    border: Option<Stroke>,
    text: Option<Color32>,
    ring: Option<Stroke>,
}

fn painted(h: &Harness<State>, rect: Rect) -> Painted {
    let mut flat = Vec::new();
    for clipped in &h.output().shapes {
        flatten(&clipped.shape, &mut flat);
    }
    let mut p = Painted {
        fill: None,
        border: None,
        text: None,
        ring: None,
    };
    for s in flat {
        match s {
            Shape::Rect(r) if r.rect == rect => {
                if r.fill != Color32::TRANSPARENT {
                    p.fill = Some(r.fill);
                }
                if r.stroke.width > 0.0 {
                    p.border = Some(r.stroke);
                }
            }
            Shape::Rect(r) if r.rect == rect.expand(3.0) => p.ring = Some(r.stroke),
            Shape::Text(t) if rect.contains_rect(t.visual_bounding_rect()) => {
                p.text = Some(t.galley.job.sections[0].format.color);
            }
            _ => {}
        }
    }
    p
}

fn rect_of(h: &Harness<State>, label: &str) -> Rect {
    h.get_by_label(label).rect()
}

#[test]
fn button_sizes() {
    let h = harness(false, true);
    let default = rect_of(&h, labels::OPEN);
    let compact = rect_of(&h, labels::CLOSE);
    let stop = rect_of(&h, labels::STOP);
    let play = rect_of(&h, labels::PLAY);
    assert_eq!(default.height(), theme::BUTTON_HEIGHT);
    assert_eq!(compact.height(), theme::CONTROL_H);
    assert_eq!(stop.height(), theme::AP_TRANSPORT_H);
    assert_eq!(play.height(), theme::AP_TRANSPORT_H);
    assert_eq!(stop.width(), theme::BUTTON_TRANSPORT_WIDTH);
    assert_eq!(play.width(), theme::BUTTON_TRANSPORT_PLAY_WIDTH);
    // Label buttons are wider than the label by the token padding on each side.
    assert!(default.width() > 2.0 * theme::BUTTON_PAD_X);
    assert!(compact.width() > 2.0 * theme::BUTTON_COMPACT_PAD_X);
}

#[test]
fn button_look_table() {
    let (c, p, l, e) = (
        theme::SURFACE_CONTROL,
        theme::SURFACE_HOVER,
        theme::LATCH,
        theme::EDGE,
    );
    let look_of = |l: anyplay_ui::widgets::button::Look| (l.fill, l.border, l.text);
    assert_eq!(
        look_of(look(false, true, false, false)),
        (c, e, theme::TEXT)
    );
    assert_eq!(look_of(look(false, true, true, false)), (p, e, theme::TEXT));
    assert_eq!(
        look_of(look(false, true, true, true)),
        (p, theme::TEXT, theme::TEXT)
    );
    assert_eq!(
        look_of(look(true, true, false, false)),
        (l, l, theme::TEXT_ON_LATCH)
    );
    assert_eq!(
        look_of(look(false, false, true, true)),
        (c, e, theme::TEXT_DISABLED)
    );
    // A latched button keeps its fill and ink while pressed.
    let pressed = look(true, true, true, true);
    assert_eq!((pressed.fill, pressed.text), (l, theme::TEXT_ON_LATCH));
}

#[test]
fn button_states() {
    // Default.
    let mut h = harness(false, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::SURFACE_CONTROL));
    assert_eq!(p.border.map(|s| s.color), Some(theme::EDGE));
    assert_eq!(p.text, Some(theme::TEXT));
    assert!(p.ring.is_none());

    // Hover.
    h.hover_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::SURFACE_HOVER));
    assert_eq!(p.border.map(|s| s.color), Some(theme::EDGE));

    // Pressed.
    h.drag_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::SURFACE_HOVER));
    assert_eq!(p.border.map(|s| s.color), Some(theme::TEXT));
    assert_eq!(p.border.map(|s| s.width), Some(1.0));
    h.drop_at(r.center());
    h.run();

    // Disabled: disabled text, no hover fill, no ring.
    let mut h = harness(false, false);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    h.hover_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.text, Some(theme::TEXT_DISABLED));
    assert_eq!(p.fill, Some(theme::SURFACE_CONTROL));
    assert!(p.ring.is_none());
}

#[test]
fn latched_button_uses_latch_fill() {
    let mut h = harness(true, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::LATCH));
    assert_eq!(p.text, Some(theme::TEXT_ON_LATCH));
    assert_ne!(p.fill, Some(theme::ACCENT));
    assert_ne!(p.text, Some(theme::ACCENT));
}

#[test]
fn focus_ring_uses_accent() {
    let mut h = harness(false, true);
    h.get_by_label(labels::OPEN).focus();
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let ring = painted(&h, r).ring.expect("no focus ring");
    assert_eq!((ring.color, ring.width), (theme::ACCENT, 2.0));
    // A latched button keeps the ring.
    let mut h = harness(true, true);
    h.get_by_label(labels::OPEN).focus();
    h.run();
    let r = rect_of(&h, labels::OPEN);
    assert_eq!(painted(&h, r).ring.map(|s| s.color), Some(theme::ACCENT));
}

#[test]
fn controls_have_8_px_radius() {
    let mut h = harness(false, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let mut flat = Vec::new();
    for clipped in &h.output().shapes {
        flatten(&clipped.shape, &mut flat);
    }
    let radii: Vec<_> = flat
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(rs) if rs.rect == r => Some(rs.corner_radius),
            _ => None,
        })
        .collect();
    assert!(!radii.is_empty());
    for radius in radii {
        assert_eq!(radius, egui::CornerRadius::same(8));
    }
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let w = ctx.style_of(egui::Theme::Dark).visuals.widgets.inactive;
    assert_eq!(w.corner_radius, egui::CornerRadius::same(8));
}

#[test]
fn button_acts_on_press() {
    let mut h = harness(false, true);
    h.run();
    let c = rect_of(&h, labels::OPEN).center();
    h.hover_at(c);
    h.run();
    assert_eq!(h.state().presses, 0);
    h.drag_at(c);
    h.run();
    assert_eq!(h.state().presses, 1, "no action on pointer down");
    // Holding does not repeat, and release adds nothing.
    h.run_steps(3);
    assert_eq!(h.state().presses, 1);
    h.drop_at(c);
    h.run();
    assert_eq!(h.state().presses, 1);
}

#[test]
fn button_ignores_press_elsewhere_and_when_disabled() {
    let mut h = harness(false, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let outside = r.right_bottom() + egui::vec2(60.0, 60.0);
    h.hover_at(outside);
    h.run();
    h.drag_at(outside);
    h.run();
    assert_eq!(h.state().presses, 0);
    h.drop_at(outside);
    h.run();

    let mut h = harness(false, false);
    h.run();
    let c = rect_of(&h, labels::OPEN).center();
    h.hover_at(c);
    h.run();
    h.drag_at(c);
    h.run();
    assert_eq!(h.state().presses, 0, "disabled button fired");
}

#[test]
fn button_acts_on_key_when_focused() {
    let mut h = harness(false, true);
    h.get_by_label(labels::OPEN).focus();
    h.run();
    h.key_down(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().presses, 1);
}

#[test]
fn button_has_key_hint() {
    let mut h = harness(false, true);
    h.run();
    assert!(h.query_by_label(labels::KEY_HOME).is_none());
    h.hover_at(rect_of(&h, labels::OPEN).center());
    h.run_steps(15);
    assert!(
        h.query_by_label(labels::KEY_HOME).is_some(),
        "no hover text with the key"
    );
}

/// Glyph bounds of the text painted for `label`, which is what the operator sees.
fn ink_of(h: &Harness<State>, label: &str) -> Rect {
    let mut flat = Vec::new();
    for clipped in &h.output().shapes {
        flatten(&clipped.shape, &mut flat);
    }
    flat.into_iter()
        .find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label} not painted"))
}

#[test]
fn button_text_is_centered_by_ink_bounds() {
    let mut h = harness(false, true);
    h.run();
    for label in [labels::OPEN, labels::CLOSE] {
        let button = h.get_by_label(label).rect();
        let ink = ink_of(&h, label);
        assert!(
            (ink.center().x - button.center().x).abs() <= 0.5,
            "{label}: ink {ink:?} in {button:?}"
        );
        assert!(
            (ink.center().y - button.center().y).abs() <= 0.5,
            "{label}: ink {ink:?} in {button:?}"
        );
    }
}

#[test]
fn a_trailing_zone_moves_the_text_center_but_not_the_button() {
    let mut h = Harness::builder()
        .with_size([300.0, 100.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui(|ui| {
            Button::new(labels::ANALYZE)
                .size(Size::Compact)
                .width(200.0)
                .trailing(theme::CARET_ZONE)
                .show(ui);
        });
    h.run();
    let button = h.get_by_label(labels::ANALYZE).rect();
    assert_eq!(button.width(), 200.0);
    let mut flat = Vec::new();
    for clipped in &h.output().shapes {
        flatten(&clipped.shape, &mut flat);
    }
    let ink = flat
        .into_iter()
        .find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == labels::ANALYZE => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .expect("label painted");
    let zone_center = (button.left() + button.right() - theme::CARET_ZONE) / 2.0;
    assert!(
        (ink.center().x - zone_center).abs() <= 0.5,
        "{ink:?} {zone_center}"
    );
}
