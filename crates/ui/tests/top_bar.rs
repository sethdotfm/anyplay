mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];
const W1920: [f32; 2] = [1920.0, 1080.0];

fn bar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.top_bar, top_bar::show)
}

fn is_state_color(c: egui::Color32) -> bool {
    [theme::CAUTION_AMBER, theme::WARNING_RED, theme::SELECT_CYAN].contains(&c)
}

#[test]
fn top_bar_has_no_fault_strip() {
    let mut vm = testing::faulty_file();
    vm.faults.push(Fault::new(FaultKind::ColorAssumed));
    let alarms: Vec<String> = vm.faults.iter().map(|f| f.label()).collect();
    for (vm, size) in [
        (vm.clone(), W1440),
        (vm, W1280),
        (testing::normal_file(), W1440),
    ] {
        let mut h = bar(vm, size);
        h.run();
        let painted = texts(&h);
        for label in alarms.iter().map(String::as_str).chain(["NO FAULTS"]) {
            assert!(
                !painted.iter().any(|t| t == label),
                "{label} in the top bar: {painted:?}"
            );
            assert!(h.query_by_label(label).is_none(), "{label} in the top bar");
        }
        assert!(!painted.iter().any(|t| t.contains("MORE")), "{painted:?}");
        let bar_rect = anyplay_ui::shell::Regions::of(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size[0], size[1]),
        ))
        .top_bar;
        assert!(
            !fill_colors_in(&h, bar_rect).into_iter().any(is_state_color),
            "state color in the top bar"
        );
    }
}

#[test]
fn top_bar_open_menu() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(
        h.query_by_label(labels::CAMERA).is_none(),
        "menu is open at start"
    );
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label(labels::FILE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::OpenFileDialog]);
    assert!(
        h.query_by_label(labels::CAMERA).is_none(),
        "menu stays open after a choice"
    );

    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label(labels::CAMERA).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::OpenFileDialog, Action::OpenCamera]
    );

    // A press elsewhere closes the menu with no action.
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.hover_at(egui::pos2(700.0, 400.0));
    h.drag_at(egui::pos2(700.0, 400.0));
    h.run();
    h.drop_at(egui::pos2(700.0, 400.0));
    h.run();
    assert!(h.query_by_label(labels::CAMERA).is_none());
    assert_eq!(h.state().actions.len(), 2);
}

#[test]
fn top_bar_close() {
    let mut h = bar(testing::normal_file(), W1440);
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::Close]);

    // Empty state: CLOSE is disabled.
    let mut h = bar(testing::empty(), W1440);
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert!(
        h.state().actions.is_empty(),
        "CLOSE fired in the Empty state"
    );
    assert_eq!(text_color(&h, labels::CLOSE), Some(theme::TEXT_DISABLED));
}

#[test]
fn top_bar_summary_waits_for_probe() {
    let mut vm = testing::normal_file();
    vm.top_bar.summary = None;
    let mut h = bar(vm, W1440);
    h.run();
    let mut painted = texts(&h);
    painted.sort();
    let mut expected = vec![
        labels::OPEN.to_string(),
        "sample.mov".into(),
        labels::PLAY_ON_OPEN.into(),
        labels::HARDWARE_DECODE.into(),
        labels::COLOR_CORRECTION.into(),
        labels::SYSTEM_DEVICE.into(),
        labels::CHECKERBOARD.into(),
        labels::CLOSE.into(),
    ];
    expected.sort();
    assert_eq!(
        painted, expected,
        "text in the bar before the header probe returns"
    );

    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(texts(&h).contains(&"MOV, 00:02:00, 1.2 GB".to_string()));
}

