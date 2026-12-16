mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::alarm_sidebar;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn sidebar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.alarms, alarm_sidebar::show)
}

fn region(size: [f32; 2]) -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))).alarms
}

fn with_faults(faults: Vec<Fault>) -> ViewModel {
    ViewModel {
        faults,
        ..testing::faulty_file()
    }
}

/// Six warnings with a time, five cautions without, one caution with a tab, in order of first occurrence.
fn twelve() -> Vec<Fault> {
    let mut v: Vec<Fault> = (1..=6)
        .map(|n| Fault::at(FaultKind::ChClip(n), n as f64))
        .collect();
    v.extend((7..=11).map(|n| Fault::new(FaultKind::ChNoSignal(n))));
    v.push(Fault::new(FaultKind::ColorAssumed));
    v
}

#[test]
fn alarm_sidebar_lists_every_alarm() {
    for size in [W1440, W1280] {
        let list = twelve();
        assert_eq!(list.len(), 12);
        let mut h = sidebar(with_faults(list.clone()), size);
        h.run();
        for f in &list {
            assert!(
                h.query_by_label(&f.label()).is_some(),
                "{size:?}: {} has no row",
                f.label()
            );
        }
        let rows = h.query_all_by_role(egui::accesskit::Role::Button).count();
        assert_eq!(rows, 12, "{size:?}: one row per alarm");
        let all = texts(&h);
        assert!(
            !all.iter().any(|t| t.contains("MORE")),
            "{size:?}: overflow tag painted: {all:?}"
        );
        assert!(!all.iter().any(|t| t == labels::NO_ALARM));
    }
}

#[test]
fn alarm_sidebar_newest_first() {
    let list = vec![
        Fault::new(FaultKind::ColorAssumed),
        Fault::at(FaultKind::ChClip(2), 31.5),
        Fault::new(FaultKind::ChNoSignal(7)),
        Fault::at(FaultKind::DecodeError, 40.0),
    ];
    let order: Vec<String> = alarm_sidebar::newest_first(&list)
        .iter()
        .map(|f| f.label())
        .collect();
    assert_eq!(
        order,
        [
            "DECODE ERROR",
            "CH 7 NO SIGNAL",
            "CH 2 CLIP",
            "COLOR ASSUMED"
        ]
    );

    let mut h = sidebar(with_faults(list), W1440);
    h.run();
    let rows: Vec<Rect> = order.iter().map(|l| h.get_by_label(l).rect()).collect();
    assert!(
        rows.windows(2).all(|w| w[0].bottom() <= w[1].top()),
        "rows are not top to bottom, newest first: {rows:?}"
    );
    // One column, each row the full inner width of the sidebar.
    let r = region(W1440);
    for row in &rows {
        assert_eq!(row.left(), r.left() + theme::ALARM_SIDEBAR_PAD);
        assert_eq!(row.right(), r.right() - theme::ALARM_SIDEBAR_PAD);
        assert!(row.height() >= theme::ANNUNCIATOR_HEIGHT);
    }
}

#[test]
fn alarm_row_has_level_bar_label_and_time() {
    let mut h = sidebar(testing::faulty_file(), W1440);
    h.run();
    for (label, bar_color, time) in [
        ("CH 2 CLIP", theme::LAMP_ERROR, Some("00:00:31")),
        ("CH 7 NO SIGNAL", theme::LAMP_WARN, None),
    ] {
        let row = h.get_by_label(label).rect();
        assert_eq!(
            fills_at(&h, row),
            [theme::SURFACE_CONTROL],
            "{label} row fill"
        );
        let bar = Rect::from_min_size(row.min, vec2(theme::ALARM_LEVEL_BAR_WIDTH, row.height()));
        assert_eq!(fills_at(&h, bar), [bar_color], "{label} level bar");
        // Dark cockpit: the level has a text label, which is the alarm label itself.
        assert_eq!(text_color(&h, label), Some(theme::TEXT));
        let painted = text_rects(&h);
        let (_, text) = painted.iter().find(|(t, _)| t == label).unwrap();
        assert!(row.contains_rect(*text), "{label} text outside its row");
        if let Some(time) = time {
            let (_, t) = painted
                .iter()
                .find(|(t, _)| t == time)
                .unwrap_or_else(|| panic!("no time {time} in {painted:?}"));
            assert!(row.contains_rect(*t));
            assert_eq!(text_color(&h, time), Some(theme::TEXT_MUTED));
        }
    }
    // Only the level bars carry a state color.
    let colored = fill_colors_in(&h, region(W1440))
        .into_iter()
        .filter(|c| [theme::LAMP_WARN, theme::LAMP_ERROR].contains(c))
        .count();
    assert_eq!(colored, 2);
}

