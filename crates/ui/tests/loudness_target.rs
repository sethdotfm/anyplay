mod common;

use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::*;
use anyplay_ui::panels::{alarm_sidebar, loudness, meters, top_bar};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, Shape, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn view(caution_i: bool, caution_p: bool) -> LoudnessTargetView {
    LoudnessTargetView {
        name: labels::TARGET_R128.into(),
        integrated_lufs: -23.0,
        tolerance_lu: 1.0,
        true_peak_dbtp: -1.0,
        integrated_caution: caution_i,
        true_peak_caution: caution_p,
    }
}

fn with_target(v: Option<LoudnessTargetView>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.loudness_target = v;
    vm
}

fn readout<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.loudness, loudness::show);
    h.run();
    h
}

fn meters_of<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.meters, meters::show);
    h.run();
    h
}

fn window() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))
}

#[test]
fn target_mark_shows_on_the_loudness_readout() {
    let h = readout(with_target(Some(view(false, false))));
    let section = Regions::of(window()).loudness;
    let mark = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with(labels::TARGET_R128))
        .unwrap_or_else(|| panic!("no target mark: {:?}", texts(&h)));
    assert!(section.contains_rect(mark.1));
    assert!(mark.0.contains("\u{2212}23.0"), "{}", mark.0);
    assert!(mark.0.contains(labels::LUFS), "{}", mark.0);
    assert_eq!(text_color(&h, &mark.0), Some(theme::TEXT_MUTED));
    // It sits on the caption line, clear of the source text at the left.
    let source = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with(labels::LOUDNESS))
        .unwrap()
        .1;
    assert!(source.right() < mark.1.left());
    assert_eq!(source.center().y.round(), mark.1.center().y.round());
    // A reading in range adds no caution word.
    for word in [labels::OUT_OF_TARGET, labels::PEAK_ABOVE_LIMIT] {
        assert!(!texts(&h).contains(&word.to_string()), "{word}");
    }
}

#[test]
fn integrated_outside_tolerance_shows_an_amber_label() {
    let h = readout(with_target(Some(view(true, false))));
    assert_eq!(
        text_color(&h, labels::OUT_OF_TARGET),
        Some(theme::STATUS_WARN)
    );
    // The value is amber as well, and the label is the second sign for the operator who cannot
    // tell the colors apart.
    let l = testing::loudness();
    let shown = loudness::value_text(l.integrated_lufs.unwrap(), false);
    assert_eq!(text_color(&h, &shown), Some(theme::STATUS_WARN));
    assert!(!texts(&h).contains(&labels::PEAK_ABOVE_LIMIT.to_string()));

    let h = readout(with_target(Some(view(false, true))));
    assert_eq!(
        text_color(&h, labels::PEAK_ABOVE_LIMIT),
        Some(theme::STATUS_WARN)
    );
    let peak = loudness::value_text(l.true_peak_dbtp.unwrap(), true);
    assert_eq!(text_color(&h, &peak), Some(theme::STATUS_WARN));
    // Both cautions fit on the line, and the line stays in the section.
    let h = readout(with_target(Some(view(true, true))));
    let section = Regions::of(window()).loudness;
    let both: Vec<_> = text_rects(&h)
        .into_iter()
        .filter(|(t, _)| t.contains(labels::OUT_OF_TARGET) || t.contains(labels::PEAK_ABOVE_LIMIT))
        .collect();
    assert!(!both.is_empty());
    assert!(both.iter().all(|(_, r)| section.contains_rect(*r)));
}