#[test]
fn top_bar_long_name_does_not_cover_settings() {
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + ".mov";
    let mut h = bar(vm, W1280);
    h.run();
    let settings = h.get_by_label(labels::OPTIONS).rect();
    let name = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text().contains("a-very-long") => {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("name not painted");
    assert!(
        name.right() <= settings.left(),
        "name {name:?} runs under {settings:?}"
    );
}

#[test]
fn top_bar_hover_name_shows_path() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    let r = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "sample.mov" => {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
        .unwrap();
    h.hover_at(r.center());
    h.run_steps(15);
    assert!(h.query_by_label("/synthetic/sample.mov").is_some());
}

#[test]
fn bundled_fonts_have_the_ellipsis_that_cut_text_uses() {
    let ctx = egui::Context::default();
    fonts::install(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    for weight in [fonts::REGULAR, fonts::SEMIBOLD] {
        let id = egui::FontId::new(14.0, fonts::family(theme::Face::Next, weight));
        assert!(
            ctx.fonts_mut(|f| f.has_glyph(&id, '\u{2026}')),
            "no ellipsis at weight {weight}"
        );
    }
}

fn painted_rect(h: &Harness<'_, Panel>, text: &str) -> egui::Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not painted: {:?}", texts(h)))
        .1
}

#[test]
fn top_bar_name_and_summary_use_the_free_width() {
    // A long name and summary with an alarm: both show whole, the alarm is not in the bar.
    let mut vm = testing::faulty_file();
    vm.faults = vec![Fault::new(FaultKind::ColorAssumed)];
    vm.top_bar.name = "h264_untagged_long_name.mp4".into();
    vm.top_bar.summary = Some("QuickTime / MOV \u{b7} 00:00:05 \u{b7} 209.2 KB".into());
    let mut h = bar(vm.clone(), W1920);
    h.run();
    let shown = texts(&h);
    assert!(shown.contains(&vm.top_bar.name), "{shown:?}");
    assert!(
        shown.contains(vm.top_bar.summary.as_ref().unwrap()),
        "{shown:?}"
    );
    let summary = painted_rect(&h, vm.top_bar.summary.as_ref().unwrap());
    let settings = h.get_by_label(labels::PLAY_ON_OPEN).rect();
    assert!(summary.right() <= settings.left());
}

#[test]
fn top_bar_elides_the_middle_of_a_name_that_does_not_fit() {
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + "final.mov";
    let mut h = bar(vm, W1280);
    h.run();
    let name = texts(&h)
        .into_iter()
        .find(|t| t.contains("a-very-long"))
        .expect("name painted");
    assert!(name.contains('\u{2026}'), "{name}");
    // The extension stays visible.
    assert!(name.ends_with(".mov"), "{name}");
}

fn devices_model() -> ViewModel {
    let mut vm = testing::normal_file();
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
            selected: Some(1),
        },
        ..Settings::default()
    };
    vm
}

const TOGGLES: [&str; 3] = [
    labels::PLAY_ON_OPEN,
    labels::HARDWARE_DECODE,
    labels::COLOR_CORRECTION,
];

fn press_at(h: &mut Harness<Panel>, p: egui::Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

#[test]
fn top_bar_has_setting_toggles() {
    let mut h = bar(devices_model(), W1440);
    h.run();
    let open = h.get_by_label(labels::OPEN).rect();
    let close = h.get_by_label(labels::CLOSE).rect();
    let name = painted_rect(&h, "sample.mov");
    let audio = h.get_by_label("Speakers").rect();
    let mut xs = Vec::new();
    for t in TOGGLES {
        let r = h.get_by_label(t).rect();
        assert_eq!(r.height(), theme::BUTTON_COMPACT_HEIGHT, "{t}");
        assert!(r.left() > name.right() && r.right() < close.left(), "{t}");
        assert!(r.left() > open.right(), "{t}");
        xs.push(r.left());
    }
    // In ticket order, then AUDIO OUTPUT, ALPHA BACKGROUND and CLOSE.
    let alpha = h.get_by_label(labels::CHECKERBOARD).rect();
    xs.push(audio.left());
    xs.push(alpha.left());
    xs.push(close.left());
    assert_eq!(alpha.height(), theme::BUTTON_COMPACT_HEIGHT);
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
    assert_eq!(audio.width(), theme::BUTTON_AUDIO_OUTPUT_WIDTH);
    assert_eq!(audio.height(), theme::BUTTON_COMPACT_HEIGHT);

    // A setting that is on is selected: cyan text and border. Off stays grey.
    assert_eq!(
        text_color(&h, labels::HARDWARE_DECODE),
        Some(theme::SELECT_CYAN)
    );
    let hw = h.get_by_label(labels::HARDWARE_DECODE).rect();
    assert!(strokes_at(&h, hw).contains(&theme::SELECT_CYAN));
    for t in [labels::PLAY_ON_OPEN, labels::COLOR_CORRECTION] {
        assert_eq!(text_color(&h, t), Some(theme::TEXT_PRIMARY), "{t}");
        let r = h.get_by_label(t).rect();
        assert!(!strokes_at(&h, r).contains(&theme::SELECT_CYAN), "{t}");
    }
    assert!(h.query_by_label(labels::OPTIONS).is_none());

    // Hover says what each control is for.
    h.hover_at(hw.center());
    h.run_steps(15);
    assert!(h.query_by_label(labels::HWDEC_NOTE).is_some());
    h.hover_at(audio.center());
    h.run_steps(15);
    assert!(h.query_by_label(labels::AUDIO_OUTPUT).is_some());
    h.hover_at(alpha.center());
    h.run_steps(15);
    assert!(h.query_by_label(labels::ALPHA_BACKGROUND).is_some());

    // No device chosen: the button names the system device.
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(h.query_by_label(labels::SYSTEM_DEVICE).is_some());
}

#[test]
fn toggle_sends_set_setting() {
    use anyplay_ui::action::Setting;
    let mut h = bar(devices_model(), W1440);
    h.run();
    for t in TOGGLES {
        let p = h.get_by_label(t).rect().center();
        press_at(&mut h, p);
    }
    assert_eq!(
        h.state().actions,
        [
            Action::SetSetting(Setting::PlayOnOpen(true)),
            Action::SetSetting(Setting::HardwareDecode(false)),
            Action::SetSetting(Setting::DisplayColorCorrection(true)),
        ]
    );

    // The settings work with no file open.
    let mut vm = devices_model();
    vm.session = Session::Empty;
    vm.top_bar = TopBar::default();
    let mut h = bar(vm, W1440);
    h.run();
    let p = h.get_by_label(labels::PLAY_ON_OPEN).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::PlayOnOpen(true))]
    );
}

