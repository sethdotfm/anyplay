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
        ..testing::normal_file()
    }
}

/// A file with no timecode, so times print as `HH:MM:SS.mmm` from zero.
fn with_occurrences(occurrences: Vec<Occurrence>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.timecode.clear();
    vm.occurrences = occurrences;
    vm
}

fn occ(kind: EventKind, channels: &[usize], first_start: f64) -> Occurrence {
    Occurrence {
        kind,
        channels: channels.to_vec(),
        count: 1,
        first_start,
        first_end: Some(first_start),
        peak_db: None,
        frames: None,
    }
}

fn clip(channel: usize, start: f64) -> Occurrence {
    Occurrence {
        peak_db: Some(-0.04),
        ..occ(EventKind::Clip, &[channel], start)
    }
}

/// Top edge of the entry whose accessibility label contains `part`.
fn top_of(h: &Harness<'_, Panel>, part: &str) -> f32 {
    h.get_by_label_contains(part).rect().top()
}

fn entries(h: &Harness<'_, Panel>) -> usize {
    h.query_all_by_role(egui::accesskit::Role::Button).count()
}

#[test]
fn sidebar_lists_only_alarms_that_happened() {
    // A channel that is silent now but has no recorded event is not an alarm.
    let mut vm = testing::faulty_file();
    vm.faults.clear();
    let mut h = sidebar(vm, W1440);
    h.run();
    assert_eq!(entries(&h), 0);
    assert!(texts(&h).iter().any(|t| t == labels::NO_ALARM));

    let mut h = sidebar(with_occurrences(vec![clip(2, 31.5)]), W1440);
    h.run();
    assert_eq!(entries(&h), 1);
    let all = texts(&h);
    for want in ["CLIP", "CH 2  \u{2009}  \u{2212}0.0 dBFS", "00:00:31.500"] {
        assert!(all.iter().any(|t| t == want), "{want} missing in {all:?}");
    }
    assert!(!all.iter().any(|t| t == labels::NO_ALARM));
}

#[test]
fn sidebar_keeps_its_width_with_no_alarm() {
    let r = region(W1440);
    let inner = r.width() - 2.0 * theme::ALARM_SIDEBAR_PAD;
    let mut h = sidebar(testing::normal_file(), W1440);
    h.run();
    let none = h.get_by_label(labels::NO_ALARM).rect();
    assert_eq!(none.width(), inner);
    assert_eq!(none.height(), theme::ANNUNCIATOR_HEIGHT);
    let mut h = sidebar(with_occurrences(vec![clip(2, 1.0)]), W1440);
    h.run();
    let entry = h.get_by_label_contains("CLIP").rect();
    assert_eq!((entry.left(), entry.right()), (none.left(), none.right()));
}

#[test]
fn warnings_rank_above_cautions() {
    let mut vm = with_occurrences(vec![
        occ(EventKind::NoSignal, &[7], 1.0),
        occ(EventKind::FramesMissingInFile, &[], 2.0),
        clip(2, 50.0),
    ]);
    vm.faults = vec![Fault::new(FaultKind::ColorAssumed)];
    let mut h = sidebar(vm, W1440);
    h.run();
    // Warning first. In the cautions, the whole-file state, then by first time.
    let clip = top_of(&h, "CLIP");
    let color = top_of(&h, "COLOR ASSUMED");
    let silent = top_of(&h, "NO SIGNAL");
    let dropped = top_of(&h, "FRAMES MISSING IN FILE");
    assert!(clip < color && color < silent && silent < dropped);
}

#[test]
fn entries_in_a_level_rank_by_first_time() {
    let mut h = sidebar(
        with_occurrences(vec![clip(3, 9.0), clip(2, 3.0), clip(5, 6.0)]),
        W1440,
    );
    h.run();
    let tops: Vec<f32> = ["CH 2", "CH 5", "CH 3"]
        .iter()
        .map(|c| top_of(&h, c))
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
}