fn line_ys(h: &Harness<Panel>, within: Rect) -> Vec<f32> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::LineSegment { points, .. }
                if points[0].y == points[1].y
                    && within.contains(points[0])
                    && within.contains(points[1]) =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn target_marks_show_on_the_meter_scale() {
    let vm = with_target(Some(view(false, false)));
    let section = Regions::of(window()).meters;
    let l = meters::layout(section, vm.audio.channels.len());
    let h = meters_of(vm);
    let bar = l.channels[0].bar;
    let ys = line_ys(&h, bar.expand(1.0));
    let target_y = meters::db_to_y(bar, -23.0);
    let limit_y = meters::db_to_y(bar, -1.0);
    assert!(
        ys.iter().any(|y| (y - target_y).abs() < 0.5),
        "{ys:?} {target_y}"
    );
    assert!(
        ys.iter().any(|y| (y - limit_y).abs() < 0.5),
        "{ys:?} {limit_y}"
    );
    // The scale column carries a tick for each, so the mark reads against the numbers.
    let scale = line_ys(&h, l.scale.expand2(vec2(2.0, 0.0)));
    assert!(
        scale.iter().any(|y| (y - target_y).abs() < 0.5),
        "{scale:?}"
    );
    assert!(scale.iter().any(|y| (y - limit_y).abs() < 0.5), "{scale:?}");
    // Every channel has the marks.
    for ch in &l.channels {
        let ys = line_ys(&h, ch.bar.expand(1.0));
        assert!(ys.iter().any(|y| (y - target_y).abs() < 0.5));
    }
    // A target under the scale has no mark: one at the end of the scale would say -60.
    let mut under = view(false, false);
    under.integrated_lufs = -70.0;
    let h = meters_of(with_target(Some(under)));
    let scale = line_ys(&h, l.scale.expand2(vec2(2.0, 0.0)));
    assert_eq!(scale.len(), 1, "only the limit has a tick: {scale:?}");
}

#[test]
fn no_target_changes_nothing() {
    // With NONE the readout and the meters paint exactly what they paint for a model that has
    // never heard of targets.
    let none = readout(with_target(None));
    let baseline = readout(testing::normal_file());
    assert_eq!(texts(&none), texts(&baseline));
    let none = meters_of(with_target(None));
    let baseline = meters_of(testing::normal_file());
    assert_eq!(shapes(&none).len(), shapes(&baseline).len());
    assert_eq!(texts(&none), texts(&baseline));
    assert_eq!(
        Settings::default().loudness_target,
        LoudnessTargetKind::None
    );
    assert!(ViewModel::default().loudness_target.is_none());
    // A target adds marks: the same model with one is not the same picture.
    let marked = meters_of(with_target(Some(view(false, false))));
    assert!(shapes(&marked).len() > shapes(&baseline).len());
}

#[test]
fn target_line_shows_on_the_audio_over_time_plot() {
    // The plot of the analyze graphs draws these lines. The values are what it must show.
    let lines = loudness::plot_reference_lines(&view(false, false));
    let find = |k: loudness::LineKind| {
        lines
            .iter()
            .find(|l| l.kind == k)
            .unwrap_or_else(|| panic!("{k:?}"))
    };
    assert_eq!(find(loudness::LineKind::Target).value, -23.0);
    assert_eq!(find(loudness::LineKind::Target).label, labels::TARGET);
    assert_eq!(find(loudness::LineKind::ToleranceHigh).value, -22.0);
    assert_eq!(find(loudness::LineKind::ToleranceLow).value, -24.0);
    assert_eq!(find(loudness::LineKind::PeakLimit).value, -1.0);
    assert_eq!(find(loudness::LineKind::PeakLimit).label, labels::LIMIT);
    assert_eq!(lines.len(), 4);
}

#[test]
fn out_of_target_adds_a_timeline_event() {
    let mut vm = testing::normal_file();
    vm.events = vec![FaultEvent {
        kind: EventKind::OutOfTarget,
        data: EventData::default(),
        start: 0.0,
        end: Some(120.0),
    }];
    vm.occurrences = group_occurrences(&vm.events);
    assert_eq!(vm.events[0].level(), Level::Caution);
    let mut h = harness(vm, SIZE, |r| r.alarms, alarm_sidebar::show);
    h.run();
    // The sidebar names it in words, and its lamp is the caution color.
    assert!(
        texts(&h).contains(&labels::OUT_OF_TARGET.to_string()),
        "{:?}",
        texts(&h)
    );
    let lamp = shapes(&h)
        .into_iter()
        .any(|s| matches!(s, Shape::Rect(r) if r.fill == theme::LAMP_WARN));
    assert!(lamp, "no caution lamp");
    let error = shapes(&h)
        .into_iter()
        .any(|s| matches!(s, Shape::Rect(r) if r.fill == theme::LAMP_ERROR));
    assert!(!error, "a target miss is a caution, not a warning");
}

// ---- the setting ----

fn settings_model(kind: LoudnessTargetKind) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.settings.loudness_target = kind;
    vm
}

fn open<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, [1440.0, 1000.0], |r| r.top_bar, top_bar::show);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    h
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

