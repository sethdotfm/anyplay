mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::{empty, labels, testing, theme};
use common::*;
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn built(mut vm: ViewModel, build: Option<Build>) -> ViewModel {
    vm.top_bar.version = "0.1.0".into();
    vm.top_bar.build = build;
    vm
}

fn known() -> Option<Build> {
    Some(Build {
        commit: "a1b2c3d".into(),
        date: "2026-12-16".into(),
    })
}

fn bar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.top_bar, top_bar::show)
}

fn painted(h: &Harness<'_, Panel>, text: &str) -> egui::Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not painted: {:?}", texts(h)))
        .1
}

#[test]
fn version_is_the_last_line_of_the_settings_panel() {
    for (vm, size) in [
        (testing::normal_file(), W1440),
        (testing::faulty_file(), W1280),
        (testing::empty(), W1280),
    ] {
        let mut h = bar(built(vm, known()), size);
        h.run();
        // Not in the bar while the panel is closed.
        assert!(
            !texts(&h).iter().any(|t| t.contains("0.1.0")),
            "{:?}",
            texts(&h)
        );
        h.get_by_label(labels::SETTINGS).click();
        h.run();
        h.run();
        let full = "AnyPlay 0.1.0  \u{2009}  a1b2c3d  \u{2009}  2026-12-16";
        let line = painted(&h, full);
        assert_eq!(text_color(&h, full), Some(theme::TEXT_MUTED));
        for (text, r) in text_rects(&h) {
            if text != full {
                assert!(
                    r.bottom() <= line.top() + 1.0,
                    "{text} at {r:?} is under the build"
                );
            }
        }
    }
    // A build with no git says so.
    let mut h = bar(built(testing::normal_file(), None), W1440);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    let unknown = format!(
        "AnyPlay 0.1.0{}{}",
        labels::SEPARATOR,
        labels::UNKNOWN_BUILD
    );
    assert!(texts(&h).contains(&unknown), "{:?}", texts(&h));
    // No version in the model, no line.
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    assert!(!texts(&h).iter().any(|t| t.starts_with("AnyPlay")));
}

#[test]
fn open_area_shows_no_version_number() {
    // The Empty state keeps its help line and drops the version.
    let mut h = harness(
        built(testing::empty(), known()),
        W1280,
        |r| r.picture,
        empty::show,
    );
    h.run();
    painted(&h, labels::HELP_EMPTY);
    assert!(
        !texts(&h).iter().any(|t| t.contains("0.1.0")),
        "version in the Empty state: {:?}",
        texts(&h)
    );
    // An open file shows none in the top bar either. The settings panel keeps the build line.
    let mut h = harness(
        built(testing::normal_file(), known()),
        W1280,
        |r| r.top_bar,
        top_bar::show,
    );
    h.run();
    assert!(!texts(&h).iter().any(|t| t.contains("0.1.0")));
}