#[test]
fn repeat_fault_adds_a_count_not_an_entry() {
    let event = |start: f64| FaultEvent {
        kind: EventKind::Clip,
        data: EventData {
            channels: vec![2],
            peak_db: Some(-0.5),
            frames: None,
        },
        start,
        end: Some(start),
    };
    let vm = with_occurrences(group_occurrences(&[event(31.5), event(40.0), event(5.0)]));
    let mut h = sidebar(vm, W1440);
    h.run();
    assert_eq!(entries(&h), 1);
    let all = texts(&h);
    assert!(all.iter().any(|t| t == "3 TIMES, FIRST"), "{all:?}");
    // The time is the first one.
    assert!(all.iter().any(|t| t == "00:00:05.000"), "{all:?}");
}

#[test]
fn entry_shows_range_for_a_fault_that_spans_frames() {
    let ranged = Occurrence {
        first_end: Some(32.0),
        ..clip(2, 31.5)
    };
    let active = Occurrence {
        first_end: None,
        ..occ(EventKind::NoSignal, &[7], 2.0)
    };
    let point = clip(3, 10.0);
    let mut h = sidebar(with_occurrences(vec![ranged, active, point]), W1440);
    h.run();
    let all = texts(&h);
    assert!(all.iter().any(|t| t == "00:00:31.500"));
    assert!(all.iter().any(|t| t == "TO 00:00:32.000"), "{all:?}");
    assert!(all.iter().any(|t| t == "FROM 00:00:02.000"), "{all:?}");
    assert_eq!(all.iter().filter(|t| t.starts_with("TO ")).count(), 1);
    assert_eq!(all.iter().filter(|t| t.starts_with("FROM ")).count(), 1);
}

#[test]
fn entry_press_goes_to_first_start() {
    let mut vm = with_occurrences(vec![clip(2, 31.5), occ(EventKind::NoSignal, &[7], 2.0)]);
    vm.faults = vec![Fault::new(FaultKind::ColorAssumed)];
    let mut h = sidebar(vm, W1440);
    h.get_by_label_contains("CH 2").click();
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(31.5)]);
    h.get_by_label_contains("CH 7").click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::SeekTo(31.5), Action::SeekTo(2.0)]
    );
    // A whole-file state opens its tab.
    h.get_by_label_contains("COLOR ASSUMED").click();
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ShowTab(Tab::Color)));
    assert_eq!(h.state().view.tab, Tab::Color);
}

#[test]
fn entry_press_with_keyboard() {
    let mut h = sidebar(with_occurrences(vec![clip(2, 31.5)]), W1440);
    h.run();
    h.get_by_label_contains("CH 2").focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(31.5)]);
}

#[test]
fn entry_stays_after_level_returns() {
    // The meters show no silence now (testing::normal_file), and the record still has it.
    let mut vm = with_occurrences(vec![occ(EventKind::NoSignal, &[7], 2.0)]);
    vm.audio = testing::normal_file().audio;
    assert!(vm.audio.channels.iter().all(|c| !c.silent));
    let mut h = sidebar(vm, W1440);
    h.run();
    assert_eq!(entries(&h), 1);
    assert!(texts(&h).iter().any(|t| t == "NO SIGNAL"));
}

