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

fn bar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.top_bar, top_bar::show);
    h.run();
    h
}

fn file_with_length() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.top_bar.file_length = Some("00:02:00:00".into());
    vm
}

#[test]
fn analyze_button_is_in_top_bar() {
    let h = bar(file_with_length(), W1440);
    let top =
        anyplay_ui::shell::Regions::of(egui::Rect::from_min_size(egui::Pos2::ZERO, W1440.into()))
            .top_bar;
    let button = h.get_by_label(labels::ANALYZE).rect();
    assert!(top.contains_rect(button));
    let settings = h.get_by_label(labels::SETTINGS).rect();
    assert!(button.right() < settings.left());
    assert!(settings.left() - button.right() <= theme::SPACE_5 + 1.0);
    assert!(settings.left() - button.left() <= theme::SPACE_5 + theme::ANALYZE_SLOT_WIDTH);
    // The FILE tab has no job button.
    let mut tab = harness(file_with_length(), W1440, |r| r.tabs, tabs::show);
    tab.run();
    assert!(tab.query_by_label(labels::ANALYZE_FILE).is_none());
    assert!(tab.query_by_label(labels::ANALYZE).is_none());
}

#[test]
fn analyze_menu_shows_file_length() {
    let mut h = bar(file_with_length(), W1440);
    assert!(h.query_by_label(labels::ANALYZE_FILE).is_none());
    h.get_by_label(labels::ANALYZE).click();
    h.run();
    h.run();
    h.get_by_label(labels::ANALYZE_FILE);
    assert!(texts(&h).contains(&"00:02:00:00".to_owned()));
    h.get_by_label(labels::ANALYZE_RANGE);
    h.get_by_label(labels::ANALYZE_FILE).click();
    h.run();
    assert_eq!(h.state().actions, vec![Action::AnalyzeFile]);
    assert!(
        h.query_by_label(labels::ANALYZE_RANGE).is_none(),
        "menu closes"
    );
}

#[test]
fn analyze_range_row_does_not_start_a_job() {
    let mut h = bar(file_with_length(), W1440);
    h.get_by_label(labels::ANALYZE).click();
    h.run();
    h.run();
    h.get_by_label(labels::ANALYZE_RANGE).click();
    h.run();
    assert!(h.state().actions.is_empty());
}

#[test]
fn analyze_progress_keeps_slot_width() {
    for size in [W1440, W1280] {
        let idle = bar(file_with_length(), size);
        let (settings, close) = (
            idle.get_by_label(labels::SETTINGS).rect(),
            idle.get_by_label(labels::CLOSE).rect(),
        );
        let mut vm = file_with_length();
        vm.job = Job::Running { percent: 42.0 };
        let mut h = bar(vm, size);
        assert_eq!(h.get_by_label(labels::SETTINGS).rect(), settings);
        assert_eq!(h.get_by_label(labels::CLOSE).rect(), close);
        let at = |text: &str| {
            text_rects(&h)
                .into_iter()
                .find(|(t, _)| t == text)
                .unwrap_or_else(|| panic!("no {text}"))
                .1
        };
        let name = at(labels::ANALYZE_FILE);
        let pct = at("42 %");
        assert!(name.right() < pct.left());
        let cancel = h.get_by_label(labels::CANCEL).rect();
        let slot_left = settings.left() - theme::SPACE_5 - theme::ANALYZE_SLOT_WIDTH;
        assert!(pct.left() >= slot_left, "{pct:?} {slot_left}");
        assert!(cancel.right() <= settings.left() - theme::SPACE_5);
        h.get_by_label(labels::CANCEL).click();
        h.run();
        assert_eq!(h.state().actions, vec![Action::CancelJob]);
    }
}

#[test]
fn analyze_slot_is_empty_in_live_mode() {
    let live = bar(testing::live(), W1440);
    let empty = bar(testing::empty(), W1440);
    for h in [&live, &empty] {
        for label in [labels::ANALYZE, labels::ANALYZE_FILE, labels::CANCEL] {
            assert!(h.query_by_label(label).is_none(), "{label}");
            assert!(!texts(h).contains(&label.to_owned()), "{label}");
        }
    }
}

#[test]
fn one_file_only_shows_in_top_bar() {
    let mut vm = file_with_length();
    vm.top_bar.notice = Some(labels::ONE_FILE_ONLY.into());
    let h = bar(vm, W1280);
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
    assert!(
        bar(file_with_length(), W1280)
            .query_by_label(labels::ONE_FILE_ONLY)
            .is_none()
    );
}

fn with_range() -> ViewModel {
    let mut vm = file_with_length();
    vm.top_bar.range_length = Some("00:00:30:00".into());
    vm
}

#[test]
fn analyze_range_row_is_disabled_with_no_range() {
    let mut h = bar(file_with_length(), W1440);
    h.get_by_label(labels::ANALYZE).click();
    h.run();
    h.run();
    h.get_by_label(labels::ANALYZE_RANGE).click();
    h.run();
    assert!(h.state().actions.is_empty());
    assert!(
        h.query_by_label(labels::ANALYZE_RANGE).is_some(),
        "a disabled row keeps the menu open"
    );
}

#[test]
fn analyze_menu_shows_range_length() {
    let mut h = bar(with_range(), W1440);
    h.get_by_label(labels::ANALYZE).click();
    h.run();
    h.run();
    let texts = texts(&h);
    assert!(texts.contains(&"00:00:30:00".to_owned()), "{texts:?}");
    assert!(texts.contains(&"00:02:00:00".to_owned()));
    h.get_by_label(labels::ANALYZE_RANGE).click();
    h.run();
    assert_eq!(h.state().actions, vec![Action::AnalyzeRange]);
    assert!(
        h.query_by_label(labels::ANALYZE_RANGE).is_none(),
        "menu closes"
    );
}

#[test]
fn range_job_names_itself_in_the_slot() {
    let mut vm = with_range();
    vm.job = Job::Running { percent: 10.0 };
    vm.analyzed_range = Some((10.0, 40.0));
    let h = bar(vm, W1440);
    let shown = texts(&h);
    assert!(
        shown.contains(&labels::ANALYZE_RANGE.to_owned()),
        "{shown:?}"
    );
    assert!(!shown.contains(&labels::ANALYZE_FILE.to_owned()));
}

#[test]
fn running_job_shows_a_spinner_before_its_label() {
    let idle = bar(file_with_length(), W1440);
    let paths = |h: &Harness<Panel>| -> Vec<Rect> {
        shapes(h)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Path(p) if p.fill == Color32::TRANSPARENT && p.points.len() > 4 => {
                    Some(Rect::from_points(&p.points))
                }
                _ => None,
            })
            .collect()
    };
    assert!(paths(&idle).is_empty(), "no spinner while idle");
    let mut vm = file_with_length();
    vm.job = Job::Running { percent: 42.0 };
    let h = bar(vm, W1440);
    let spinners = paths(&h);
    assert_eq!(spinners.len(), 1, "{spinners:?}");
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::ANALYZE_FILE)
        .unwrap()
        .1;
    assert!(
        spinners[0].right() <= name.left(),
        "{:?} {name:?}",
        spinners[0]
    );
    let settings = h.get_by_label(labels::SETTINGS).rect();
    let slot_left = settings.left() - theme::SPACE_5 - theme::ANALYZE_SLOT_WIDTH;
    assert!(spinners[0].left() >= slot_left, "{:?}", spinners[0]);
}
