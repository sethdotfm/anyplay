mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{live_bar, timeline};
use anyplay_ui::shell::{LiveSelector, Regions};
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

fn two_of_each() -> ViewModel {
    let mut vm = testing::live();
    vm.video_in = Selector {
        options: vec!["Camera A".into(), "Camera B".into()],
        selected: Some(0),
    };
    vm.mode = Selector {
        options: vec!["1080p 30".into(), "720p 60".into()],
        selected: Some(1),
    };
    vm.audio_in = Selector {
        options: vec!["Input A".into(), "Input B".into()],
        selected: Some(0),
    };
    vm
}

fn open(h: &mut Harness<Panel>, caption: &str) {
    h.get_by_label(caption).click();
    h.run();
}

#[test]
fn live_bar_replaces_timeline() {
    let mut h = band(testing::live());
    h.run();
    let all = texts(&h);
    for t in [
        labels::LIVE,
        labels::VIDEO_IN,
        labels::MODE,
        labels::AUDIO_IN,
    ] {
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
fn live_bar_selectors_list_devices() {
    let mut h = band(two_of_each());
    h.run();
    assert!(h.query_by_label("Camera A").is_none(), "lists start closed");
    open(&mut h, labels::VIDEO_IN);
    assert!(h.query_by_label("Camera A").is_some() && h.query_by_label("Camera B").is_some());
    assert!(h.query_by_label(labels::NO_AUDIO).is_none());
    open(&mut h, labels::AUDIO_IN);
    assert!(h.query_by_label("Input A").is_some() && h.query_by_label("Input B").is_some());
    assert!(
        h.query_by_label(labels::NO_AUDIO).is_some(),
        "AUDIO IN offers NO AUDIO"
    );
    assert!(
        h.query_by_label("Camera A").is_none(),
        "only one list is open"
    );
    open(&mut h, labels::MODE);
    assert!(h.query_by_label("720p 60").is_some());
}

#[test]
fn live_bar_select_returns_action() {
    let mut h = band(two_of_each());
    open(&mut h, labels::VIDEO_IN);
    h.get_by_label("Camera B").click();
    h.run();
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::OpenCameraWith {
            camera: 1,
            mode: 1,
            audio: Some(0)
        })
    );
    assert_eq!(h.state().view.live_open, None);

    open(&mut h, labels::MODE);
    h.get_by_label("1080p 30").click();
    h.run();
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::OpenCameraWith {
            camera: 0,
            mode: 0,
            audio: Some(0)
        })
    );

    open(&mut h, labels::AUDIO_IN);
    h.get_by_label("Input B").click();
    h.run();
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::OpenCameraWith {
            camera: 0,
            mode: 1,
            audio: Some(1)
        })
    );

    open(&mut h, labels::AUDIO_IN);
    h.get_by_label(labels::NO_AUDIO).click();
    h.run();
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::OpenCameraWith {
            camera: 0,
            mode: 1,
            audio: None
        })
    );
}

#[test]
fn live_bar_open_selector_requests_list() {
    let mut h = band(two_of_each());
    open(&mut h, labels::VIDEO_IN);
    assert_eq!(h.state().actions, [Action::RefreshDevices]);
    // Closing it does not ask again. Opening another does.
    open(&mut h, labels::VIDEO_IN);
    assert_eq!(h.state().actions, [Action::RefreshDevices]);
    open(&mut h, labels::AUDIO_IN);
    assert_eq!(
        h.state().actions,
        [Action::RefreshDevices, Action::RefreshDevices]
    );
}

#[test]
fn live_bar_press_elsewhere_closes_the_list() {
    let mut h = band(two_of_each());
    open(&mut h, labels::VIDEO_IN);
    let away = Pos2::new(40.0, 400.0);
    h.hover_at(away);
    h.run();
    h.drag_at(away);
    h.run();
    h.drop_at(away);
    h.run();
    assert!(h.query_by_label("Camera A").is_none());
    assert_eq!(
        h.state().actions,
        [Action::RefreshDevices],
        "closing sent an action"
    );
}

