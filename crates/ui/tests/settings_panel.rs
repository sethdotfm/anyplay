mod common;

use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, pos2};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];
/// Tall enough that every row shows without a scroll (tests of the scroll are in `settings_scroll`).
const TALL: [f32; 2] = [1440.0, 2400.0];

const NAMES: [&str; 4] = [
    labels::PLAY_ON_OPEN,
    labels::HARDWARE_DECODE,
    labels::ALPHA_BACKGROUND,
    labels::AUDIO_OUTPUT,
];

fn model() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.settings = Settings {
        play_on_open: false,
        hardware_decode: true,
        audio_output: Selector {
            options: vec![
                labels::SYSTEM_DEVICE.into(),
                "Speakers".into(),
                "Headphones".into(),
            ],
            selected: Some(1),
        },
        ..Settings::default()
    };
    vm.top_bar.version = "0.1.0".into();
    vm.top_bar.build = Some(Build {
        commit: "a1b2c3d".into(),
        date: "2026-12-01".into(),
    });
    vm
}

fn bar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.top_bar, top_bar::show)
}

/// The bar with the panel open.
fn open<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = bar(vm, size);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    h
}

/// A press and a release on `p`; the last frame is the release, so its output holds a link press.
fn release_on(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
}

fn press_at(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

fn painted(h: &Harness<'_, Panel>, text: &str) -> Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not painted: {:?}", texts(h)))
        .1
}

/// The `n`th node labeled `label`, left to right then top to bottom.
fn nth(h: &Harness<'_, Panel>, label: &str, n: usize) -> Rect {
    let mut all: Vec<Rect> = h.query_all_by_label(label).map(|n| n.rect()).collect();
    all.sort_by(|a, b| {
        a.top()
            .total_cmp(&b.top())
            .then(a.left().total_cmp(&b.left()))
    });
    all[n]
}

#[test]
fn settings_panel_names_each_setting() {
    let mut h = bar(model(), TALL);
    h.run();
    for name in NAMES {
        assert!(
            !texts(&h).contains(&name.to_string()),
            "{name} shows closed"
        );
    }
    let button = h.get_by_label(labels::SETTINGS).rect();

    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    let shown = texts(&h);
    for name in NAMES {
        assert!(
            shown.contains(&name.to_string()),
            "{name} missing: {shown:?}"
        );
    }
    assert!(shown.contains(&labels::HWDEC_NOTE.to_string()));
    // The name is at the left and the state at the right, one row each, top to bottom.
    let tops: Vec<f32> = NAMES.iter().map(|n| painted(&h, n).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    let off = nth(&h, labels::OFF, 0);
    assert!(painted(&h, labels::PLAY_ON_OPEN).right() < off.left());
    assert!(off.top() < tops[1]);
    // The panel hangs under the button, right-aligned to FULLSCREEN in the corner.
    let corner = h.get_by_label(labels::FULLSCREEN).rect();
    let panel = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) if r.rect.width() == 560.0 && r.fill == theme::SURFACE_OVERLAY => {
                Some(r.rect)
            }
            _ => None,
        })
        .next()
        .expect("a 560 px panel is painted");
    assert!(
        (panel.right() - corner.right()).abs() < 1.0,
        "{panel:?} {corner:?}"
    );
    assert!(panel.top() >= button.bottom());
    // The last line is the build.
    let build = "AnyPlay 0.1.0  \u{2009}  a1b2c3d  \u{2009}  2026-12-01";
    let b = painted(&h, build);
    assert!(b.top() > painted(&h, labels::ALPHA_BACKGROUND).bottom());
    assert!(panel.contains_rect(b));
    assert_eq!(text_color(&h, build), Some(theme::TEXT_MUTED));

    // A build with no git says so.
    let mut vm = model();
    vm.top_bar.build = None;
    let h = open(vm, TALL);
    let unknown = format!(
        "AnyPlay 0.1.0{}{}",
        labels::SEPARATOR,
        labels::UNKNOWN_BUILD
    );
    assert!(texts(&h).contains(&unknown), "{:?}", texts(&h));
}

#[test]
fn switch_shows_off_and_on() {
    let h = open(model(), W1440);
    // Two switches, BOX and OUTLINE, and the two plugin boxes, each with both words.
    assert_eq!(h.query_all_by_label(labels::OFF).count(), 6);
    assert_eq!(h.query_all_by_label(labels::ON).count(), 6);
    for row in 0..2 {
        let off = nth(&h, labels::OFF, row);
        let on = nth(&h, labels::ON, row);
        assert_eq!(off.width(), theme::SETTINGS_SWITCH_SEGMENT_WIDTH);
        assert_eq!(on.width(), theme::SETTINGS_SWITCH_SEGMENT_WIDTH);
        assert_eq!(off.height(), theme::CONTROL_H_SM);
        // Joined: the two segments share an edge, OFF first.
        assert_eq!(off.right(), on.left());
        assert_eq!(off.top(), on.top());
    }

    // A press on the other word flips the setting. A press on the current word does nothing.
    let mut h = open(model(), W1440);
    let on = nth(&h, labels::ON, 0).center();
    press_at(&mut h, on);
    let off = nth(&h, labels::OFF, 1).center();
    press_at(&mut h, off);
    let on = nth(&h, labels::ON, 1).center();
    press_at(&mut h, on);
    assert_eq!(
        h.state().actions,
        [
            Action::SetSetting(Setting::PlayOnOpen(true)),
            Action::SetSetting(Setting::HardwareDecode(false)),
        ]
    );
    assert!(
        h.state().view.settings_open,
        "a change keeps the panel open"
    );

    // ALPHA BACKGROUND is four joined segments.
    let mut h = open(model(), W1440);
    let widths: Vec<f32> = [
        labels::CHECKERBOARD,
        labels::BLACK,
        labels::WHITE,
        labels::GRAY,
    ]
    .iter()
    // WHITE is also a caption TEXT color, lower in the panel.
    .map(|l| nth(&h, l, 0).width())
    .collect();
    assert_eq!(widths, [128.0, 64.0, 64.0, 64.0]);
    let p = h.get_by_label(labels::GRAY).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::AlphaBackground(
            AlphaBackground::Gray
        ))]
    );
}