#[test]
fn audio_output_menu_lists_devices() {
    use anyplay_ui::action::Setting;
    let mut h = bar(devices_model(), W1440);
    h.run();
    assert!(
        h.query_by_label("Headphones").is_none(),
        "the menu starts closed"
    );
    let p = h.get_by_label("Speakers").rect().center();
    press_at(&mut h, p);
    // Opening the menu reads the device list again.
    assert_eq!(h.state().actions, [Action::RefreshAudioOutputs]);
    assert!(h.query_by_label("System default").is_some());
    assert!(h.query_by_label("Headphones").is_some());
    let p = h.get_by_label("Headphones").rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [
            Action::RefreshAudioOutputs,
            Action::SetSetting(Setting::AudioOutput(2))
        ]
    );
    assert!(h.query_by_label("Headphones").is_none(), "menu stays open");

    // A press elsewhere closes it with no choice.
    let p = h.get_by_label("Speakers").rect().center();
    press_at(&mut h, p);
    press_at(&mut h, egui::pos2(700.0, 400.0));
    assert!(h.query_by_label("Headphones").is_none());
    assert_eq!(h.state().actions.len(), 3);

    // A long device name is cut in the middle and keeps the button's width.
    let long = "USB Audio Interface with a very long product name, output 3 and 4".to_string();
    let mut vm = devices_model();
    vm.settings.audio_output.options[1] = long.clone();
    let mut h = bar(vm, W1440);
    h.run();
    assert!(!texts(&h).contains(&long), "the long name is not cut");
    let shown = texts(&h)
        .into_iter()
        .find(|t| t.starts_with("USB Audio"))
        .expect("device name painted");
    assert!(
        shown.contains('\u{2026}') && shown.ends_with('4'),
        "{shown}"
    );
    let r = painted_rect(&h, &shown);
    assert!(r.width() <= theme::BUTTON_AUDIO_OUTPUT_WIDTH - 2.0 * theme::BUTTON_COMPACT_PAD_X);
}

/// Every control and text of the top bar, for the overlap checks.
fn bar_parts(h: &Harness<'_, Panel>, audio: &str) -> Vec<(String, egui::Rect)> {
    let mut parts: Vec<(String, egui::Rect)> = [
        labels::OPEN,
        labels::CLOSE,
        labels::OPTIONS,
        labels::CHECKERBOARD,
        audio,
    ]
    .into_iter()
    .chain(TOGGLES)
    .filter_map(|l| h.query_by_label(l).map(|n| (l.to_string(), n.rect())))
    .collect();
    parts.extend(
        text_rects(h)
            .into_iter()
            .filter(|(t, _)| t == "sample.mov" || t.starts_with("MOV,") || t == "0.1.0"),
    );
    parts
}

