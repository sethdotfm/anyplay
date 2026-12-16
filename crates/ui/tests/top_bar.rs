mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{fault_strip, top_bar};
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
fn fault_strip_no_faults() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    let r = h.get_by_label(labels::NO_FAULTS).rect();
    assert_eq!(r.height(), theme::ANNUNCIATOR_HEIGHT);
    assert_eq!(fills_at(&h, r), [theme::WINDOW]);
    assert_eq!(
        text_color(&h, labels::NO_FAULTS),
        Some(theme::TEXT_DISABLED)
    );
    let bar_rect = anyplay_ui::shell::Regions::of(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(W1440[0], W1440[1]),
    ))
    .top_bar;
    assert!(
        !fill_colors_in(&h, bar_rect).into_iter().any(is_state_color),
        "colored pixel token in a normal bar"
    );
    // Pressing it does nothing.
    h.get_by_label(labels::NO_FAULTS).click();
    h.run();
    assert!(h.state().actions.is_empty());
}

fn faults(kinds: Vec<Fault>) -> ViewModel {
    ViewModel {
        faults: kinds,
        ..testing::faulty_file()
    }
}

#[test]
fn fault_strip_order() {
    let list = vec![
        Fault::new(FaultKind::ChNoSignal(7)),
        Fault::at(FaultKind::ChClip(2), 31.5),
        Fault::new(FaultKind::ColorAssumed),
        Fault::at(FaultKind::DecodeError, 40.0),
    ];
    let order: Vec<String> = fault_strip::ordered(&list)
        .iter()
        .map(|f| f.label())
        .collect();
    assert_eq!(
        order,
        [
            "CH 2 CLIP",
            "DECODE ERROR",
            "CH 7 NO SIGNAL",
            "COLOR ASSUMED"
        ]
    );

    // Wide enough for all four next to the settings.
    let mut h = bar(faults(list), W1920);
    h.run();
    let xs: Vec<f32> = [
        "CH 2 CLIP",
        "DECODE ERROR",
        "CH 7 NO SIGNAL",
        "COLOR ASSUMED",
    ]
    .iter()
    .map(|l| h.get_by_label(l).rect().left())
    .collect();
    assert!(
        xs.windows(2).all(|w| w[0] < w[1]),
        "annunciators are not left to right in order: {xs:?}"
    );
}

#[test]
fn fault_strip_labels() {
    let mut h = bar(testing::faulty_file(), W1440);
    h.run();
    let clip = h.get_by_label("CH 2 CLIP").rect();
    assert_eq!(fills_at(&h, clip), [theme::WARNING_RED]);
    assert_eq!(text_color(&h, "CH 2 CLIP"), Some(theme::ON_WARNING));
    let quiet = h.get_by_label("CH 7 NO SIGNAL").rect();
    assert_eq!(fills_at(&h, quiet), [theme::CAUTION_AMBER]);
    assert_eq!(text_color(&h, "CH 7 NO SIGNAL"), Some(theme::ON_CAUTION));
    assert_eq!(clip.height(), theme::ANNUNCIATOR_HEIGHT);
}

#[test]
fn fault_strip_press_seeks() {
    let mut h = bar(testing::faulty_file(), W1440);
    h.get_by_label("CH 2 CLIP").click();
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(31.5)]);
    // A caution with no evidence does nothing.
    h.get_by_label("CH 7 NO SIGNAL").click();
    h.run();
    assert_eq!(h.state().actions.len(), 1);
}

#[test]
fn fault_strip_press_opens_tab() {
    let mut vm = testing::faulty_file();
    vm.faults.push(Fault::new(FaultKind::ColorAssumed));
    // Wide enough for three annunciators next to the settings.
    let mut h = bar(vm, W1920);
    h.get_by_label("COLOR ASSUMED").click();
    h.run();
    assert_eq!(h.state().actions, [Action::ShowTab(Tab::Color)]);
    assert_eq!(h.state().view.tab, Tab::Color);
}

fn many_faults() -> Vec<Fault> {
    let mut v: Vec<Fault> = (1..=6)
        .map(|n| Fault::at(FaultKind::ChClip(n), n as f64))
        .collect();
    v.extend((7..=12).map(|n| Fault::new(FaultKind::ChNoSignal(n))));
    v.push(Fault::new(FaultKind::ColorAssumed));
    v
}