#[test]
fn ballistics_select_sends_the_choice() {
    let mut h = open(model(), W1440);
    let words = [
        labels::DIGITAL_PEAK,
        labels::VU,
        labels::PPM_I,
        labels::PPM_II,
    ];
    let widths: Vec<f32> = words
        .iter()
        .map(|l| h.get_by_label(l).rect().width())
        .collect();
    assert_eq!(widths, [128.0, 48.0, 72.0, 72.0]);
    let p = h.get_by_label(labels::PPM_II).rect().center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::Ballistics(Ballistics::PpmII))]
    );
}

#[test]
fn selected_segment_uses_latch() {
    let h = open(model(), W1440);
    // PLAY ON OPEN is off, HARDWARE DECODE is on.
    let selected = [
        (nth(&h, labels::OFF, 0), nth(&h, labels::ON, 0)),
        (nth(&h, labels::ON, 1), nth(&h, labels::OFF, 1)),
    ];
    for (yes, no) in selected {
        let fills: Vec<_> = shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.rect.intersects(yes) && r.fill == theme::LATCH => {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(!fills.is_empty(), "no latch fill at {yes:?}");
        assert!(
            !shapes(&h).into_iter().any(|s| matches!(s,
                egui::Shape::Rect(r) if r.rect.center() == no.center() && r.fill == theme::LATCH)),
            "latch fill on the other segment {no:?}"
        );
    }
    // Text: ink on the latch for the chosen words, plain for the others. Never the accent.
    let colors: Vec<_> = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == labels::ON => {
                Some((t.pos.y, t.galley.job.sections[0].format.color))
            }
            _ => None,
        })
        .collect();
    assert_eq!(colors.len(), 6);
    let mut by_row = colors;
    by_row.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(by_row[0].1, theme::TEXT);
    assert_eq!(by_row[1].1, theme::TEXT_ON_LATCH);
    // The default alpha choice is chosen too.
    assert_eq!(
        text_color(&h, labels::CHECKERBOARD),
        Some(theme::TEXT_ON_LATCH)
    );
    assert_eq!(text_color(&h, labels::BLACK), Some(theme::TEXT));
    assert!(
        !shapes(&h).into_iter().any(|s| matches!(s,
            egui::Shape::Rect(r) if r.stroke.color == theme::ACCENT && r.stroke.width > 0.0)),
        "accent border in the panel"
    );
}

#[test]
fn audio_output_list_always_has_system_device() {
    // No device list yet: the list still opens with one row.
    let mut vm = model();
    vm.settings.audio_output = Selector::default();
    let mut h = open(vm, W1440);
    let button = h.get_by_label(labels::SYSTEM_DEVICE).rect();
    assert_eq!(button.width(), 320.0);
    press_at(&mut h, button.center());
    assert_eq!(h.state().actions, [Action::RefreshAudioOutputs]);
    let rows: Vec<Rect> = h
        .query_all_by_label(labels::SYSTEM_DEVICE)
        .map(|n| n.rect())
        .filter(|r| r.top() > button.bottom())
        .collect();
    assert_eq!(rows.len(), 1, "SYSTEM DEVICE row in the list");
    assert_eq!(anyplay_ui::widgets::menu::shown(&h.ctx).len(), 1);
    press_at(&mut h, rows[0].center());
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::SetSetting(Setting::AudioOutput(0)))
    );

    // With devices, SYSTEM DEVICE is the first row and the chosen device is on the button.
    let mut h = open(model(), W1440);
    let button = h.get_by_label("Speakers").rect();
    press_at(&mut h, button.center());
    let ys: Vec<f32> = [labels::SYSTEM_DEVICE, "Speakers", "Headphones"]
        .iter()
        .map(|l| {
            h.query_all_by_label(l)
                .map(|n| n.rect())
                .filter(|r| r.top() > button.bottom())
                .map(|r| r.top())
                .next()
                .unwrap_or_else(|| panic!("{l} not in the list"))
        })
        .collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");

    // A long device name wraps in the 320 px button and the row grows.
    let long = "USB Audio Interface with a very long product name, output 3 and 4";
    let mut vm = model();
    vm.settings.audio_output.options[1] = long.into();
    let h = open(vm, W1440);
    let b = h.get_by_label(long).rect();
    assert_eq!(b.width(), 320.0);
    assert!(b.height() > theme::CONTROL_H_SM, "{b:?}");
}

#[test]
fn top_bar_has_no_setting_controls() {
    assert!(labels::all().all(|(_, t)| t != "OPTIONS"));
    for size in [W1440, W1280, [1920.0, 1080.0]] {
        let mut h = bar(model(), size);
        h.run();
        let painted = texts(&h);
        for name in NAMES.iter().chain(&[
            "Speakers",
            labels::SYSTEM_DEVICE,
            labels::CHECKERBOARD,
            labels::OFF,
            labels::ON,
        ]) {
            assert!(
                h.query_by_label(name).is_none(),
                "{name} in the bar at {size:?}"
            );
            assert!(!painted.iter().any(|t| t == name), "{name} painted");
        }
        // The version left the bar.
        assert!(!painted.iter().any(|t| t.contains("0.1.0")), "{painted:?}");
        // One SETTINGS button, right of CLOSE, at the control height.
        let s = h.get_by_label(labels::SETTINGS).rect();
        let c = h.get_by_label(labels::CLOSE).rect();
        assert!(c.right() < s.left());
        assert_eq!(s.height(), theme::CONTROL_H);
        // Latched while the panel is open.
        assert_ne!(text_color(&h, labels::SETTINGS), Some(theme::TEXT_ON_LATCH));
    }
    let h = open(model(), W1440);
    assert_eq!(text_color(&h, labels::SETTINGS), Some(theme::TEXT_ON_LATCH));
}