#[test]
fn narrow_top_bar_folds_into_options_menu() {
    use anyplay_ui::action::Setting;
    // At the minimum window width the settings fold into OPTIONS.
    let mut h = bar(devices_model(), W1280);
    h.run();
    for t in TOGGLES {
        assert!(h.query_by_label(t).is_none(), "{t} shows at 1280");
    }
    assert!(h.query_by_label("Speakers").is_none());
    let options = h.get_by_label(labels::OPTIONS).rect();
    let close = h.get_by_label(labels::CLOSE).rect();
    assert!(options.right() < close.left());
    assert_eq!(options.height(), theme::BUTTON_COMPACT_HEIGHT);

    // OPTIONS holds the same controls. A toggle keeps the menu open.
    press_at(&mut h, options.center());
    assert!(
        h.state().actions.is_empty(),
        "opening the menu is view state"
    );
    assert_eq!(text_color(&h, labels::OPTIONS), Some(theme::SELECT_CYAN));
    for t in TOGGLES {
        let r = h.get_by_label(t).rect();
        assert!(r.top() > options.bottom(), "{t} is not in the menu");
    }
    assert_eq!(
        text_color(&h, labels::HARDWARE_DECODE),
        Some(theme::SELECT_CYAN)
    );
    let p = h.get_by_label(labels::COLOR_CORRECTION).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::DisplayColorCorrection(true))]
    );
    assert!(h.query_by_label(labels::PLAY_ON_OPEN).is_some());

    // AUDIO OUTPUT in the menu opens the device menu.
    let p = h.get_by_label("Speakers").rect().center();
    press_at(&mut h, p);
    let p = h.get_by_label("Headphones").rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions[1..],
        [
            Action::RefreshAudioOutputs,
            Action::SetSetting(Setting::AudioOutput(2))
        ]
    );

    // ALPHA BACKGROUND in the menu opens its list.
    let p = h.get_by_label(labels::CHECKERBOARD).rect().center();
    press_at(&mut h, p);
    let p = h.get_by_label(labels::GRAY).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions[3..],
        [Action::SetSetting(Setting::AlphaBackground(
            AlphaBackground::Gray
        ))]
    );
    assert!(h.query_by_label(labels::GRAY).is_none(), "list stays open");
    assert!(h.query_by_label(labels::PLAY_ON_OPEN).is_some());

    // A press elsewhere closes OPTIONS.
    press_at(&mut h, egui::pos2(700.0, 400.0));
    assert!(h.query_by_label(labels::PLAY_ON_OPEN).is_none());
    assert_eq!(h.state().actions.len(), 4);

    // At every width from the minimum up, the parts of the bar never overlap and stay in it.
    for w in (1280..=2560).step_by(16) {
        let size = [w as f32, 900.0];
        let mut vm = devices_model();
        vm.top_bar.version = "0.1.0".into();
        let mut h = bar(vm, size);
        h.run();
        let parts = bar_parts(&h, "Speakers");
        let folded = h.query_by_label(labels::OPTIONS).is_some();
        let inline = h.query_by_label(labels::PLAY_ON_OPEN).is_some();
        assert!(
            folded != inline,
            "width {w}: folded {folded}, inline {inline}"
        );
        for (i, (a, ra)) in parts.iter().enumerate() {
            assert!(
                ra.left() >= 0.0 && ra.right() <= w as f32,
                "width {w}: {a} {ra:?}"
            );
            for (b, rb) in &parts[i + 1..] {
                assert!(
                    !ra.intersects(*rb),
                    "width {w}: {a} {ra:?} overlaps {b} {rb:?}"
                );
            }
        }
    }
    // Wide windows show the settings in the bar.
    let mut h = bar(devices_model(), W1920);
    h.run();
    assert!(h.query_by_label(labels::OPTIONS).is_none());
}

#[test]
fn settings_sheet_sets_alpha_background() {
    use anyplay_ui::action::Setting;
    // There is no sheet now: ALPHA BACKGROUND is a list button in the top bar.
    let mut h = bar(devices_model(), W1440);
    h.run();
    let control = h.get_by_label(labels::CHECKERBOARD).rect();
    assert_eq!(control.height(), theme::BUTTON_COMPACT_HEIGHT);
    // The default is the checkerboard, and the list starts closed.
    assert!(h.query_by_label(labels::WHITE).is_none());

    press_at(&mut h, control.center());
    assert!(
        h.state().actions.is_empty(),
        "opening the list is view state"
    );
    assert!(h.state().view.alpha_background_open);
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
    let shown = anyplay_ui::widgets::menu::shown(&h.ctx);
    assert_eq!(shown.len(), 1, "the list is the shared menu: {shown:?}");
    let p = h.get_by_label(labels::WHITE).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::AlphaBackground(
            AlphaBackground::White
        ))]
    );
    assert!(
        !h.state().view.alpha_background_open,
        "a choice closes the list"
    );

    // Each value shows on the control, which keeps its width. GRAY is the American spelling.
    for choice in AlphaBackground::ALL {
        let mut vm = devices_model();
        vm.settings.alpha_background = choice;
        let mut h = bar(vm, W1440);
        h.run();
        let r = h.get_by_label(choice.label()).rect();
        assert_eq!(r.width(), control.width(), "{choice:?}");
    }
    assert_eq!(AlphaBackground::Gray.label(), "GRAY");

    // One list at a time.
    let mut h = bar(devices_model(), W1440);
    h.run();
    let audio = h.get_by_label("Speakers").rect();
    press_at(&mut h, control.center());
    press_at(&mut h, audio.center());
    assert!(h.state().view.audio_output_open);
    assert!(!h.state().view.alpha_background_open);
    press_at(&mut h, audio.center());
    press_at(&mut h, control.center());
    assert!(h.state().view.alpha_background_open);
    assert!(!h.state().view.audio_output_open);
}
