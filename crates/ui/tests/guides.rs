mod common;

use anyplay_ui::action::Action;
use anyplay_ui::panels::guides;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing};
use common::*;
use egui::{Key, Pos2, Rect, vec2};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn picture() -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).picture
}

fn panel<'a>(on: bool) -> Harness<'a, Panel> {
    let mut vm = testing::normal_file();
    vm.picture.guides = on;
    let mut h = harness(vm, SIZE, |r: &Regions| r.picture, guides::show);
    h.run();
    h
}

#[test]
fn safe_area_guides_toggle_on_the_picture() {
    // Off: nothing is drawn.
    let h = panel(false);
    assert!(!texts(&h).iter().any(|t| t == labels::ACTION_SAFE));

    // On: both frames carry their caption, inside the picture.
    let h = panel(true);
    let drawn = text_rects(&h);
    for want in [labels::ACTION_SAFE, labels::TITLE_SAFE] {
        let (_, r) = drawn
            .iter()
            .find(|(t, _)| t == want)
            .unwrap_or_else(|| panic!("{want} not drawn"));
        assert!(picture().contains_rect(*r));
    }

    // The G key asks for the other state.
    let mut h = panel(false);
    h.key_press(Key::G);
    h.run();
    assert!(
        h.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::SetGuides(true)))
    );
    let mut h = panel(true);
    h.key_press(Key::G);
    h.run();
    assert!(
        h.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::SetGuides(false)))
    );
}