#[test]
fn settings_panel_is_the_same_at_1280_and_1440() {
    // Positions relative to the right edge of the window: the panel hangs from the right end.
    let snapshot = |size: [f32; 2]| {
        let h = open(model(), size);
        let mut v: Vec<(String, f32, f32, f32, f32)> = text_rects(&h)
            .into_iter()
            .filter(|(t, _)| {
                NAMES.contains(&t.as_str())
                    || [
                        labels::HWDEC_NOTE,
                        labels::OFF,
                        labels::ON,
                        labels::CHECKERBOARD,
                        "Speakers",
                    ]
                    .contains(&t.as_str())
                    || t.starts_with("AnyPlay")
            })
            .map(|(t, r)| (t, r.left() - size[0], r.top(), r.width(), r.height()))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.total_cmp(&b.2)));
        v
    };
    let a = snapshot(W1280);
    let b = snapshot(W1440);
    assert!(a.len() >= 15, "{a:?}");
    assert_eq!(a, b);
    // No OPTIONS and no fold at either size.
    for size in [W1280, W1440] {
        let h = open(model(), size);
        assert!(h.query_by_label("OPTIONS").is_none());
        assert_eq!(h.query_all_by_label(labels::SETTINGS).count(), 1);
    }
}

#[test]
fn settings_panel_closes_on_escape_outside_and_settings_press() {
    let mut h = open(model(), W1440);
    assert!(h.state().view.settings_open);
    // Esc is one rule in the shell. `tests/escape.rs` drives it with a key press.
    assert!(anyplay_ui::shell::close_topmost(&mut h.state_mut().view));
    h.run();
    assert!(!h.state().view.settings_open, "Esc");
    assert!(h.query_by_label(labels::HARDWARE_DECODE).is_none());

    let mut h = open(model(), W1440);
    press_at(&mut h, pos2(300.0, 500.0));
    assert!(!h.state().view.settings_open, "press outside");
    assert!(h.state().actions.is_empty());

    let mut h = open(model(), W1440);
    let p = h.get_by_label(labels::SETTINGS).rect().center();
    press_at(&mut h, p);
    assert!(!h.state().view.settings_open, "press on SETTINGS");

    // A press inside the panel keeps it open, and an open list closes first on Esc.
    let mut h = open(model(), W1440);
    let p = painted(&h, labels::HARDWARE_DECODE).center();
    press_at(&mut h, p);
    assert!(h.state().view.settings_open);
    let p = h.get_by_label("Speakers").rect().center();
    press_at(&mut h, p);
    assert!(h.state().view.audio_output_open);
    assert!(anyplay_ui::shell::close_topmost(&mut h.state_mut().view));
    h.run();
    assert!(!h.state().view.audio_output_open);
    assert!(h.state().view.settings_open);
}

fn lut_model(name: Option<&str>, slot: Option<usize>, fault: Option<&str>) -> ViewModel {
    let mut vm = model();
    vm.settings.lut = LutView {
        name: name.map(Into::into),
        is_file: name.is_some_and(|n| n.ends_with(".cube")),
        slot,
        fault: fault.map(Into::into),
        ..LutView::default()
    };
    vm
}

#[test]
fn settings_panel_has_a_lut_row() {
    let mut h = open(lut_model(Some("Invert.cube"), None, None), W1440);
    let shown = texts(&h);
    for word in [
        labels::LUT,
        labels::LOAD,
        labels::CLEAR,
        labels::LOG_TO_709,
        labels::S_LOG3,
        labels::LOGC3,
        labels::V_LOG,
        labels::C_LOG3,
        "Invert.cube",
    ] {
        assert!(shown.contains(&word.to_string()), "{word}: {shown:?}");
    }
    // LUT and LOG TO 709 come after ALPHA BACKGROUND and before the build line.
    assert!(painted(&h, labels::LUT).top() > painted(&h, labels::ALPHA_BACKGROUND).top());
    assert!(painted(&h, labels::LOG_TO_709).top() > painted(&h, labels::LUT).top());
    assert!(
        painted(&h, "AnyPlay 0.1.0  \u{2009}  a1b2c3d  \u{2009}  2026-12-01").top()
            > painted(&h, labels::LOG_TO_709).bottom()
    );
    let at = |h: &Harness<Panel>, l: &str| painted(h, l).center();
    let p = at(&h, labels::LOAD);
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::LoadLut]);
    h.state_mut().actions.clear();
    let p = at(&h, labels::CLEAR);
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::ClearLut]);
    h.state_mut().actions.clear();
    let p = at(&h, labels::LOGC3);
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::SetLutSlot(1)]);
}

#[test]
fn settings_panel_clear_waits_for_a_lut_and_the_chosen_transform_is_latched() {
    // No LUT: CLEAR does nothing.
    let mut h = open(lut_model(None, None, None), W1440);
    let p = painted(&h, labels::CLEAR).center();
    press_at(&mut h, p);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    // The chosen transform is latched, and a press on it is no change.
    let mut h = open(lut_model(Some("Invert.cube"), Some(2), None), W1440);
    assert_eq!(text_color(&h, labels::V_LOG), Some(theme::TEXT_ON_LATCH));
    assert_eq!(text_color(&h, labels::S_LOG3), Some(theme::TEXT));
    let p = painted(&h, labels::V_LOG).center();
    press_at(&mut h, p);
    assert!(h.state().actions.is_empty());
}