#[test]
fn live_bar_no_camera() {
    let mut vm = testing::live();
    vm.video_in = Selector::default();
    vm.mode = Selector::default();
    let mut h = band(vm);
    h.run();
    assert!(texts(&h).contains(&labels::NO_CAMERA_FOUND.to_string()));
    // The mode selector has nothing to offer and does not open.
    h.get_by_label(labels::MODE).click();
    h.run();
    assert!(h.state().actions.is_empty());
    // The camera selector opens to refresh, and its list says there is no camera.
    open(&mut h, labels::VIDEO_IN);
    assert_eq!(h.state().actions, [Action::RefreshDevices]);
    h.get_by_label(labels::NO_CAMERA_FOUND).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::RefreshDevices],
        "a disabled row returned an action"
    );
}

#[test]
fn live_bar_shows_current_values() {
    let mut vm = two_of_each();
    vm.audio_in.selected = None;
    let mut h = band(vm);
    h.run();
    let all = texts(&h);
    for t in ["Camera A", "720p 60", labels::NO_AUDIO] {
        assert!(all.contains(&t.to_string()), "{t}: {all:?}");
    }
}

#[test]
fn live_bar_rows_are_large() {
    let mut h = band(two_of_each());
    h.run();
    for caption in [labels::VIDEO_IN, labels::MODE, labels::AUDIO_IN] {
        assert_eq!(
            h.get_by_label(caption).rect().height(),
            theme::BUTTON_HEIGHT,
            "{caption}"
        );
    }
    open(&mut h, labels::VIDEO_IN);
    for name in ["Camera A", "Camera B"] {
        assert_eq!(
            h.get_by_label(name).rect().height(),
            theme::BUTTON_HEIGHT,
            "{name}"
        );
    }
}

#[test]
fn live_bar_list_opens_above_and_stays_on_screen() {
    let mut h = band(two_of_each());
    open(&mut h, labels::AUDIO_IN);
    let selector = h.get_by_label(labels::AUDIO_IN).rect();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]));
    for name in ["Input A", "Input B", labels::NO_AUDIO] {
        let r = h.get_by_label(name).rect();
        assert!(screen.contains_rect(r), "{name} is off screen");
        assert!(r.bottom() <= selector.top(), "{name} covers the selector");
    }
}

#[test]
fn live_bar_waiting_for_access_says_so_and_hides_the_selectors() {
    for (wait, label) in [
        (AccessWait::Camera, labels::ALLOW_CAMERA_ACCESS),
        (AccessWait::Microphone, labels::ALLOW_MICROPHONE_ACCESS),
    ] {
        let mut vm = two_of_each();
        vm.live_wait = Some(wait);
        let mut h = band(vm);
        h.run();
        let all = texts(&h);
        assert!(all.contains(&label.to_string()), "{label}: {all:?}");
        assert!(all.contains(&labels::LIVE.to_string()));
        for t in [labels::VIDEO_IN, labels::MODE, labels::AUDIO_IN] {
            assert!(!all.contains(&t.to_string()), "{t} shown while waiting");
        }
        assert!(h.state().actions.is_empty());
    }
}

#[test]
fn live_bar_waiting_closes_an_open_list() {
    let mut h = band(two_of_each());
    open(&mut h, labels::VIDEO_IN);
    assert_eq!(h.state().view.live_open, Some(LiveSelector::Video));
    h.state_mut().vm.live_wait = Some(AccessWait::Camera);
    h.run();
    assert_eq!(h.state().view.live_open, None);
}

#[test]
fn live_list_opens_above_the_band() {
    let mut h = band(two_of_each());
    let band_top = region().timeline.top();
    for caption in [labels::VIDEO_IN, labels::MODE, labels::AUDIO_IN] {
        open(&mut h, caption);
        let mut found = 0;
        for name in [
            "Camera A",
            "Camera B",
            "Input A",
            "1080p 30",
            labels::NO_AUDIO,
        ] {
            if let Some(n) = h.query_by_label(name) {
                found += 1;
                assert!(
                    n.rect().bottom() <= band_top,
                    "{caption}: {name} covers the band"
                );
            }
        }
        assert!(found > 0, "{caption}: no row found");
        h.key_press(egui::Key::Escape);
        h.run();
    }
}

#[test]
fn live_bar_device_name_wraps_instead_of_cutting() {
    let name = "Elgato Cam Link 4K Front Panel Capture Device";
    for size in [SIZE, [1280.0, 720.0]] {
        let mut vm = two_of_each();
        vm.video_in.options[0] = name.into();
        let mut h = harness(vm, size, |r| r.timeline, timeline::show);
        h.run();
        let field = h.get_by_label(labels::VIDEO_IN).rect();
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