#[test]
fn loudness_target_row_lists_the_presets_and_sends_the_choice() {
    let mut h = open(settings_model(LoudnessTargetKind::None));
    assert!(texts(&h).contains(&labels::LOUDNESS_TARGET.to_string()));
    // The closed select shows the current choice.
    let button = painted(&h, labels::NONE);
    press_at(&mut h, button.center());
    h.run();
    for kind in LoudnessTargetKind::ALL {
        assert!(
            texts(&h).contains(&kind.label().to_string()),
            "{} missing: {:?}",
            kind.label(),
            texts(&h)
        );
    }
    assert_eq!(labels::TARGET_R128, "EBU R128");
    assert_eq!(labels::TARGET_ATSC, "ATSC A/85");
    assert_eq!(labels::TARGET_STREAMING_14, "STREAMING -14 LUFS");
    assert_eq!(labels::TARGET_STREAMING_16, "STREAMING -16 LUFS");
    let r128 = h.get_by_label(labels::TARGET_R128).rect();
    press_at(&mut h, r128.center());
    assert!(
        h.state()
            .actions
            .contains(&Action::SetSetting(Setting::LoudnessTarget(
                LoudnessTargetKind::R128
            ))),
        "{:?}",
        h.state().actions
    );
}

#[test]
fn custom_rows_show_only_for_custom_and_step_the_values() {
    let h = open(settings_model(LoudnessTargetKind::R128));
    for name in [labels::TOLERANCE, labels::TRUE_PEAK_LIMIT] {
        assert!(
            !texts(&h).contains(&name.to_string()),
            "{name} shows for a preset"
        );
    }
    let mut vm = settings_model(LoudnessTargetKind::Custom);
    vm.settings.custom_target = CustomTarget {
        integrated_tenths: -180,
        tolerance_tenths: 5,
        true_peak_tenths: -30,
    };
    let mut h = open(vm);
    for name in [
        labels::INTEGRATED,
        labels::TOLERANCE,
        labels::TRUE_PEAK_LIMIT,
    ] {
        assert!(
            texts(&h).contains(&name.to_string()),
            "{name}: {:?}",
            texts(&h)
        );
    }
    // The values show in their units.
    for shown in ["\u{2212}18.0 LUFS", "0.5 LU", "\u{2212}3.0 dBTP"] {
        assert!(
            texts(&h).contains(&shown.to_string()),
            "{shown}: {:?}",
            texts(&h)
        );
    }
    // A press on + of the tolerance row raises it by 0.5 LU.
    let plus: Vec<Rect> = h
        .query_all_by_label(labels::INCREASE)
        .map(|n| n.rect())
        .collect();
    assert_eq!(plus.len(), 3, "one + for each custom value");
    let mut plus = plus;
    plus.sort_by(|a, b| a.top().total_cmp(&b.top()));
    press_at(&mut h, plus[1].center());
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::CustomTarget(CustomTarget {
            integrated_tenths: -180,
            tolerance_tenths: 10,
            true_peak_tenths: -30,
        }))]
    );
    // And on - of the true peak limit lowers it, not below the end of its range.
    let mut minus: Vec<Rect> = h
        .query_all_by_label(labels::DECREASE)
        .map(|n| n.rect())
        .collect();
    minus.sort_by(|a, b| a.top().total_cmp(&b.top()));
    h.state_mut().actions.clear();
    press_at(&mut h, minus[2].center());
    assert_eq!(
        h.state().actions,
        [Action::SetSetting(Setting::CustomTarget(CustomTarget {
            integrated_tenths: -180,
            tolerance_tenths: 5,
            true_peak_tenths: -35,
        }))]
    );
}

#[test]
fn custom_target_steps_stay_in_range() {
    let c = CustomTarget {
        integrated_tenths: 0,
        tolerance_tenths: 0,
        true_peak_tenths: -200,
    };
    assert_eq!(
        c.step_integrated(1),
        c,
        "0 is the top, and no other value moves"
    );
    assert_eq!(c.step_tolerance(-1).tolerance_tenths, 0);
    assert_eq!(c.step_true_peak(-1).true_peak_tenths, -200);
    assert_eq!(c.step_tolerance(1).tolerance_tenths, 5);
    assert_eq!(c.step_integrated(-1).integrated_tenths, -5);
    // The other end of each range.
    let far = CustomTarget {
        integrated_tenths: -700,
        tolerance_tenths: 100,
        true_peak_tenths: 0,
    };
    assert_eq!(far.step_integrated(-1), far);
    assert_eq!(far.step_tolerance(1), far);
    assert_eq!(far.step_true_peak(1), far);
}