#[test]
fn settings_panel_shows_the_lut_fault_and_keeps_the_old_name() {
    let reason = "The table has 7 rows. It needs 8.";
    let h = open(lut_model(Some("Old.cube"), None, Some(reason)), W1440);
    let shown = texts(&h);
    assert!(shown.contains(&"Old.cube".to_string()), "{shown:?}");
    let fault = format!("{}. {reason}", labels::BAD_LUT_FILE);
    assert!(shown.contains(&fault), "{shown:?}");
    // A warning has a color and a word: the word is in the text above.
    assert_eq!(text_color(&h, &fault), Some(theme::STATUS_WARN));
    // No fault: no fault line.
    let h = open(lut_model(Some("Old.cube"), None, None), W1440);
    assert!(
        !texts(&h)
            .iter()
            .any(|t| t.starts_with(labels::BAD_LUT_FILE))
    );
}

/// The panel open, for a state with a spinner: it never settles, so the frames are counted.
fn open_spinning<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = bar(vm, size);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run_steps(4);
    h
}

fn with_plugin(state: PluginState, driver_missing: bool) -> ViewModel {
    let mut vm = model();
    vm.settings.decklink = Decklink {
        state,
        driver_missing,
    };
    vm
}

#[test]
fn row_shows_not_installed_installing_installed_and_failed() {
    let cases = [
        (PluginState::NotInstalled, labels::NOT_INSTALLED.to_owned()),
        (PluginState::Installing, labels::INSTALLING.to_owned()),
        (
            PluginState::Installed {
                version: "1.0.0".into(),
            },
            labels::installed("1.0.0"),
        ),
        (
            PluginState::Failed {
                reason: "The checksum of the download is wrong.".into(),
            },
            labels::FAILED.to_owned(),
        ),
    ];
    for (state, word) in cases {
        let spinning = state == PluginState::Installing;
        let h = if spinning {
            open_spinning(with_plugin(state.clone(), false), W1440)
        } else {
            open(with_plugin(state.clone(), false), W1440)
        };
        let shown = texts(&h);
        assert!(
            shown.contains(&labels::INSTALL_DECKLINK_PLUGIN.to_owned()),
            "{shown:?}"
        );
        assert!(
            shown.contains(&word),
            "{state:?}: {word} missing in {shown:?}"
        );
        let on = matches!(
            state,
            PluginState::Installed { .. } | PluginState::Installing
        );
        // The latched segment is the state of the box.
        let chosen = if on { labels::ON } else { labels::OFF };
        assert!(h.query_all_by_label(chosen).count() >= 1);
        if let PluginState::Failed { reason } = &state {
            assert!(shown.contains(reason), "{shown:?}");
            assert_eq!(text_color(&h, labels::FAILED), Some(theme::STATUS_WARN));
        }
    }
}

#[test]
fn row_sends_the_box_as_a_setting() {
    let mut h = open(with_plugin(PluginState::NotInstalled, false), TALL);
    // The third pair of OFF and ON is the plugin row, after the three switches... find it by row.
    let name = painted(&h, labels::INSTALL_DECKLINK_PLUGIN);
    let on = (0..8)
        .map(|n| nth(&h, labels::ON, n))
        .find(|r| (r.center().y - name.center().y).abs() < 20.0)
        .expect("an ON segment in the plugin row");
    press_at(&mut h, on.center());
    assert!(
        h.state()
            .actions
            .contains(&Action::SetSetting(Setting::InstallDecklink(true))),
        "{:?}",
        h.state().actions
    );
}

#[test]
fn row_links_to_blackmagic_when_the_driver_is_missing() {
    let h = open(with_plugin(PluginState::NotInstalled, false), W1440);
    assert!(!texts(&h).contains(&labels::DECKLINK_NO_DRIVER.to_owned()));
    // The driver comes first, so its download link shows even when it is there.
    assert!(h.query_by_label(labels::DECKLINK_LINK).is_some());

    let mut h = open(with_plugin(PluginState::NotInstalled, true), TALL);
    assert!(texts(&h).contains(&labels::DECKLINK_NO_DRIVER.to_owned()));
    let link = h.get_by_label(labels::DECKLINK_LINK).rect();
    release_on(&mut h, link.center());
    let opened: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        opened,
        [labels::BLACKMAGIC_DOWNLOAD_URL.to_owned()],
        "{:?}",
        h.state().actions
    );
    assert!(labels::BLACKMAGIC_DOWNLOAD_URL.starts_with("https://www.blackmagicdesign.com/"));
}

fn with_outputs() -> ViewModel {
    let mut vm = with_plugin(
        PluginState::Installed {
            version: "1.0.0".into(),
        },
        false,
    );
    vm.settings.output = Selector {
        options: vec![
            labels::NO_OUTPUT.into(),
            "DeckLink Duo 2  \u{2009}  1080p 29.97".into(),
            "DeckLink Duo 2  \u{2009}  720p 50".into(),
        ],
        selected: Some(0),
    };
    vm
}

#[test]
fn output_row_shows_only_with_the_plugin_installed() {
    let h = open(with_plugin(PluginState::NotInstalled, false), W1440);
    assert!(!texts(&h).contains(&labels::OUTPUT.to_owned()));
    let h = open(with_outputs(), W1440);
    let shown = texts(&h);
    assert!(shown.contains(&labels::OUTPUT.to_owned()), "{shown:?}");
    assert!(shown.contains(&labels::NO_OUTPUT.to_owned()), "{shown:?}");
}

