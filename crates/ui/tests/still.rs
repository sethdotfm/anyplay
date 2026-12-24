//! A still image has one frame and no time line: PLAY, the speed control and the scrub bar are off.

mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{timeline, transport};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::kittest::Queryable;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn still() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.still = true;
    vm.transport.duration = 0.0;
    vm.transport.position = 0.0;
    vm.transport.timecode = String::new();
    vm.transport.frame_number = None;
    vm
}

#[test]
fn transport_disables_play_and_scrub_for_a_still() {
    let mut band = harness(still(), SIZE, |r| r.transport, transport::show);
    band.run();
    for label in [
        labels::PLAY,
        labels::GO_TO_START,
        labels::GO_TO_END,
        labels::STEP_FORWARD,
        labels::PLAY_BACKWARD,
    ] {
        band.get_by_label(label).click();
        band.run();
    }
    // The speed control starts no drag.
    band.get_by_label(labels::SPEED).click();
    band.run();
    assert!(
        band.state().actions.is_empty(),
        "{:?}",
        band.state().actions
    );
    assert!(band.state().view.speed_drag.is_none());
    assert!(
        texts(&band).iter().any(|t| t == labels::STILL),
        "{:?}",
        texts(&band)
    );

    let mut line = harness(still(), SIZE, |r| r.timeline, timeline::show);
    line.run();
    let window = Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]));
    let t = timeline::track_rect(Regions::of(window).timeline);
    for p in [t.center(), t.left_center() + vec2(20.0, 0.0)] {
        line.hover_at(p);
        line.run();
        line.drag_at(p);
        line.run();
        line.drop_at(p);
        line.run();
    }
    let seeks: Vec<_> = line
        .state()
        .actions
        .iter()
        .filter(|a| matches!(a, Action::SeekTo(_) | Action::Scrub(_)))
        .collect();
    assert!(seeks.is_empty(), "{seeks:?}");
}

/// The same band with a duration still takes PLAY, so the test above fails for the right reason.
#[test]
fn a_file_with_a_duration_still_plays() {
    let mut band = harness(
        testing::normal_file(),
        SIZE,
        |r| r.transport,
        transport::show,
    );
    band.run();
    band.get_by_label(labels::PLAY).click();
    band.run();
    assert_eq!(band.state().actions, [Action::ShuttleForward]);
}