#[test]
fn fault_strip_plan_unit() {
    let widths = [100.0, 100.0, 100.0];
    let more = |_n: usize| 80.0;
    assert_eq!(
        fault_strip::plan(&widths, more, 400.0),
        fault_strip::Plan {
            shown: 3,
            hidden: 0
        }
    );
    // 100 + 8 + 100 + 8 + 80 = 296 fits two and the MORE tag.
    assert_eq!(
        fault_strip::plan(&widths, more, 300.0),
        fault_strip::Plan {
            shown: 2,
            hidden: 1
        }
    );
    assert_eq!(
        fault_strip::plan(&widths, more, 100.0),
        fault_strip::Plan {
            shown: 0,
            hidden: 3
        }
    );
    assert_eq!(
        fault_strip::plan(&[], more, 0.0),
        fault_strip::Plan {
            shown: 0,
            hidden: 0
        }
    );
}

#[test]
fn fault_strip_overflow() {
    let total = many_faults().len();
    let mut h = bar(faults(many_faults()), W1280);
    h.run();
    let ordered: Vec<String> = fault_strip::ordered(&many_faults())
        .iter()
        .map(|f| f.label())
        .collect();
    let shown: Vec<&String> = ordered
        .iter()
        .filter(|l| h.query_by_label(l).is_some())
        .collect();
    assert!(
        !shown.is_empty() && shown.len() < total,
        "expected a partial strip, got {}",
        shown.len()
    );
    // The shown ones are the first in order, and the last annunciator is "+n MORE".
    assert_eq!(shown, ordered.iter().take(shown.len()).collect::<Vec<_>>());
    let more = labels::more(total - shown.len());
    let more_rect = h.get_by_label(&more).rect();
    for l in &shown {
        assert!(h.get_by_label(l).rect().right() < more_rect.left());
    }
    // Nothing runs into OPTIONS.
    assert!(more_rect.right() < h.get_by_label(labels::OPTIONS).rect().left());
    // The tag has the highest level among the hidden faults: here only cautions are hidden.
    assert_eq!(fills_at(&h, more_rect), [theme::CAUTION_AMBER]);

    // A press shows the full list, and a press on a hidden fault goes to its evidence.
    let hidden = &ordered[shown.len()];
    assert!(h.query_by_label(hidden).is_none());
    h.get_by_label(&more).click();
    h.run();
    assert!(h.query_by_label(hidden).is_some(), "full list did not open");
    let last = ordered.last().unwrap();
    h.get_by_label(last).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ShowTab(Tab::Color)]);
    assert!(!h.state().view.fault_list_open);
}

#[test]
fn fault_strip_wider_window_fits_more() {
    let count = |size| {
        let mut h = bar(faults(many_faults()), size);
        h.run();
        fault_strip::ordered(&many_faults())
            .iter()
            .filter(|f| h.query_by_label(&f.label()).is_some())
            .count()
    };
    // Both widths show the settings in the bar, so only the window width differs.
    assert!(count(W1920) > count(W1440));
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
        labels::NO_FAULTS.into(),
        labels::PLAY_ON_OPEN.into(),
        labels::HARDWARE_DECODE.into(),
        labels::COLOR_CORRECTION.into(),
        labels::SYSTEM_DEVICE.into(),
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
fn top_bar_long_name_does_not_cover_the_strip() {
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + ".mov";
    let mut h = bar(vm, W1280);
    h.run();
    let first_annunciator = h.get_by_label("CH 2 CLIP").rect();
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
        name.right() <= first_annunciator.left(),
        "name {name:?} runs under {first_annunciator:?}"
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
    // A long name and summary with one annunciator: both show whole, there is room.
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
    let strip = h.get_by_label(labels::COLOR_ASSUMED).rect();
    assert!(summary.right() <= strip.left());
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
    // In ticket order, then AUDIO OUTPUT, then CLOSE.
    xs.push(audio.left());
    xs.push(close.left());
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
    assert!(
        h.query_by_label(&long).is_none(),
        "the long name is not cut"
    );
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
    let mut parts: Vec<(String, egui::Rect)> =
        [labels::OPEN, labels::CLOSE, labels::OPTIONS, audio]
            .into_iter()
            .chain(TOGGLES)
            .filter_map(|l| h.query_by_label(l).map(|n| (l.to_string(), n.rect())))
            .collect();
    parts.extend(
        text_rects(h)
            .into_iter()
            .filter(|(t, _)| t == "sample.mov" || t.starts_with("MOV,") || t == labels::NO_FAULTS),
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

    // A press elsewhere closes OPTIONS.
    press_at(&mut h, egui::pos2(700.0, 400.0));
    assert!(h.query_by_label(labels::PLAY_ON_OPEN).is_none());
    assert_eq!(h.state().actions.len(), 3);

    // At every width from the minimum up, the parts of the bar never overlap and stay in it.
    for w in (1280..=2560).step_by(16) {
        let size = [w as f32, 900.0];
        let mut h = bar(devices_model(), size);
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