#[test]
fn output_list_picks_a_card_and_mode() {
    // The plugin rows are the last rows, so the list needs room under them.
    let mut h = open(with_outputs(), TALL);
    let button = painted(&h, labels::NO_OUTPUT).center();
    press_at(&mut h, button);
    assert!(h.state().view.output_open);
    let row = h.get_by_label("DeckLink Duo 2  \u{2009}  720p 50").rect();
    press_at(&mut h, row.center());
    assert!(
        h.state()
            .actions
            .contains(&Action::SetSetting(Setting::Output(2))),
        "{:?}",
        h.state().actions
    );
    assert!(!h.state().view.output_open);
}

fn with_ndi(state: PluginState, runtime_missing: bool) -> ViewModel {
    let mut vm = model();
    vm.settings.ndi = Ndi {
        state,
        runtime_missing,
        by_hand: false,
    };
    vm
}

#[test]
fn ndi_plugin_put_there_by_hand_says_so_and_takes_no_press() {
    let version = "1.1.0".to_owned();
    let mut vm = with_ndi(PluginState::Installed { version }, false);
    vm.settings.ndi.by_hand = true;
    let mut h = open(vm, TALL);
    let shown = texts(&h);
    assert!(shown.contains(&labels::installed("1.1.0")), "{shown:?}");
    assert!(shown.contains(&labels::PLUGIN_BY_HAND.to_owned()));
    let name = painted(&h, labels::INSTALL_NDI_PLUGIN);
    let off = (0..8)
        .map(|n| nth(&h, labels::OFF, n))
        .find(|r| (r.center().y - name.center().y).abs() < 20.0)
        .expect("an OFF segment in the NDI row");
    press_at(&mut h, off.center());
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    // A helper that was named by hand has no known version.
    assert_eq!(labels::installed(""), labels::INSTALLED);
}

#[test]
fn ndi_row_shows_not_installed_installing_installed_and_failed() {
    let cases = [
        (PluginState::NotInstalled, labels::NOT_INSTALLED.to_owned()),
        (PluginState::Installing, labels::INSTALLING.to_owned()),
        (
            PluginState::Installed {
                version: "1.0.0".into(),
            },
            labels::installed("1.0.0"),
        ),
        (
            PluginState::Failed {
                reason: "The download failed: timed out".into(),
            },
            labels::FAILED.to_owned(),
        ),
    ];
    for (state, word) in cases {
        let vm = with_ndi(state.clone(), false);
        let h = if state == PluginState::Installing {
            open_spinning(vm, W1440)
        } else {
            open(vm, W1440)
        };
        let shown = texts(&h);
        assert!(
            shown.contains(&labels::INSTALL_NDI_PLUGIN.to_owned()),
            "{shown:?}"
        );
        // The DeckLink row is NOT INSTALLED, so the word is there at least once more for NDI.
        let count = shown.iter().filter(|t| **t == word).count();
        let want = if state == PluginState::NotInstalled {
            2
        } else {
            1
        };
        assert_eq!(count, want, "{state:?}: {word} in {shown:?}");
        if let PluginState::Failed { reason } = &state {
            assert!(shown.contains(reason), "{shown:?}");
            assert_eq!(text_color(&h, labels::FAILED), Some(theme::STATUS_WARN));
        }
    }
}

#[test]
fn ndi_row_sends_the_box_as_a_setting() {
    let mut h = open(with_ndi(PluginState::NotInstalled, false), TALL);
    let name = painted(&h, labels::INSTALL_NDI_PLUGIN);
    let on = (0..8)
        .map(|n| nth(&h, labels::ON, n))
        .find(|r| (r.center().y - name.center().y).abs() < 20.0)
        .expect("an ON segment in the NDI row");
    press_at(&mut h, on.center());
    assert!(
        h.state()
            .actions
            .contains(&Action::SetSetting(Setting::InstallNdi(true))),
        "{:?}",
        h.state().actions
    );
}

#[test]
fn ndi_row_links_to_ndi_when_the_runtime_is_missing() {
    let h = open(with_ndi(PluginState::NotInstalled, false), W1440);
    assert!(!texts(&h).contains(&labels::NDI_NO_RUNTIME.to_owned()));
    assert!(h.query_by_label(labels::NDI_LINK).is_some());

    // The NDI row is the last one, so the link needs a taller window to be pressed.
    let mut h = open(with_ndi(PluginState::NotInstalled, true), TALL);
    assert!(texts(&h).contains(&labels::NDI_NO_RUNTIME.to_owned()));
    let link = h.get_by_label(labels::NDI_LINK).rect();
    release_on(&mut h, link.center());
    let opened: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(opened, [labels::NDI_DOWNLOAD_URL.to_owned()]);
    assert!(labels::NDI_DOWNLOAD_URL.starts_with("https://ndi.video/"));
}

#[test]
fn ndi_row_shows_the_trademark_line() {
    // The NDI SDK license asks for the line wherever AnyPlay names NDI to the operator.
    for state in [
        PluginState::NotInstalled,
        PluginState::Installed {
            version: "1.0.0".into(),
        },
    ] {
        let h = open(with_ndi(state, false), W1440);
        assert!(
            texts(&h).contains(&labels::NDI_TRADEMARK.to_owned()),
            "{:?}",
            texts(&h)
        );
    }
    assert_eq!(
        labels::NDI_TRADEMARK,
        "NDI\u{ae} is a registered trademark of Vizrt NDI AB."
    );
}

#[test]
fn ndi_format_shows_codec_bandwidth_and_rate() {
    assert_eq!(
        labels::ndi_format(false, 25.0, false, false),
        "NDI  \u{2009}  25 fps  \u{2009}  HIGHEST"
    );
    assert_eq!(
        labels::ndi_format(true, 60000.0 / 1001.0, false, true),
        "NDI HX  \u{2009}  59.94 fps  \u{2009}  LOWEST"
    );
    assert_eq!(
        labels::ndi_format(true, 30000.0 / 1001.0, true, false),
        "NDI HX  \u{2009}  29.97 fps  \u{2009}  INTERLACED  \u{2009}  HIGHEST"
    );
}

