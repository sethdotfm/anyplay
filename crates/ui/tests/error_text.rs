mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::error_text;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn window() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))
}

fn failed(kind: FaultKind, reason: &str) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.picture.error = Some((Fault::new(kind), reason.into()));
    vm
}

fn error<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r| r.picture, error_text::show)
}

#[test]
fn error_text_each_failed_state() {
    let cases = [
        (FaultKind::CannotPlayThisFile, "The codec is not supported."),
        (FaultKind::FileNotFound, "The file is not at this path."),
        (FaultKind::CannotReadFile, "The read failed."),
        (
            FaultKind::CannotOpenMode("1080p59.94".into()),
            "The device refused the mode.",
        ),
        (FaultKind::CameraDisconnected, "The camera stopped."),
        (FaultKind::NoCameraPermission, "The system denied access."),
        (
            FaultKind::NoAudioInputPermission,
            "The system denied access.",
        ),
    ];
    for (kind, reason) in cases {
        let label = Fault::new(kind.clone()).label();
        let mut h = error(failed(kind, reason));
        h.run();
        assert_eq!(text_color(&h, &label), Some(theme::STATUS_ERROR), "{label}");
        assert_eq!(text_color(&h, reason), Some(theme::TEXT_MUTED), "{label}");
        // Centered in the picture area.
        let picture = Regions::of(window()).picture;
        for (t, r) in text_rects(&h) {
            assert!(picture.contains_rect(r), "{t}");
            assert!(
                (r.center().x - picture.center().x).abs() < 1.0,
                "{t} is not centered"
            );
        }
    }
}

#[test]
fn error_text_without_error_draws_nothing() {
    let mut h = error(testing::normal_file());
    h.run();
    assert!(texts(&h).is_empty());
}

#[test]
fn error_text_permission_help() {
    use error_text::{Os, permission_help};
    assert_eq!(
        permission_help(&FaultKind::NoCameraPermission, Os::Mac),
        Some(labels::HELP_CAMERA_MAC)
    );
    assert_eq!(
        permission_help(&FaultKind::NoCameraPermission, Os::Windows),
        Some(labels::HELP_CAMERA_WINDOWS)
    );
    assert_eq!(
        permission_help(&FaultKind::NoAudioInputPermission, Os::Mac),
        Some(labels::HELP_AUDIO_INPUT_MAC)
    );
    assert_eq!(
        permission_help(&FaultKind::NoAudioInputPermission, Os::Windows),
        Some(labels::HELP_AUDIO_INPUT_WINDOWS)
    );
    for os in [Os::Mac, Os::Windows] {
        for kind in [
            FaultKind::CannotPlayThisFile,
            FaultKind::FileNotFound,
            FaultKind::CannotReadFile,
            FaultKind::CameraDisconnected,
        ] {
            assert_eq!(permission_help(&kind, os), None);
        }
    }
    // The two OSes name the system setting differently, and each line says where to go.
    assert!(
        labels::HELP_CAMERA_MAC.contains("System Settings")
            && !labels::HELP_CAMERA_WINDOWS.contains("System")
    );
    assert!(
        labels::HELP_AUDIO_INPUT_MAC.contains("Microphone")
            && labels::HELP_AUDIO_INPUT_WINDOWS.contains("Microphone")
    );

    // Drawn for the OS that runs the test.
    let mut h = error(failed(
        FaultKind::NoCameraPermission,
        "The system denied access.",
    ));
    h.run();
    let expected = permission_help(&FaultKind::NoCameraPermission, Os::current()).unwrap();
    assert!(texts(&h).contains(&expected.to_string()));
    let mut h = error(failed(
        FaultKind::FileNotFound,
        "The file is not at this path.",
    ));
    h.run();
    assert!(!texts(&h).iter().any(|t| t.contains("Settings")));
}

#[test]
fn error_text_is_at_least_twice_the_old_size() {
    let mut h = error(failed(
        FaultKind::FileNotFound,
        "The file is not at this path.",
    ));
    h.run();
    let label = Fault::new(FaultKind::FileNotFound).label();
    let size = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.galley.job.sections[0].format.font_id.size)
            }
            _ => None,
        })
        .expect("the label is painted");
    assert!(size >= 2.0 * theme::LABEL.size, "{size}");
    // It still fits the picture area.
    let picture = Regions::of(window()).picture;
    for (t, r) in text_rects(&h) {
        assert!(picture.contains_rect(r), "{t}");
    }
}
