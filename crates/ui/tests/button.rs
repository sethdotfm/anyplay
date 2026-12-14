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
    assert_eq!(compact.height(), theme::BUTTON_COMPACT_HEIGHT);
    assert_eq!(stop.height(), theme::BUTTON_TRANSPORT_HEIGHT);
    assert_eq!(play.height(), theme::BUTTON_TRANSPORT_HEIGHT);
    assert_eq!(stop.width(), theme::BUTTON_TRANSPORT_WIDTH);
    assert_eq!(play.width(), theme::BUTTON_TRANSPORT_PLAY_WIDTH);
    // Label buttons are wider than the label by the token padding on each side.
    assert!(default.width() > 2.0 * theme::BUTTON_PAD_X);
    assert!(compact.width() > 2.0 * theme::BUTTON_COMPACT_PAD_X);
}

#[test]
fn button_look_table() {
    let (c, p, s, d) = (
        theme::CONTROL,
        theme::CONTROL_HOVER,
        theme::SELECT_CYAN,
        theme::DIVIDER,
    );
    let l = look(false, true, false, false);
    assert_eq!((l.fill, l.border, l.text), (c, d, theme::TEXT_PRIMARY));
    let l = look(false, true, true, false);
    assert_eq!((l.fill, l.border, l.text), (p, d, theme::TEXT_PRIMARY));
    let l = look(false, true, true, true);
    assert_eq!(
        (l.fill, l.border, l.text),
        (p, theme::TEXT_PRIMARY, theme::TEXT_PRIMARY)
    );
    let l = look(true, true, false, false);
    assert_eq!((l.fill, l.border, l.text), (c, s, s));
    let l = look(false, false, true, true);
    assert_eq!((l.fill, l.border, l.text), (c, d, theme::TEXT_DISABLED));
    // Selected keeps cyan text while pressed.
    assert_eq!(look(true, true, true, true).text, s);
}

#[test]
fn button_states() {
    // Default.
    let mut h = harness(false, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::CONTROL));
    assert_eq!(p.border.map(|s| s.color), Some(theme::DIVIDER));
    assert_eq!(p.text, Some(theme::TEXT_PRIMARY));
    assert!(p.ring.is_none());

    // Hover.
    h.hover_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::CONTROL_HOVER));
    assert_eq!(p.border.map(|s| s.color), Some(theme::DIVIDER));

    // Pressed.
    h.drag_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::CONTROL_HOVER));
    assert_eq!(p.border.map(|s| s.color), Some(theme::TEXT_PRIMARY));
    assert_eq!(p.border.map(|s| s.width), Some(1.0));
    h.drop_at(r.center());
    h.run();

    // Selected.
    let mut h = harness(true, true);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let p = painted(&h, r);
    assert_eq!(p.fill, Some(theme::CONTROL));
    assert_eq!(p.text, Some(theme::SELECT_CYAN));
    assert_eq!(p.border.map(|s| s.color), Some(theme::SELECT_CYAN));

    // Focus: a 2 px cyan ring 2 px outside the button.
    let mut h = harness(false, true);
    h.get_by_label(labels::OPEN).focus();
    h.run();
    let r = rect_of(&h, labels::OPEN);
    let ring = painted(&h, r).ring.expect("no focus ring");
    assert_eq!((ring.color, ring.width), (theme::SELECT_CYAN, 2.0));

    // Disabled: disabled text, no hover fill, no ring.
    let mut h = harness(false, false);
    h.run();
    let r = rect_of(&h, labels::OPEN);
    h.hover_at(r.center());
    h.run();
    let p = painted(&h, r);
    assert_eq!(p.text, Some(theme::TEXT_DISABLED));
    assert_eq!(p.fill, Some(theme::CONTROL));
    assert!(p.ring.is_none());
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