#[test]
fn plugin_rows_say_what_they_do_and_what_comes_first() {
    let shown = texts(&open(with_plugin(PluginState::NotInstalled, false), W1440));
    for (head, link) in [
        (labels::DECKLINK_HELP_HEAD, labels::DECKLINK_LINK),
        (labels::NDI_HELP_HEAD, labels::NDI_LINK),
    ] {
        let line = [
            labels::plugin_help_head(head).as_str(),
            link,
            labels::plugin_help_tail().as_str(),
        ]
        .concat();
        assert!(shown.contains(&line), "{line}: {shown:?}");
    }
}

#[test]
fn unpublished_plugin_reads_not_available_and_takes_no_press() {
    let mut h = open(with_plugin(PluginState::NotAvailable, false), W1440);
    let shown = texts(&h);
    assert!(
        shown.contains(&labels::NOT_AVAILABLE.to_owned()),
        "{shown:?}"
    );
    assert!(
        shown.contains(&labels::PLUGIN_NOT_PUBLISHED.to_owned()),
        "{shown:?}"
    );
    let on = h
        .query_all_by_label(labels::ON)
        .map(|n| n.rect())
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("ON");
    h.hover_at(on.center());
    h.run();
    h.drag_at(on.center());
    h.run();
    h.drop_at(on.center());
    h.run();
    assert!(
        !h.state()
            .actions
            .contains(&Action::SetSetting(Setting::InstallDecklink(true))),
        "{:?}",
        h.state().actions
    );
}

#[test]
fn plugin_lines_have_room_and_the_next_row_starts_clear_of_the_button() {
    let h = open(
        with_plugin(PluginState::NotAvailable, false),
        [1440.0, 1400.0],
    );
    let name = painted(&h, labels::INSTALL_DECKLINK_PLUGIN);
    let reason = painted(&h, labels::PLUGIN_NOT_PUBLISHED);
    let button = h.get_by_label(labels::DECKLINK_LINK).rect();
    let next = painted(&h, labels::INSTALL_NDI_PLUGIN);
    // The lines start below the row's own padding, not on the name.
    assert!(
        reason.top() - name.bottom() >= theme::SPACE_4,
        "{name:?} {reason:?}"
    );
    // Space under the link before the next plugin's name.
    assert!(
        next.top() - button.bottom() >= theme::SPACE_6,
        "{button:?} {next:?}"
    );
}

#[test]
fn load_lists_the_lut_folder() {
    let mut vm = lut_model(None, None, None);
    vm.settings.lut.library = vec!["/d/LUTs/A.cube".into(), "/d/LUTs/B.cube".into()];
    let mut h = open(vm, W1440);
    let p = painted(&h, labels::LOAD).center();
    press_at(&mut h, p);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    assert!(h.state().view.lut_menu_open);
    let p = painted(&h, "B.cube").center();
    press_at(&mut h, p);
    assert_eq!(
        h.state().actions,
        [Action::LoadLutFile("/d/LUTs/B.cube".into())]
    );
    assert!(!h.state().view.lut_menu_open);
    assert!(h.state().view.settings_open, "the panel stays open");

    // The last item is the system dialog.
    h.state_mut().actions.clear();
    let p = painted(&h, labels::LOAD).center();
    press_at(&mut h, p);
    let p = painted(&h, labels::OPEN_FILE).center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::LoadLut]);
}

fn with_portable(state: PortableState) -> ViewModel {
    let mut vm = model();
    vm.settings.portable = PortableView {
        state,
        folder: "/Volumes/USB/AnyPlay Data".into(),
    };
    vm
}

#[test]
fn open_help_sends_the_action() {
    let mut h = open(model(), TALL);
    let p = painted(&h, labels::OPEN_HELP).center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::OpenHelp]);
}

#[test]
fn make_portable_sends_the_action_and_the_help_opens_under_it() {
    let mut h = open(with_portable(PortableState::Off), TALL);
    let p = painted(&h, labels::MAKE_PORTABLE).center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::MakePortable]);

    assert!(!texts(&h).iter().any(|t| t == labels::PORTABLE_HELP));
    let mark = painted(&h, labels::HELP_MARK).center();
    press_at(&mut h, mark);
    let help = painted(&h, labels::PORTABLE_HELP);
    assert!(help.top() > mark.y);
    painted(&h, "/Volumes/USB/AnyPlay Data");
    assert_eq!(h.state().actions.len(), 1, "the help changes nothing");
    let mark = painted(&h, labels::HELP_MARK).center();
    press_at(&mut h, mark);
    assert!(!texts(&h).iter().any(|t| t == labels::PORTABLE_HELP));
}

#[test]
fn portable_row_shows_on_failed_or_nothing() {
    let h = open(with_portable(PortableState::On), TALL);
    painted(&h, labels::PORTABLE_SETTINGS);
    painted(&h, "/Volumes/USB/AnyPlay Data");
    assert!(!texts(&h).iter().any(|t| t == labels::MAKE_PORTABLE));

    let reason = "No space left on device (os error 28)";
    let h = open(with_portable(PortableState::Failed(reason.into())), TALL);
    painted(&h, labels::PORTABLE_FAILED);
    assert_eq!(text_color(&h, reason), Some(theme::now().status_warn));
    painted(&h, labels::MAKE_PORTABLE);

    let h = open(model(), TALL);
    assert!(!texts(&h).iter().any(|t| t == labels::PORTABLE_SETTINGS));
}

