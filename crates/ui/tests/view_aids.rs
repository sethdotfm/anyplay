mod common;

use anyplay_scopes::{Aids, Band};
use anyplay_ui::action::Action;
use anyplay_ui::panels::view_aids;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing};
use common::*;
use egui::{Key, Pos2, Rect, vec2};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn panel<'a>(aids: Aids) -> Harness<'a, Panel> {
    let mut vm = testing::normal_file();
    vm.picture.aids = aids;
    let mut h = harness(vm, SIZE, |r: &Regions| r.picture, view_aids::show);
    h.run();
    h
}

#[test]
fn view_aid_keys_toggle_and_false_color_has_a_legend() {
    let picture = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).picture;
    let off = panel(Aids::default());
    assert!(texts(&off).is_empty());

    let on = Aids {
        false_color: true,
        ..Aids::default()
    };
    let h = panel(on);
    let drawn = text_rects(&h);
    for band in Band::ALL {
        let want = view_aids::band_text(band);
        let (_, r) = drawn
            .iter()
            .find(|(t, _)| *t == want)
            .unwrap_or_else(|| panic!("{want} not drawn"));
        assert!(picture.contains_rect(*r), "{want}");
    }
    assert_eq!(
        view_aids::band_text(Band::Skin),
        format!("{} 52-60", labels::IRE_SKIN)
    );
    assert_eq!(
        view_aids::band_text(Band::Clipped),
        format!("{} 99+", labels::IRE_CLIPPED)
    );

    for (key, want) in [
        (Key::E, on),
        (
            Key::P,
            Aids {
                peaking: true,
                ..Aids::default()
            },
        ),
    ] {
        let mut h = panel(Aids::default());
        h.key_press(key);
        h.run();
        assert!(
            h.state().actions.contains(&Action::SetAids(want)),
            "{key:?}"
        );
    }
}
