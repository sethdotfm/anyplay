mod common;

use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::*;
use anyplay_ui::panels::{error_text, settings};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Key, Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn window() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))
}

fn sheet<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(
        vm,
        SIZE,
        |r: &Regions| r.top_bar.union(r.right).union(r.transport),
        settings::show,
    )
}

fn open_model() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.settings_open = true;
    vm.settings = Settings {
        play_on_open: false,
        hardware_decode: true,
        display_color_correction: false,
        audio_output: Selector {
            options: vec![
                "System default".into(),
                "Speakers".into(),
                "Headphones".into(),
            ],
            selected: Some(0),
        },
        ..Settings::default()
    };
    vm
}

fn press(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

#[test]
fn settings_hidden_when_closed() {
    let mut h = sheet(testing::normal_file());
    h.run();
    assert!(texts(&h).is_empty());
    h.key_press(Key::Escape);
    h.run();
    assert!(
        h.state().actions.is_empty(),
        "Escape does something with no sheet open"
    );
}

#[test]
fn settings_shows_four() {
    let mut h = sheet(open_model());
    h.run();
    let all = texts(&h);
    for name in [
        labels::PLAY_ON_OPEN,
        labels::HARDWARE_DECODE,
        labels::DISPLAY_COLOR_CORRECTION,
        labels::AUDIO_OUTPUT,
    ] {
        assert!(all.contains(&name.to_string()), "{name}: {all:?}");
    }
    let l = settings::layout(window());
    // Current values: the toggles show ON, selected, or OFF.
    let value = |i: usize| {
        let r = l.controls[i];
        let shown = text_rects(&h)
            .into_iter()
            .find(|(t, tr)| (t == labels::ON || t == labels::OFF) && r.contains_rect(*tr))
            .map(|(t, _)| t);
        let selected = strokes_at(&h, r).contains(&theme::SELECT_CYAN);
        (shown, selected)
    };
    assert_eq!(value(0), (Some(labels::OFF.to_string()), false));
    assert_eq!(value(1), (Some(labels::ON.to_string()), true));
    assert_eq!(value(2), (Some(labels::OFF.to_string()), false));
    assert!(
        all.contains(&"System default".to_string()),
        "audio output value: {all:?}"
    );
    // Everything sits inside the sheet, and rows are the default button height.
    for r in l.controls {
        assert!(l.sheet.contains_rect(r));
        assert_eq!(r.height(), theme::BUTTON_HEIGHT);
    }
    assert_eq!(fills_at(&h, l.sheet), [theme::PANEL]);
}

#[test]
fn settings_toggle_returns_action() {
    let l = settings::layout(window());
    let mut h = sheet(open_model());
    h.run();
    press(&mut h, l.controls[0].center());
    press(&mut h, l.controls[1].center());
    press(&mut h, l.controls[2].center());
    assert_eq!(
        h.state().actions,
        [
            Action::SetSetting(Setting::PlayOnOpen(true)),
            Action::SetSetting(Setting::HardwareDecode(false)),
            Action::SetSetting(Setting::DisplayColorCorrection(true)),
        ]
    );
}

#[test]
fn settings_audio_output_returns_action() {
    let l = settings::layout(window());
    let mut h = sheet(open_model());
    h.run();
    assert!(
        h.query_by_label("Headphones").is_none(),
        "the list starts closed"
    );
    press(&mut h, l.controls[3].center());
    assert!(
        h.state().actions.is_empty(),
        "opening the list is view state"
    );
    assert!(h.query_by_label("Speakers").is_some());
    h.get_by_label("Headphones").click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::AudioOutput(2))]
    );
    assert!(!h.state().view.settings_audio_open);
}