#[test]
fn portable_help_scrolls_into_view_in_a_short_window() {
    let mut h = open(with_portable(PortableState::Off), W1280);
    h.hover_at(painted(&h, labels::PLAY_ON_OPEN).center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -5000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..60 {
        h.step();
    }
    let mark = painted(&h, labels::HELP_MARK).center();
    assert!(mark.y < W1280[1], "the row is in view first");
    // `press_at` waits for the scroll to end, so this sends the press by hand.
    release_on(&mut h, mark);
    for _ in 0..60 {
        h.step();
    }
    let path = painted(&h, "/Volumes/USB/AnyPlay Data");
    assert!(path.bottom() < W1280[1], "{path:?}");
}

const LONG: &str = "SLog3SGamut3.CineToLC-709_TypeA_v2.cube";

#[test]
fn replace_shows_while_a_lut_is_in_use() {
    let h = open(lut_model(None, None, None), W1440);
    assert!(!texts(&h).contains(&labels::REPLACE.to_string()));
    let h = open(lut_model(Some("S-LOG3"), Some(0), None), W1440);
    assert!(texts(&h).contains(&labels::REPLACE.to_string()));
    // LOAD and CLEAR do not move when it shows, and it stays in the control column.
    let h = open(lut_model(None, None, None), TALL);
    let ends = [labels::LOAD, labels::CLEAR, labels::MORE_MARK];
    // The name under LUT makes the row taller, so only the places across count.
    let across = |h: &Harness<Panel>| ends.map(|l| h.get_by_label(l).rect().x_range());
    let before = across(&h);
    let slot = h.get_by_label(labels::S_LOG3).rect();
    let slots = slot.left()..=slot.right();
    let h = open(lut_model(Some("Invert.cube"), None, None), TALL);
    assert_eq!(before, across(&h));
    for l in [labels::LOAD, labels::REPLACE, labels::MORE_MARK] {
        let r = h.get_by_label(l).rect();
        assert!(
            slots.contains(&r.left()) && slots.contains(&r.right()),
            "{l} {r:?} {slots:?}"
        );
    }
}

#[test]
fn replace_puts_the_loaded_file_in_the_chosen_slot() {
    let mut h = open(lut_model(Some("Invert.cube"), None, None), TALL);
    let p = painted(&h, labels::REPLACE).center();
    press_at(&mut h, p);
    assert!(h.state().view.lut_replace_open);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    // Every slot is a built-in: there is nothing to reset.
    assert!(!texts(&h).contains(&labels::RESET_ALL.to_string()));
    // Esc closes the list, not the panel.
    assert!(anyplay_ui::shell::close_topmost(&mut h.state_mut().view));
    assert!(!h.state().view.lut_replace_open && h.state().view.settings_open);
    h.run();
    press_at(&mut h, p);
    // The list draws over the slots, so the last V-LOG painted is its row.
    let row = |h: &Harness<Panel>, t: &str| {
        text_rects(h)
            .into_iter()
            .rfind(|(x, _)| x == t)
            .unwrap()
            .1
            .center()
    };
    let p = row(&h, labels::V_LOG);
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::ReplaceLutSlot(2)]);
    assert!(!h.state().view.lut_replace_open);
    assert!(h.state().view.settings_open, "the panel stays open");
}

#[test]
fn the_three_dots_menu_recalls_each_factory_lut() {
    let mut vm = lut_model(None, None, None);
    let files = ["A.cube", "B.cube", "C.cube", "D.cube"];
    vm.settings.lut.slots = files.map(|n| Some(n.into()));
    let mut h = open(vm, TALL);
    let more = h.get_by_label(labels::MORE_MARK).rect().center();
    for (i, name) in labels::TRANSFORMS.into_iter().enumerate() {
        press_at(&mut h, more);
        assert!(h.state().view.lut_more_open);
        let p = h.get_by_label(name).rect().center();
        press_at(&mut h, p);
        assert_eq!(h.state().actions, [Action::LoadFactoryLut(i)]);
        assert!(!h.state().view.lut_more_open && h.state().view.settings_open);
        h.state_mut().actions.clear();
    }
    // Esc closes the list, not the panel.
    press_at(&mut h, more);
    assert!(anyplay_ui::shell::close_topmost(&mut h.state_mut().view));
    assert!(!h.state().view.lut_more_open && h.state().view.settings_open);
}

#[test]
fn reset_all_is_in_the_three_dots_menu() {
    let mut vm = lut_model(Some("Invert.cube"), None, None);
    vm.settings.lut.slots[1] = Some(LONG.into());
    let mut h = open(vm, TALL);
    let p = painted(&h, labels::REPLACE).center();
    press_at(&mut h, p);
    assert!(h.query_by_label(labels::RESET_ALL).is_none());
    assert!(anyplay_ui::shell::close_topmost(&mut h.state_mut().view));
    h.run();
    let p = h.get_by_label(labels::MORE_MARK).rect().center();
    press_at(&mut h, p);
    let p = h.get_by_label(labels::RESET_ALL).rect().center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::ResetLutSlots]);

    // With every slot on its factory LUT there is nothing to reset.
    let mut h = open(lut_model(None, None, None), TALL);
    let p = h.get_by_label(labels::MORE_MARK).rect().center();
    press_at(&mut h, p);
    let p = h.get_by_label(labels::RESET_ALL).rect().center();
    press_at(&mut h, p);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
}

#[test]
fn a_replaced_slot_shows_its_file_and_keeps_its_width() {
    let plain = open(lut_model(Some("slog3"), Some(0), None), TALL);
    let mut vm = lut_model(Some(LONG), Some(1), None);
    vm.settings.lut.slots[1] = Some(LONG.into());
    let mut h = open(vm, TALL);
    let slot = h.get_by_label(LONG).rect();
    assert_eq!(slot, plain.get_by_label(labels::LOGC3).rect());
    let cut = |(t, r): &(String, Rect)| t.starts_with("SLog3") && slot.contains_rect(*r);
    let shown = text_rects(&h);
    assert!(shown.iter().any(cut), "{shown:?}");
    assert!(!shown.iter().any(|(t, _)| t == labels::LOGC3), "{shown:?}");
    // The name under LUT stops before the buttons.
    let load = h.get_by_label(labels::LOAD).rect();
    for (t, r) in &shown {
        assert!(
            !t.ends_with(".cube") || r.right() <= load.left() || r.top() >= slot.top() - 40.0,
            "{t} {r:?}"
        );
    }
    let p = h.get_by_label(labels::V_LOG).rect().center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::SetLutSlot(2)]);
}

