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
fn top_bar_shows_version() {
    for (vm, size) in [
        (testing::normal_file(), W1440),
        (testing::faulty_file(), W1280),
        (testing::empty(), W1280),
    ] {
        let mut h = bar(built(vm, known()), size);
        h.run();
        let version = painted(&h, "0.1.0");
        assert_eq!(text_color(&h, "0.1.0"), Some(theme::TEXT_SECONDARY));
        // At the right end: right of the name and summary, left of the settings (or OPTIONS).
        let settings = h
            .query_by_label(labels::PLAY_ON_OPEN)
            .or_else(|| h.query_by_label(labels::OPTIONS))
            .expect("settings in the bar")
            .rect();
        assert!(
            version.right() <= settings.left(),
            "{version:?} {settings:?}"
        );
        assert!(version.top() >= 0.0 && version.bottom() <= anyplay_ui::shell::TOP_BAR_HEIGHT);
        for (text, r) in text_rects(&h) {
            if r.left() < settings.left() && text != "0.1.0" {
                assert!(
                    r.right() <= version.left(),
                    "{text} at {r:?} runs under the version"
                );
            }
        }
    }
    // No version in the model, no text.
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(!texts(&h).iter().any(|t| t.is_empty()));
}

#[test]
fn version_hover_shows_commit_and_date() {
    let mut h = bar(built(testing::normal_file(), known()), W1440);
    h.run();
    let full = "0.1.0 \u{b7} a1b2c3d \u{b7} 2026-12-16";
    assert!(h.query_by_label(full).is_none(), "hover text before hover");
    h.hover_at(painted(&h, "0.1.0").center());
    h.run_steps(15);
    assert!(h.query_by_label(full).is_some(), "no build on hover");

    // A build with no git names the version and says the build is unknown.
    let mut h = bar(built(testing::normal_file(), None), W1440);
    h.run();
    h.hover_at(painted(&h, "0.1.0").center());
    h.run_steps(15);
    let unknown = format!("0.1.0{}{}", labels::SEPARATOR, labels::UNKNOWN_BUILD);
    assert!(
        h.query_by_label(&unknown).is_some(),
        "no UNKNOWN BUILD on hover"
    );
}

#[test]
fn empty_state_shows_version() {
    let mut h = harness(
        built(testing::empty(), known()),
        W1280,
        |r| r.picture,
        empty::show,
    );
    h.run();
    let help = painted(&h, labels::HELP_EMPTY);
    let version = painted(&h, "0.1.0");
    assert_eq!(text_color(&h, "0.1.0"), Some(theme::TEXT_SECONDARY));
    assert!(
        version.top() >= help.bottom(),
        "{version:?} is not under {help:?}"
    );
    assert!(
        // Glyph bounds, not layout boxes: side bearings move the center by a pixel or so.
        (version.center().x - help.center().x).abs() < 2.0,
        "version {version:?} is not centered under the help {help:?}"
    );
}