#[test]
fn sidebar_scrolls_when_entries_do_not_fit() {
    let list: Vec<Occurrence> = (1..=32).map(|n| clip(n, n as f64)).collect();
    let mut h = sidebar(with_occurrences(list), W1280);
    h.run();
    let r = region(W1280);
    let last = h.get_by_label_contains("CH 32 ").rect();
    assert!(last.top() > r.bottom(), "{last:?} is not below {r:?}");
    h.hover_at(r.center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -10_000.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(20);
    let last = h.get_by_label_contains("CH 32 ").rect();
    assert!(
        r.contains_rect(last),
        "scroll did not bring {last:?} into {r:?}"
    );
    h.get_by_label_contains("CH 32 ").click();
    h.run();
    assert_eq!(h.state().actions, [Action::SeekTo(32.0)]);
}

#[test]
fn entry_shows_data_for_each_kind() {
    let tp = Occurrence {
        peak_db: Some(0.3),
        ..occ(EventKind::TruePeak, &[1, 2], 5.0)
    };
    let drops = Occurrence {
        frames: Some(12),
        ..occ(EventKind::FramesMissingInFile, &[], 6.0)
    };
    let bad = Occurrence {
        frames: Some(1),
        ..occ(EventKind::DecodeError, &[], 7.0)
    };
    let mut h = sidebar(with_occurrences(vec![tp, drops, bad]), W1440);
    h.run();
    let all = texts(&h);
    for want in [
        "TRUE PEAK",
        "CH 1+2  \u{2009}  +0.3 dBTP",
        "12 FRAMES",
        "1 FRAME",
    ] {
        assert!(all.iter().any(|t| t == want), "{want} missing in {all:?}");
    }
}

#[test]
fn entry_long_kind_wraps_inside_the_entry() {
    let mut h = sidebar(
        with_faults(vec![
            Fault::new(FaultKind::NoAudioInputPermission),
            Fault::new(FaultKind::MoreThan32Channels(12)),
        ]),
        W1440,
    );
    h.run();
    let more = labels::more_than_32_channels(12);
    for label in [labels::NO_AUDIO_INPUT_PERMISSION, &more] {
        let row = h.get_by_label_contains(label).rect();
        let painted: Vec<Rect> = text_rects(&h)
            .into_iter()
            .filter(|(t, _)| t == label)
            .map(|(_, r)| r)
            .collect();
        assert_eq!(painted.len(), 1, "{label} painted once");
        assert!(
            row.contains_rect(painted[0]),
            "{label} runs out of its entry"
        );
    }
}

#[test]
fn entry_has_level_bar_and_control_fill() {
    let mut h = sidebar(
        with_occurrences(vec![clip(2, 1.0), occ(EventKind::NoSignal, &[7], 2.0)]),
        W1440,
    );
    h.run();
    for (part, bar_color) in [("CLIP", theme::LAMP_ERROR), ("NO SIGNAL", theme::LAMP_WARN)] {
        let row = h.get_by_label_contains(part).rect();
        assert_eq!(fills_at(&h, row), [theme::SURFACE_CONTROL], "{part} fill");
        let bar = Rect::from_min_size(row.min, vec2(theme::ALARM_LEVEL_BAR_WIDTH, row.height()));
        assert_eq!(fills_at(&h, bar), [bar_color], "{part} level bar");
        assert_eq!(text_color(&h, part), Some(theme::TEXT));
    }
}

#[test]
fn sidebar_empty_shows_no_alarm_dark() {
    for vm in [testing::normal_file(), testing::empty()] {
        let mut h = sidebar(vm, W1440);
        h.run();
        let r = h.get_by_label(labels::NO_ALARM).rect();
        assert_eq!(fills_at(&h, r), [theme::SURFACE_BASE]);
        assert_eq!(text_color(&h, labels::NO_ALARM), Some(theme::TEXT_DISABLED));
        h.get_by_label(labels::NO_ALARM).click();
        h.run();
        assert!(h.state().actions.is_empty());
    }
}

#[test]
fn hover_on_a_mark_scrolls_its_entry_into_view() {
    let size = W1280;
    // Thirty clips on thirty channels: the last entry is far below the sidebar's last row.
    let all: Vec<Occurrence> = (1..=30).map(|c| clip(c, f64::from(c as u32))).collect();
    let mut h = sidebar(with_occurrences(all), size);
    h.run();
    let area = region(size);
    let last = h.get_by_label_contains("CH 30").rect();
    assert!(
        last.top() >= area.bottom(),
        "{last:?} is already in {area:?}"
    );
    h.state_mut().view.hovered_event = Some(anyplay_ui::shell::EventKey {
        kind: EventKind::Clip,
        channels: vec![30],
    });
    h.run();
    h.run();
    let last = h.get_by_label_contains("CH 30").rect();
    assert!(area.contains_rect(last), "{last:?} not in {area:?}");
}

#[test]
fn player_drop_entry_says_it_is_the_player() {
    let drops = Occurrence {
        frames: Some(5),
        ..occ(EventKind::PlayerDroppedFrames, &[], 6.0)
    };
    let mut h = sidebar(with_occurrences(vec![drops.clone()]), W1440);
    h.run();
    let all = texts(&h);
    for want in [
        labels::PLAYER_DROPPED_FRAMES,
        "5 FRAMES",
        labels::TURN_ON_HARDWARE_DECODE,
    ] {
        assert!(all.iter().any(|t| t == want), "{want} missing in {all:?}");
    }
    assert!(!all.iter().any(|t| t == labels::FRAMES_MISSING_IN_FILE));
    // Grey, not a caution: its bar is not the warn lamp.
    let vm = with_occurrences(vec![drops]);
    let entries = alarm_sidebar::entries(&vm);
    assert_eq!(entries[0].level, Level::Info);
}

fn drops_with_setting(hardware_decode: bool, decoder: Option<&str>) -> ViewModel {
    let mut vm = with_occurrences(vec![Occurrence {
        frames: Some(5),
        ..occ(EventKind::PlayerDroppedFrames, &[], 6.0)
    }]);
    vm.settings.hardware_decode = hardware_decode;
    vm.tabs.video.hardware_decoder = decoder.map(str::to_owned);
    vm
}

fn shows_hint(vm: ViewModel) -> bool {
    let mut h = sidebar(vm, W1440);
    h.run();
    texts(&h)
        .iter()
        .any(|t| t == labels::TURN_ON_HARDWARE_DECODE)
}

#[test]
fn drop_hint_does_not_show_for_pictures_that_arrive_decoded() {
    let mut vm = drops_with_setting(false, None);
    vm.no_decode = true;
    assert!(!shows_hint(vm));
}

#[test]
fn drop_hint_shows_when_hardware_decode_is_off() {
    assert!(shows_hint(drops_with_setting(false, None)));
    // The setting decides, not the decoder that a previous file used.
    assert!(shows_hint(drops_with_setting(false, Some("videotoolbox"))));
    let entries = alarm_sidebar::entries(&drops_with_setting(false, None));
    assert_eq!(
        entries[0].hint.as_deref(),
        Some(labels::TURN_ON_HARDWARE_DECODE)
    );
    // Only the drop entry has the hint.
    let mut vm = drops_with_setting(false, None);
    vm.occurrences
        .push(occ(EventKind::FramesMissingInFile, &[], 2.0));
    let entries = alarm_sidebar::entries(&vm);
    let missing = entries
        .iter()
        .find(|e| e.kind == labels::FRAMES_MISSING_IN_FILE)
        .unwrap();
    assert_eq!(missing.hint, None);
}

#[test]
fn drop_hint_is_a_caution_line() {
    let mut h = sidebar(drops_with_setting(false, None), W1440);
    h.run();
    assert_eq!(
        text_color(&h, labels::TURN_ON_HARDWARE_DECODE),
        Some(theme::STATUS_WARN)
    );
    // Only the hint is yellow: the entry stays Info, with a grey bar and plain text.
    assert_eq!(
        text_color(&h, labels::PLAYER_DROPPED_FRAMES),
        Some(theme::TEXT)
    );
    let entries = alarm_sidebar::entries(&drops_with_setting(false, None));
    assert_eq!(entries[0].level, Level::Info);
    let row = h
        .get_by_label_contains(labels::PLAYER_DROPPED_FRAMES)
        .rect();
    let bar = Rect::from_min_size(row.min, vec2(theme::ALARM_LEVEL_BAR_WIDTH, row.height()));
    assert_eq!(fills_at(&h, bar), [theme::TEXT_MUTED]);
    // The hint is the last line, below the entry data.
    let rects = text_rects(&h);
    let top = |t: &str| rects.iter().find(|(s, _)| s == t).unwrap().1.top();
    assert!(top(labels::TURN_ON_HARDWARE_DECODE) > top("5 FRAMES"));
    assert!(top(labels::TURN_ON_HARDWARE_DECODE) > top("00:00:06.000"));
}

#[test]
fn no_drop_hint_when_hardware_decode_is_on() {
    assert!(!shows_hint(drops_with_setting(true, Some("videotoolbox"))));
    assert!(!shows_hint(drops_with_setting(true, Some("d3d11va"))));
    let entries = alarm_sidebar::entries(&drops_with_setting(true, Some("videotoolbox")));
    assert_eq!(entries[0].hint, None);
}

#[test]
fn no_drop_hint_when_alpha_forces_software_decode() {
    // A track with alpha, or a codec with no hardware decoder, decodes in software with the
    // setting on: no decoder name, and nothing for the operator to turn on.
    let mut vm = drops_with_setting(true, None);
    vm.picture.alpha = true;
    assert!(!shows_hint(vm));
}

#[test]
fn player_drops_rank_below_the_cautions_of_the_file() {
    let vm = with_occurrences(vec![
        occ(EventKind::PlayerDroppedFrames, &[], 1.0),
        occ(EventKind::FramesMissingInFile, &[], 9.0),
    ]);
    let entries = alarm_sidebar::entries(&vm);
    assert_eq!(entries[0].kind, labels::FRAMES_MISSING_IN_FILE);
    assert_eq!(entries[1].kind, labels::PLAYER_DROPPED_FRAMES);
}

#[test]
fn a_live_fault_with_an_occurrence_shows_once() {
    for (fault, kind, channels) in [
        (FaultKind::ChClip(2), EventKind::Clip, &[2][..]),
        (FaultKind::ChNoSignal(7), EventKind::NoSignal, &[7][..]),
        (FaultKind::TruePeak, EventKind::TruePeak, &[1, 2][..]),
        (
            FaultKind::FramesMissingInFile,
            EventKind::FramesMissingInFile,
            &[][..],
        ),
        (FaultKind::DecodeError, EventKind::DecodeError, &[][..]),
    ] {
        let mut vm = with_occurrences(vec![occ(kind, channels, 5.0)]);
        vm.faults = vec![Fault::at(fault.clone(), 5.0)];
        let list = alarm_sidebar::entries(&vm);
        assert_eq!(list.len(), 1, "{fault:?}: {list:?}");
        assert!(list[0].key.is_some(), "{fault:?}: the occurrence stays");
    }
}

#[test]
fn a_live_fault_that_no_occurrence_covers_keeps_its_entry() {
    for (fault, label) in [
        // Another channel, and the same channel with another kind.
        (FaultKind::ChClip(3), labels::ch_clip(3)),
        (FaultKind::ChNoSignal(2), labels::ch_no_signal(2)),
        (FaultKind::ColorAssumed, labels::COLOR_ASSUMED.to_owned()),
    ] {
        let mut vm = with_occurrences(vec![clip(2, 5.0)]);
        vm.faults = vec![Fault::new(fault)];
        let list = alarm_sidebar::entries(&vm);
        assert_eq!(list.len(), 2, "{label}: {list:?}");
        assert!(list.iter().any(|e| e.kind == label), "{label}: {list:?}");
    }
}

#[test]
fn entry_names_its_channel_set() {
    let vm = with_occurrences(Vec::new());
    let data = |channels: &[usize]| {
        alarm_sidebar::occurrence_entry(&vm, &occ(EventKind::NoSignal, channels, 1.0)).data
    };
    assert_eq!(data(&[2]).as_deref(), Some("CH 2"));
    assert_eq!(data(&[1, 2]).as_deref(), Some("CH 1+2"));
    assert_eq!(data(&[1, 3]).as_deref(), Some("CH 1,3"));
    assert_eq!(
        data(&(1..=16).collect::<Vec<_>>()).as_deref(),
        Some("CH 1-16")
    );
    assert_eq!(data(&[1, 2, 5]).as_deref(), Some("CH 1,2,5"));
    // A stream that lost its sender has no channel to name.
    let stream = alarm_sidebar::occurrence_entry(&vm, &occ(EventKind::StreamNoSignal, &[], 1.0));
    assert_eq!(
        (stream.kind.as_str(), stream.data),
        (labels::NO_SIGNAL, None)
    );
    assert_eq!(stream.level, Level::Warning);
}

#[test]
fn entry_gives_its_count_only_above_one() {
    let vm = with_occurrences(Vec::new());
    for (count, want) in [(1, None), (2, Some(labels::times_first(2)))] {
        let o = Occurrence {
            count,
            ..clip(2, 5.0)
        };
        assert_eq!(alarm_sidebar::occurrence_entry(&vm, &o).count, want);
    }
}

#[test]
fn slow_decode_hint_gives_both_rates_whatever_the_setting() {
    for hardware_decode in [true, false] {
        let mut vm = drops_with_setting(hardware_decode, None);
        vm.slow_decode = Some((41.26, 59.94));
        let list = alarm_sidebar::entries(&vm);
        let hint = list.iter().find_map(|e| e.hint.clone()).expect("a hint");
        assert_eq!(hint, labels::decode_slow(41.26, 59.94));
        assert!(hint.contains("41.3") && hint.contains("59.94"), "{hint}");
    }
}

/// The clip labels that the sidebar painted.
fn painted(h: &Harness<'_, Panel>) -> Vec<String> {
    texts(h)
        .into_iter()
        .filter(|t| t.starts_with("CH "))
        .collect()
}

#[test]
fn sidebar_paints_only_the_rows_in_view() {
    let all: Vec<Occurrence> = (1..=200).map(|n| clip(n, n as f64)).collect();
    let mut h = sidebar(with_occurrences(all), W1280);
    h.run();
    let first = painted(&h);
    assert!((3..20).contains(&first.len()), "{first:?}");
    assert!(first[0].starts_with("CH 1 "), "{first:?}");
    // A row out of view is still a widget, for Tab and for a screen reader.
    assert_eq!(entries(&h), 200);
    h.state_mut().view.hovered_event = Some(anyplay_ui::shell::EventKey {
        kind: EventKind::Clip,
        channels: vec![150],
    });
    h.run_steps(60);
    let later = painted(&h);
    assert!(later.iter().any(|t| t.starts_with("CH 150 ")), "{later:?}");
    assert!(!later.iter().any(|t| t.starts_with("CH 1 ")), "{later:?}");
}

#[test]
fn sidebar_follows_its_content() {
    let mut h = sidebar(with_occurrences(vec![clip(2, 1.0)]), W1440);
    h.run();
    h.state_mut().vm.occurrences[0].count = 3;
    h.run();
    let want = labels::times_first(3);
    assert!(texts(&h).contains(&want), "{:?}", texts(&h));
}

/// The rows are kept between frames, and their times come from the timecode of the file.
#[test]
fn sidebar_follows_the_timecode_of_the_file() {
    let vm = with_occurrences(vec![clip(2, 1.0)]);
    let mut h = sidebar(vm.clone(), W1440);
    h.run();
    let before = texts(&h);
    let mut vm = vm;
    vm.transport.frame_rate = Some(25.0);
    vm.transport.timecode = "10:20:30:00".into();
    h.state_mut().vm = vm.clone();
    h.run();
    let mut new = sidebar(vm, W1440);
    new.run();
    assert_ne!(texts(&new), before, "the timecode is in the rows");
    assert_eq!(texts(&h), texts(&new));
}

/// The panel gets a new width with the same alarms, as when it moves to another place.
#[test]
fn sidebar_wraps_again_at_a_new_width() {
    let vm = with_faults(vec![Fault::new(FaultKind::FramesMissingInFile)]);
    let pick = |r: &Regions| {
        let narrow = r.right.width() < 500.0;
        r.alarms
            .with_max_x(r.alarms.left() + if narrow { 90.0 } else { 300.0 })
    };
    let mut h = harness(vm, W1440, pick, alarm_sidebar::show);
    h.run();
    let wide = h.get_by_label_contains("FRAMES").rect();
    h.set_size(vec2(W1280[0], W1280[1]));
    h.run();
    let narrow = h.get_by_label_contains("FRAMES").rect();
    assert!(narrow.width() < wide.width());
    assert!(narrow.height() > wide.height(), "{narrow:?} after {wide:?}");
}