#[test]
fn settings_sheet_sets_alpha_background() {
    let l = settings::layout(window());
    let row = l.rows[4];
    let control = l.controls[4];
    assert!(l.sheet.contains_rect(row) && row.contains_rect(control));
    assert_eq!(control.height(), theme::BUTTON_HEIGHT);
    assert!(row.top() >= l.rows[3].bottom(), "below AUDIO OUTPUT");

    let mut h = sheet(open_model());
    h.run();
    let shown = |h: &Harness<Panel>, r: Rect| -> Vec<String> {
        text_rects(h)
            .into_iter()
            .filter(|(_, tr)| r.contains_rect(*tr))
            .map(|(t, _)| t)
            .collect()
    };
    assert!(shown(&h, row).contains(&labels::ALPHA_BACKGROUND.to_string()));
    // The default is the checkerboard, and the list starts closed.
    assert_eq!(shown(&h, control), [labels::CHECKERBOARD]);
    assert!(h.query_by_label(labels::WHITE).is_none());

    press(&mut h, control.center());
    assert!(
        h.state().actions.is_empty(),
        "opening the list is view state"
    );
    assert!(h.state().view.settings_alpha_open);
    for choice in AlphaBackground::ALL {
        // The current value is on the control and in the list.
        let n = h.query_all_by_label(choice.label()).count();
        let want = if choice == AlphaBackground::Checkerboard {
            2
        } else {
            1
        };
        assert_eq!(n, want, "{choice:?}");
    }
    h.get_by_label(labels::WHITE).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::AlphaBackground(
            AlphaBackground::White
        ))]
    );
    assert!(
        !h.state().view.settings_alpha_open,
        "a choice closes the list"
    );

    // Each value shows on the control. GRAY is the American spelling of the UI text.
    for choice in AlphaBackground::ALL {
        let mut vm = open_model();
        vm.settings.alpha_background = choice;
        let mut h = sheet(vm);
        h.run();
        assert_eq!(shown(&h, control), [choice.label()], "{choice:?}");
    }
    assert_eq!(AlphaBackground::Gray.label(), "GRAY");

    // One list at a time: opening the audio list closes the alpha list. (The open audio list
    // covers the ALPHA BACKGROUND control, so the other order cannot happen.)
    let mut h = sheet(open_model());
    h.run();
    press(&mut h, control.center());
    press(&mut h, l.controls[3].center());
    assert!(h.state().view.settings_audio_open);
    assert!(!h.state().view.settings_alpha_open);
    press(&mut h, l.controls[3].center());
    press(&mut h, control.center());
    assert!(h.state().view.settings_alpha_open);
    assert!(!h.state().view.settings_audio_open);
    // Closing the sheet forgets the open list.
    let mut vm = open_model();
    vm.settings_open = false;
    h.state_mut().vm = vm;
    h.run();
    assert!(!h.state().view.settings_alpha_open);
}

#[test]
fn settings_close_with_escape() {
    let mut h = sheet(open_model());
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().actions, [Action::HideSettings]);

    let mut h = sheet(open_model());
    h.run();
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::HideSettings]);
}

#[test]
fn settings_hwdec_note() {
    let mut h = sheet(open_model());
    h.run();
    let l = settings::layout(window());
    let (_, r) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::HWDEC_NOTE)
        .expect("no note");
    // Right under the HARDWARE DECODE row, above the next row.
    assert!(
        r.top() >= l.rows[1].bottom() && r.bottom() <= l.rows[2].top(),
        "{r:?}"
    );
}

#[test]
fn settings_sheet_is_modal() {
    // A press outside the sheet does not reach a button beneath it.
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_accessibility_check(false)
        .with_context_setup(|c| {
            theme::apply(c);
            anyplay_ui::fonts::install(c);
        })
        .build_ui_state(
            |ui, state: &mut (ViewState, Vec<Action>, u32)| {
                let vm = open_model();
                let mut out = Vec::new();
                {
                    let mut cx = anyplay_ui::shell::Cx::new(&vm, &mut state.0, &mut out);
                    let under = Rect::from_min_size(Pos2::new(20.0, 20.0), vec2(160.0, 48.0));
                    let b = anyplay_ui::widgets::at(ui, under, |ui| {
                        anyplay_ui::widgets::button::Button::new(labels::PLAY).show(ui)
                    });
                    state.2 += u32::from(b.pressed);
                    settings::show(ui, &mut cx, ui.ctx().content_rect());
                }
                state.1.extend(out);
            },
            (ViewState::default(), Vec::new(), 0),
        );
    h.run();
    let p = Pos2::new(60.0, 40.0);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    assert_eq!(h.state().2, 0, "a press went through the sheet");
}

use anyplay_ui::shell::ViewState;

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
        assert_eq!(text_color(&h, &label), Some(theme::WARNING_RED), "{label}");
        assert_eq!(
            text_color(&h, reason),
            Some(theme::TEXT_SECONDARY),
            "{label}"
        );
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
