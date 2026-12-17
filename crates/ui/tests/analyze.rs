//! ANALYZE lives at the top of the FILE tab, the drawer in the right column (SPEC 7.3, 7.8).

mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{tabs, top_bar};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Rect, Shape};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn drawer<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.tabs, tabs::show);
    h.run();
    h
}

fn file_with_length() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.top_bar.file_length = Some("00:02:00:00".into());
    vm
}

fn with_range() -> ViewModel {
    let mut vm = file_with_length();
    vm.top_bar.range_length = Some("00:00:30:00".into());
    vm
}

fn open_menu(h: &mut Harness<Panel>) {
    h.get_by_label(labels::ANALYZE).click();
    h.run();
    h.run();
}

#[test]
fn analyze_lives_in_the_file_tab() {
    let h = drawer(file_with_length(), W1440);
    let tabs_rect =
        anyplay_ui::shell::Regions::of(Rect::from_min_size(egui::Pos2::ZERO, W1440.into())).tabs;
    let button = h.get_by_label(labels::ANALYZE).rect();
    assert!(
        tabs_rect.contains_rect(button),
        "{button:?} in {tabs_rect:?}"
    );
    // The button is the first control of the drawer, above the NAME row.
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::NAME)
        .expect("NAME row")
        .1;
    assert!(button.bottom() <= name.top());
    // Live mode and the Empty state have no job button.
    for vm in [testing::live(), testing::empty()] {
        let h = drawer(vm, W1440);
        for label in [labels::ANALYZE, labels::ANALYZE_FILE, labels::CANCEL] {
            assert!(h.query_by_label(label).is_none(), "{label}");
        }
    }
}

#[test]
fn analyze_label_is_centered_in_the_text_zone() {
    for size in [W1440, W1280] {
        let h = drawer(file_with_length(), size);
        let button = h.get_by_label(labels::ANALYZE).rect();
        let zone = Rect::from_min_max(
            button.min,
            egui::pos2(button.right() - theme::CARET_ZONE, button.bottom()),
        );
        let ink = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == labels::ANALYZE)
            .expect("label painted")
            .1;
        assert!(
            (ink.center().x - zone.center().x).abs() <= 0.6,
            "ink {ink:?} in zone {zone:?}"
        );
        assert_eq!(polygon_fills_in(&h, button).len(), 1, "one caret");
    }
}

#[test]
fn analyze_hover_is_warn() {
    let mut h = drawer(file_with_length(), W1440);
    assert_eq!(text_color(&h, labels::ANALYZE), Some(theme::TEXT));
    h.get_by_label(labels::ANALYZE).hover();
    h.run();
    assert_eq!(text_color(&h, labels::ANALYZE), Some(theme::STATUS_WARN));
}

#[test]
fn analyze_keeps_the_file_or_range_choice_and_the_spinner() {
    let mut h = drawer(with_range(), W1440);
    assert!(h.query_by_label(labels::ANALYZE_FILE).is_none());
    open_menu(&mut h);
    let shown = texts(&h);
    assert!(shown.contains(&"00:02:00:00".to_owned()), "{shown:?}");
    assert!(shown.contains(&"00:00:30:00".to_owned()), "{shown:?}");
    h.get_by_label(labels::ANALYZE_FILE).click();
    h.run();
    assert_eq!(h.state().actions, vec![Action::AnalyzeFile]);
    assert!(
        h.query_by_label(labels::ANALYZE_RANGE).is_none(),
        "menu closes"
    );
    open_menu(&mut h);
    h.get_by_label(labels::ANALYZE_RANGE).click();
    h.run();
    assert_eq!(
        h.state().actions,
        vec![Action::AnalyzeFile, Action::AnalyzeRange]
    );

    // With no range the row is off and the menu stays open.
    let mut h = drawer(file_with_length(), W1440);
    open_menu(&mut h);
    h.get_by_label(labels::ANALYZE_RANGE).click();
    h.run();
    assert!(h.state().actions.is_empty());
    assert!(h.query_by_label(labels::ANALYZE_RANGE).is_some());

    // While a job runs: a spinner, the job name, the percentage and CANCEL.
    let mut vm = file_with_length();
    vm.job = Job::Running { percent: 42.0 };
    let mut h = drawer(vm, W1440);
    let spinners: Vec<Rect> = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Path(p) if p.fill == Color32::TRANSPARENT && p.points.len() > 4 => {
                Some(Rect::from_points(&p.points))
            }
            _ => None,
        })
        .collect();
    assert_eq!(spinners.len(), 1, "{spinners:?}");
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::ANALYZE_FILE)
        .expect("job name")
        .1;
    assert!(spinners[0].right() <= name.left());
    let pct = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "42 %")
        .expect("percentage")
        .1;
    assert!(name.right() < pct.left());
    assert!(h.query_by_label(labels::ANALYZE).is_none());
    h.get_by_label(labels::CANCEL).click();
    h.run();
    assert_eq!(h.state().actions, vec![Action::CancelJob]);

    // A range job names itself.
    let mut vm = with_range();
    vm.job = Job::Running { percent: 10.0 };
    vm.analyzed_range = Some((10.0, 40.0));
    let h = drawer(vm, W1440);
    assert!(texts(&h).contains(&labels::ANALYZE_RANGE.to_owned()));
    assert!(!texts(&h).contains(&labels::ANALYZE_FILE.to_owned()));
}

#[test]
fn one_file_only_shows_in_top_bar() {
    let mut vm = file_with_length();
    vm.top_bar.notice = Some(labels::ONE_FILE_ONLY.into());
    let mut h = harness(vm, W1280, |r| r.top_bar, top_bar::show);
    h.run();
    let note = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::ONE_FILE_ONLY)
        .expect("the notice is drawn")
        .1;
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "sample.mov")
        .expect("the name is drawn")
        .1;
    assert!(note.left() > name.right());
    assert_eq!(
        text_color(&h, labels::ONE_FILE_ONLY),
        Some(theme::STATUS_WARN)
    );
}