#[test]
fn alarm_row_press_seeks_to_first_time() {
    let mut h = sidebar(testing::faulty_file(), W1440);
    h.get_by_label("CH 2 CLIP").click();
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(31.5)]);
    // A caution with no evidence does nothing.
    h.get_by_label("CH 7 NO SIGNAL").click();
    h.run();
    assert_eq!(h.state().actions.len(), 1);
}

#[test]
fn alarm_row_press_opens_tab() {
    let mut vm = testing::faulty_file();
    vm.faults.push(Fault::new(FaultKind::ColorAssumed));
    vm.faults.push(Fault::new(FaultKind::DroppedFrames));
    let mut h = sidebar(vm, W1440);
    h.get_by_label("COLOR ASSUMED").click();
    h.run();
    assert_eq!(h.state().actions, [Action::ShowTab(Tab::Color)]);
    assert_eq!(h.state().view.tab, Tab::Color);
    h.get_by_label("DROPPED FRAMES").click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::ShowTab(Tab::Color), Action::ShowTab(Tab::Video)]
    );
    assert_eq!(h.state().view.tab, Tab::Video);
}

#[test]
fn alarm_row_press_with_keyboard() {
    let mut h = sidebar(testing::faulty_file(), W1440);
    h.run();
    h.get_by_label("CH 2 CLIP").focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(31.5)]);
}

#[test]
fn alarm_sidebar_empty_shows_no_alarm() {
    for vm in [testing::normal_file(), testing::empty()] {
        let mut h = sidebar(vm, W1440);
        h.run();
        let r = h.get_by_label(labels::NO_ALARM).rect();
        assert!(region(W1440).contains_rect(r));
        assert_eq!(fills_at(&h, r), [theme::SURFACE_BASE]);
        assert_eq!(text_color(&h, labels::NO_ALARM), Some(theme::TEXT_DISABLED));
        assert!(
            !fill_colors_in(&h, region(W1440)).into_iter().any(|c| [
                theme::STATUS_WARN,
                theme::STATUS_ERROR,
                theme::LAMP_WARN,
                theme::LAMP_ERROR,
                theme::ACCENT
            ]
            .contains(&c)),
            "state color in a normal sidebar"
        );
        h.get_by_label(labels::NO_ALARM).click();
        h.run();
        assert!(h.state().actions.is_empty());
    }
}

#[test]
fn alarm_sidebar_long_label_wraps_inside_the_row() {
    let mut h = sidebar(
        with_faults(vec![
            Fault::new(FaultKind::NoAudioInputPermission),
            Fault::new(FaultKind::MoreThan32Channels),
        ]),
        W1440,
    );
    h.run();
    for label in [
        labels::NO_AUDIO_INPUT_PERMISSION,
        labels::MORE_THAN_32_CHANNELS,
    ] {
        let row = h.get_by_label(label).rect();
        let painted: Vec<Rect> = text_rects(&h)
            .into_iter()
            .filter(|(t, _)| t == label)
            .map(|(_, r)| r)
            .collect();
        assert_eq!(painted.len(), 1, "{label} painted once");
        assert!(row.contains_rect(painted[0]), "{label} runs out of its row");
    }
}

#[test]
fn alarm_sidebar_scrolls_when_rows_do_not_fit() {
    let mut list: Vec<Fault> = (1..=32)
        .map(|n| Fault::at(FaultKind::ChClip(n), n as f64))
        .collect();
    list.push(Fault::new(FaultKind::ColorAssumed));
    let mut h = sidebar(with_faults(list), W1280);
    h.run();
    let r = region(W1280);
    // Newest first: COLOR ASSUMED is on top, CH 1 CLIP is below the fold.
    let oldest = h.get_by_label("CH 1 CLIP").rect();
    assert!(oldest.top() > r.bottom(), "{oldest:?} is not below {r:?}");
    h.hover_at(r.center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -10_000.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    // The scroll animates over a few frames.
    h.run_steps(20);
    let oldest = h.get_by_label("CH 1 CLIP").rect();
    assert!(
        r.contains_rect(oldest),
        "scroll did not bring {oldest:?} into {r:?}"
    );
    h.get_by_label("CH 1 CLIP").click();
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(1.0)]);
}

#[test]
fn alarm_time_text() {
    assert_eq!(alarm_sidebar::time_text(0.0), "00:00:00");
    assert_eq!(alarm_sidebar::time_text(31.5), "00:00:31");
    assert_eq!(alarm_sidebar::time_text(3_725.9), "01:02:05");
    assert_eq!(alarm_sidebar::time_text(-1.0), "00:00:00");
}