#[test]
fn reset_all_works_when_the_file_of_a_slot_is_gone() {
    // No file in use, as after a press on the slot of a file that is gone.
    let mut vm = lut_model(None, None, Some("No such file"));
    vm.settings.lut.slots[1] = Some("Gone.cube".into());
    let mut h = open(vm, TALL);
    let p = h.get_by_label(labels::MORE_MARK).rect().center();
    press_at(&mut h, p);
    let p = h.get_by_label(labels::RESET_ALL).rect().center();
    press_at(&mut h, p);
    assert_eq!(h.state().actions, [Action::ResetLutSlots]);
}

#[test]
fn slots_with_similar_names_show_where_they_differ() {
    let names = [
        "SLog3SGamut3.CineToLC-709.cube",
        "SLog3SGamut3.CineToLC-709TypeA.cube",
        "SLog3SGamut3.CineToSLog2-709.cube",
        "SLog3SGamut3.CineToCine+709.cube",
    ];
    let mut vm = lut_model(Some(names[0]), Some(0), None);
    vm.settings.lut.slots = names.map(|n| Some(n.into()));
    let h = open(vm, TALL);
    let shown = names.map(|n| {
        let slot = h.get_by_label(n).rect();
        text_rects(&h)
            .into_iter()
            .find(|(_, r)| slot.contains_rect(*r))
            .unwrap_or_else(|| panic!("{n}: {:?}", texts(&h)))
            .0
    });
    for (i, a) in shown.iter().enumerate() {
        assert!(!shown[i + 1..].contains(a), "{shown:?}");
    }
}

#[test]
fn a_small_menu_ends_under_its_last_row() {
    let mut vm = lut_model(Some("Invert.cube"), None, None);
    vm.settings.lut.slots[1] = Some(LONG.into());
    let mut h = open(vm, TALL);
    let p = h.get_by_label(labels::MORE_MARK).rect().center();
    press_at(&mut h, p);
    let menu = *anyplay_ui::widgets::menu::shown(&h.ctx).last().unwrap();
    let last = h.get_by_label(labels::RESET_ALL).rect();
    let gap = menu.bottom() - last.bottom();
    let edge = theme::MENU_PAD + theme::STROKE;
    assert!((gap - edge).abs() < 1.0, "{gap} {menu:?} {last:?}");
}

#[test]
fn settings_panel_puts_every_row_under_a_heading() {
    let h = open(model(), TALL);
    let top = |l: &str| painted(&h, l).top();
    let order = [
        labels::PLAYBACK,
        labels::PLAY_ON_OPEN,
        labels::SCRUB,
        labels::HARDWARE_DECODE,
        labels::PICTURE,
        labels::ALPHA_BACKGROUND,
        labels::LUT,
        labels::LOG_TO_709,
        labels::AUDIO,
        labels::AUDIO_OUTPUT,
        labels::BALLISTICS,
        labels::LOUDNESS_TARGET,
        labels::CAPTIONS_NAME,
        labels::WORKSPACE,
        labels::APPLICATION,
        labels::THEME,
        labels::HELP,
        labels::PLUGINS,
    ];
    let tops = order.map(top);
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{order:?} {tops:?}");
}

#[test]
fn lut_slots_are_stacked_at_the_control_width() {
    let names = [labels::S_LOG3, labels::LOGC3, labels::V_LOG, labels::C_LOG3];
    let mut vm = lut_model(None, None, None);
    let short = "evening-look.cube";
    let long = "evening-look-for-the-second-unit-evening-shots-v12.cube";
    vm.settings.lut.slots[0] = Some(short.into());
    vm.settings.lut.slots[1] = Some(long.into());
    let h = open(vm, TALL);
    let rects = [short, long, names[2], names[3]].map(|n| h.get_by_label(n).rect());
    for r in rects {
        assert_eq!(r.width(), theme::SETTINGS_CONTROL_WIDTH);
        assert_eq!(r.left(), rects[0].left());
    }
    assert!(
        rects.windows(2).all(|w| w[0].bottom() < w[1].top()),
        "{rects:?}"
    );
    // A name that fits shows whole; a longer one is cut in the middle.
    painted(&h, short);
    let cut = text_rects(&h)
        .into_iter()
        .find(|(_, r)| rects[1].contains_rect(*r))
        .unwrap()
        .0;
    assert!(
        cut.starts_with("evening-look") && cut.ends_with(".cube"),
        "{cut}"
    );
    assert!(cut.contains('\u{2026}'), "{cut}");
}

#[test]
fn the_swatch_opens_the_color_picker() {
    let mut vm = model();
    vm.settings.color_picker = true;
    let mut h = open(vm, TALL);
    let swatch = h.get_by_label(labels::SELECT_COLOR).rect();
    assert_eq!(swatch.size(), egui::Vec2::splat(theme::CONTROL_H_SM));
    press_at(&mut h, swatch.center());
    assert_eq!(h.state().actions, [Action::PickColor]);
    assert!(h.state().view.settings_open);
    // The keyboard opens it too.
    h.state_mut().actions.clear();
    h.get_by_label(labels::SELECT_COLOR).focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().actions, [Action::PickColor]);

    // With no system picker the swatch shows the color and takes no press.
    let mut h = open(model(), TALL);
    let p = h.get_by_label(labels::SELECT_COLOR).rect().center();
    press_at(&mut h, p);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
}
