mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{live_bar, timeline};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn band<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r| r.timeline, timeline::show)
}

fn region() -> Regions {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1])))
}

#[test]
fn live_bar_replaces_timeline() {
    let mut h = band(testing::live());
    h.run();
    let all = texts(&h);
    for t in [labels::LIVE, labels::DEVICE, labels::MODE, labels::AUDIO_IN] {
        assert!(all.contains(&t.to_string()), "{t}: {all:?}");
    }
    let track = timeline::track_rect(region().timeline);
    assert!(
        fills_at(&h, track).is_empty(),
        "the timeline track is drawn in live mode"
    );
    assert!(
        !fill_colors_in(&h, region().timeline).contains(&theme::TEXT),
        "a playhead is drawn"
    );

    let mut h = band(testing::normal_file());
    h.run();
    assert!(!texts(&h).contains(&labels::LIVE.to_string()));
    assert_eq!(fills_at(&h, track), [theme::SURFACE_CONTROL]);
}

#[test]
fn live_bar_layout_fits_the_band() {
    for width in [800.0, 960.0] {
        let band = Rect::from_min_size(Pos2::ZERO, vec2(width, 56.0));
        let l = live_bar::layout(band, 60.0);
        assert!(band.contains_rect(l.tag));
        for pair in l.selectors.windows(2) {
            assert_eq!(pair[1].left() - pair[0].right(), theme::SPACE_4);
        }
        for s in l.selectors {
            assert!(band.contains_rect(s));
            assert_eq!(s.height(), theme::BUTTON_HEIGHT);
            assert_eq!(s.center().y, band.center().y);
        }
        assert!(l.selectors[0].left() > l.tag.right());
        assert!((l.selectors[2].right() - (band.right() - theme::SPACE_5)).abs() < 0.01);
    }
}

#[test]
fn live_bar_field_opens_the_panel() {
    for caption in [labels::DEVICE, labels::MODE, labels::AUDIO_IN] {
        let mut h = band(testing::live());
        h.run();
        h.get_by_label(caption).click();
        h.run();
        assert!(h.state().view.source.open && h.state().view.source.from_bar());
        assert_eq!(h.state().actions, [Action::RefreshDevices], "{caption}");
    }
}

#[test]
fn live_bar_no_source() {
    let mut vm = testing::live();
    vm.sources = Default::default();
    let mut h = band(vm);
    h.run();
    assert!(texts(&h).contains(&labels::NO_SOURCE_FOUND.to_string()));
}

#[test]
fn live_bar_shows_current_values() {
    let mut h = band(testing::live());
    h.run();
    let all = texts(&h);
    for t in ["Synthetic camera", "1280x720 30 fps UYVY", labels::NO_AUDIO] {
        assert!(all.contains(&t.to_string()), "{t}: {all:?}");
    }
}

#[test]
fn live_bar_rows_are_large() {
    let mut h = band(testing::live());
    h.run();
    for caption in [labels::DEVICE, labels::MODE, labels::AUDIO_IN] {
        assert_eq!(
            h.get_by_label(caption).rect().height(),
            theme::BUTTON_HEIGHT,
            "{caption}"
        );
    }
}

#[test]
fn live_bar_waiting_for_access_says_so_and_hides_the_selectors() {
    for (wait, label) in [
        (AccessWait::Camera, labels::ALLOW_CAMERA_ACCESS),
        (AccessWait::Microphone, labels::ALLOW_MICROPHONE_ACCESS),
    ] {
        let mut vm = testing::live();
        vm.live_wait = Some(wait);
        let mut h = band(vm);
        h.run();
        let all = texts(&h);
        assert!(all.contains(&label.to_string()), "{label}: {all:?}");
        assert!(all.contains(&labels::LIVE.to_string()));
        for t in [labels::DEVICE, labels::MODE, labels::AUDIO_IN] {
            assert!(!all.contains(&t.to_string()), "{t} shown while waiting");
        }
        assert!(h.state().actions.is_empty());
    }
}

#[test]
fn live_bar_device_name_wraps_instead_of_cutting() {
    let name = "Elgato Cam Link 4K Front Panel Capture Device";
    for size in [SIZE, [1280.0, 720.0]] {
        let mut vm = testing::live();
        vm.sources.in_use.as_mut().unwrap().name = name.into();
        let mut h = harness(vm, size, |r| r.timeline, timeline::show);
        h.run();
        let field = h.get_by_label(labels::DEVICE).rect();
        let (_, shown) = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == name)
            .unwrap_or_else(|| panic!("{size:?}: name cut: {:?}", texts(&h)));
        assert!(
            field.contains_rect(shown),
            "{size:?}: {shown:?} outside {field:?}"
        );
        assert!(shown.height() > 24.0, "{size:?}: one line only: {shown:?}");
        assert_eq!(field.height(), theme::BUTTON_HEIGHT, "{size:?}");
    }
}
