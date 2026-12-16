mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{timeline, transport};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn region(size: [f32; 2]) -> Regions {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1])))
}

fn band<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.transport, transport::show)
}

fn line<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.timeline, timeline::show)
}

#[test]
fn transport_buttons_return_actions() {
    let mut h = band(testing::normal_file(), W1440);
    let expected = [
        (labels::GO_TO_START, Action::GoToStart),
        (labels::STEP_BACK, Action::StepBack),
        (labels::PLAY_BACKWARD, Action::PlayBackward),
        (labels::PAUSE, Action::Pause),
        (labels::PLAY_FORWARD, Action::ShuttleForward),
        (labels::STEP_FORWARD, Action::StepForward),
        (labels::GO_TO_END, Action::GoToEnd),
    ];
    for (n, (label, action)) in expected.iter().enumerate() {
        h.get_by_label(label).click();
        h.run();
        assert_eq!(h.state().actions.len(), n + 1, "{label}");
        assert_eq!(h.state().actions.last(), Some(action), "{label}");
    }
    // PAUSE keeps its label and action while a play runs.
    let mut h = band(playing(), W1440);
    h.get_by_label(labels::PAUSE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::Pause]);
}

const SEVEN: [&str; 7] = [
    labels::GO_TO_START,
    labels::STEP_BACK,
    labels::PLAY_BACKWARD,
    labels::PAUSE,
    labels::PLAY_FORWARD,
    labels::STEP_FORWARD,
    labels::GO_TO_END,
];

#[test]
fn transport_has_seven_buttons_in_order() {
    let h = band(testing::normal_file(), W1440);
    let rects: Vec<Rect> = SEVEN.iter().map(|l| h.get_by_label(l).rect()).collect();
    for pair in rects.windows(2) {
        assert_eq!(
            pair[1].left() - pair[0].right(),
            theme::SPACE_4,
            "gap between buttons"
        );
    }
    // PAUSE is one button for the whole play: no PLAY or STOP button comes and goes.
    for state in [testing::normal_file(), playing()] {
        let h = band(state, W1440);
        for gone in [labels::PLAY, labels::STOP] {
            assert!(h.query_by_label(gone).is_none(), "{gone}");
        }
        assert_eq!(h.query_all_by_label(labels::PAUSE).count(), 1);
    }
}

#[test]
fn seven_buttons_fit_at_1280() {
    let mut vm = drop_frame();
    vm.transport.timecode = "~10:04:41;13".into();
    vm.transport.frame_approximate = true;
    let mut h = band(vm, W1280);
    h.run();
    let r = region(W1280).transport;
    let rects: Vec<Rect> = SEVEN.iter().map(|l| h.get_by_label(l).rect()).collect();
    for (label, rect) in SEVEN.iter().zip(&rects) {
        assert!(r.contains_rect(*rect), "{label}: {rect:?}");
    }
    let speed = speed_button(&h);
    let end = rects[6].right();
    for (text, rect) in text_rects(&h) {
        if rect.right() > end && !rect.intersects(speed) {
            assert!(
                rect.left() >= end,
                "{text:?} overlaps the buttons: {rect:?}"
            );
            assert!(rect.right() <= speed.left(), "{text:?} under SPEED");
        }
    }
    // The labels fit their buttons (the fit rule of ticket 075): no caption is cut.
    for (label, caption) in [
        (labels::PLAY_BACKWARD, "BACKWARD"),
        (labels::PAUSE, "PAUSE"),
        (labels::PLAY_FORWARD, "FORWARD"),
    ] {
        let button = h.get_by_label(label).rect();
        let cap = text_rect(&h, caption);
        assert!(cap.width() <= button.width() - 8.0, "{label}: {cap:?}");
    }
}

#[test]
fn transport_button_sizes() {
    let h = band(testing::normal_file(), W1440);
    let expected = [
        (labels::GO_TO_START, 48.0),
        (labels::STEP_BACK, 48.0),
        (labels::PLAY_BACKWARD, 68.0),
        (labels::PAUSE, 48.0),
        (labels::PLAY_FORWARD, 68.0),
        (labels::STEP_FORWARD, 48.0),
        (labels::GO_TO_END, 48.0),
    ];
    for (label, width) in expected {
        let r = h.get_by_label(label).rect();
        assert_eq!((r.width(), r.height()), (width, 64.0), "{label}");
    }
}

fn playing() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.playing = true;
    vm
}

fn is_selected(h: &Harness<Panel>, label: &str) -> bool {
    let r = h.get_by_label(label).rect();
    let latch_border = strokes_at(h, r).contains(&theme::LATCH);
    let latch_icon = polygon_fills_in(h, r).contains(&theme::TEXT_ON_LATCH);
    assert_eq!(
        latch_border, latch_icon,
        "{label}: border and icon disagree"
    );
    assert!(
        !strokes_at(h, r).contains(&theme::ACCENT),
        "{label}: accent on a latched control"
    );
    latch_border
}

#[test]
fn transport_active_button_is_selected() {
    let mut h = band(playing(), W1440);
    h.run();
    assert!(
        is_selected(&h, labels::PLAY_FORWARD),
        "FORWARD is selected while a forward play runs"
    );
    assert!(!is_selected(&h, labels::PLAY_BACKWARD));
    assert!(!is_selected(&h, labels::PAUSE));

    let mut h = band(testing::normal_file(), W1440);
    h.run();
    for label in SEVEN {
        assert!(
            !is_selected(&h, label),
            "{label}: nothing is selected on a held frame"
        );
    }

    let mut vm = playing();
    vm.transport.speed = -2.0;
    let mut h = band(vm, W1440);
    h.run();
    assert!(is_selected(&h, labels::PLAY_BACKWARD));
    assert!(!is_selected(&h, labels::PLAY_FORWARD));

    let mut vm = playing();
    vm.transport.speed = 4.0;
    let mut h = band(vm, W1440);
    h.run();
    assert!(
        is_selected(&h, labels::PLAY_FORWARD),
        "a forward shuttle selects FORWARD"
    );
}

fn seek_actions(h: &Harness<Panel>) -> Vec<Action> {
    h.state().actions.clone()
}

fn track(size: [f32; 2]) -> Rect {
    timeline::track_rect(region(size).timeline)
}

fn at_fraction(size: [f32; 2], f: f32) -> Pos2 {
    let t = track(size);
    Pos2::new(t.left() + f * t.width(), t.center().y)
}

fn assert_seek(action: &Action, seconds: f64) {
    match action {
        Action::SeekTo(t) | Action::Scrub(t) => {
            assert!((t - seconds).abs() < 1e-3, "{action:?} is not {seconds}")
        }
        other => panic!("not a seek: {other:?}"),
    }
}

#[test]
fn timeline_press_returns_seek() {
    for size in [W1440, W1280] {
        let mut h = line(testing::normal_file(), size);
        h.run();
        let p = at_fraction(size, 0.25);
        h.hover_at(p);
        h.run();
        h.drag_at(p);
        h.run();
        // On press, before any release.
        let actions = seek_actions(&h);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_seek(&actions[0], 30.0);
        assert!(matches!(actions[0], Action::SeekTo(_)));
        h.drop_at(p);
        h.run();
        assert_eq!(
            seek_actions(&h).len(),
            1,
            "a release with no move adds a seek"
        );
    }
}

#[test]
fn timeline_drag_returns_scrub() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    h.run();
    let start = at_fraction(size, 0.10);
    h.hover_at(start);
    h.run();
    h.drag_at(start);
    h.run();
    for f in [0.30, 0.60] {
        h.hover_at(at_fraction(size, f));
        h.run();
    }
    h.drop_at(at_fraction(size, 0.60));
    h.run();
    let a = seek_actions(&h);
    assert_eq!(a.len(), 4, "{a:?}");
    assert!(matches!(a[0], Action::SeekTo(_)));
    assert!(matches!(a[1], Action::Scrub(_)));
    assert!(matches!(a[2], Action::Scrub(_)));
    assert!(matches!(a[3], Action::SeekTo(_)), "a drag ends with a seek");
    assert_seek(&a[0], 12.0);
    assert_seek(&a[1], 36.0);
    assert_seek(&a[2], 72.0);
    assert_seek(&a[3], 72.0);
    assert!(h.state().view.scrub.is_none());
}

#[test]
fn timeline_drag_past_the_ends_clamps() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    h.run();
    let p = at_fraction(size, 0.5);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.hover_at(Pos2::new(5000.0 / 5.0, p.y));
    h.run();
    h.hover_at(Pos2::new(1.0, p.y));
    h.run();
    h.drop_at(Pos2::new(1.0, p.y));
    h.run();
    let last = seek_actions(&h).pop().unwrap();
    assert_seek(&last, 0.0);
}

#[test]
fn timeline_ignores_press_outside_the_track() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    h.run();
    let outside = Pos2::new(track(size).center().x, region(size).picture.center().y);
    h.hover_at(outside);
    h.run();
    h.drag_at(outside);
    h.run();
    h.drop_at(outside);
    h.run();
    assert!(seek_actions(&h).is_empty());
}

#[test]
fn timeline_fault_marks() {
    let size = W1440;
    let mut vm = testing::normal_file();
    vm.marks = vec![
        Mark {
            seconds: 30.0,
            level: Level::Warning,
        },
        Mark {
            seconds: 90.0,
            level: Level::Caution,
        },
    ];
    let mut h = line(vm, size);
    h.run();
    let t = track(size);
    for (seconds, color) in [(30.0, theme::LAMP_ERROR), (90.0, theme::LAMP_WARN)] {
        let x = t.left() + (seconds / 120.0) as f32 * t.width();
        let found = shapes(&h).into_iter().any(|s| match s {
            egui::Shape::Rect(r) => {
                r.fill == color
                    && r.rect.width() == 4.0
                    && r.rect.height() == 12.0
                    && r.rect.top() == t.top()
                    && (r.rect.center().x - x).abs() < 0.01
            }
            _ => false,
        });
        assert!(found, "no mark at {seconds} s with {color:?}");
    }
}

#[test]
fn timeline_draws_track_played_part_and_playhead() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    h.run();
    let t = track(size);
    assert_eq!(t.height(), theme::TIMELINE_HEIGHT);
    assert_eq!(fills_at(&h, t), [theme::SURFACE_CONTROL]);
    // Position 12 s of 120 s.
    let x = t.left() + 0.1 * t.width();
    let played = Rect::from_min_max(t.min, Pos2::new(x, t.bottom()));
    assert_eq!(fills_at(&h, played), [theme::SURFACE_HOVER]);
    // A 2 px line from the playhead tag over the top of the track to 4 px below it.
    let half = theme::TIMELINE_PLAYHEAD_WIDTH / 2.0;
    let head = shapes(&h).into_iter().find_map(|s| match s {
        egui::Shape::Rect(r)
            if r.fill == theme::TEXT && r.rect.left() == x - half && r.rect.right() == x + half =>
        {
            Some(r.rect)
        }
        _ => None,
    });
    let head = head.expect("no playhead line");
    assert!(
        head.top() <= t.top() + theme::TIMELINE_TAG_HEIGHT,
        "{head:?}"
    );
    assert_eq!(head.bottom(), t.bottom() + 4.0);
}

fn drop_frame() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.timecode = "10:04:41;13".into();
    vm.transport.drop_frame = true;
    vm.transport.frame_rate = Some(29.97);
    vm
}

#[test]
fn readout_shows_df_in_the_caption_only() {
    for size in [W1440, W1280] {
        let mut h = band(drop_frame(), size);
        h.run();
        let all = texts(&h);
        assert!(all.iter().any(|t| t == "10:04:41;13"), "{all:?}");
        assert!(
            !all.iter()
                .any(|t| t.contains("29.97") || t.contains(labels::FPS)),
            "the frame rate left the readout: {all:?}"
        );
    }
}

#[test]
fn readout_approximate_mark() {
    let mut vm = testing::normal_file();
    vm.transport.frame_approximate = true;
    let mut h = band(vm, W1440);
    h.run();
    assert!(
        texts(&h).iter().any(|t| t.contains("~300")),
        "{:?}",
        texts(&h)
    );
    let mut h = band(testing::normal_file(), W1440);
    h.run();
    let all = texts(&h);
    assert!(all.iter().any(|t| t.contains("300")));
    assert!(!all.iter().any(|t| t.contains('~')), "{all:?}");
}

#[test]
fn readout_units() {
    for size in [W1440, W1280] {
        let mut vm = testing::normal_file();
        vm.transport.speed = 2.0;
        let mut h = band(vm, size);
        h.run();
        let all = texts(&h);
        assert!(all.iter().any(|t| t == "FRAME 300"), "{size:?}: {all:?}");
        assert!(
            all.iter().any(|t| t.contains("2.00\u{00d7}")),
            "{size:?}: {all:?}"
        );
    }
}

#[test]
fn readout_fits_beside_the_buttons_at_every_size() {
    for size in [W1440, W1280] {
        for vm in [testing::normal_file(), drop_frame()] {
            let mut h = band(vm, size);
            h.run();
            let r = region(size).transport;
            let buttons_right = h.get_by_label(labels::GO_TO_END).rect().right();
            for (text, rect) in text_rects(&h) {
                if rect.right() <= buttons_right {
                    continue;
                }
                assert!(
                    rect.right() <= r.right() - theme::SPACE_5 + 0.5,
                    "{size:?}: {text:?} runs past the band: {rect:?}"
                );
                assert!(
                    rect.left() >= buttons_right,
                    "{size:?}: {text:?} overlaps the buttons: {rect:?}"
                );
            }
            for label in [labels::GO_TO_START, labels::GO_TO_END] {
                let b = h.get_by_label(label).rect();
                assert!(r.contains_rect(b), "{size:?}: {label} outside the band");
            }
        }
    }
}

#[test]
fn live_mode_draws_no_transport_buttons() {
    let mut h = band(testing::live(), W1440);
    h.run();
    for label in [
        labels::GO_TO_START,
        labels::STEP_BACK,
        labels::PLAY_BACKWARD,
        labels::PAUSE,
        labels::PLAY_FORWARD,
        labels::STEP_FORWARD,
        labels::GO_TO_END,
        labels::SPEED,
    ] {
        assert!(h.query_by_label(label).is_none(), "{label} in live mode");
    }
    let all = texts(&h);
    for caption in [
        labels::CAPTION_START,
        labels::CAPTION_END,
        labels::CAPTION_BACKWARD,
    ] {
        assert!(!all.iter().any(|t| t == caption), "{caption}: {all:?}");
    }
    // The readout block sits at the left, where the first button was.
    let (_, r) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::TIME_SINCE_OPEN)
        .expect("caption");
    assert!(r.left() <= theme::SPACE_5 + 1.0, "{r:?}");
}

#[test]
fn live_readout_has_no_frame_field() {
    let mut h = band(testing::live(), W1440);
    h.run();
    let all = texts(&h);
    assert!(all.iter().any(|t| t == "00:00:07"), "{all:?}");
    assert!(!all.iter().any(|t| t == "00:00:07:12"), "{all:?}");
    assert!(all.iter().any(|t| t == labels::TIME_SINCE_OPEN), "{all:?}");
    assert!(
        !all.iter()
            .any(|t| t.contains(labels::FRAME) && t != labels::FRAME),
        "live has no frame line: {all:?}"
    );
}

#[test]
fn empty_readout_shows_dashes() {
    let mut h = band(testing::empty(), W1440);
    h.run();
    let all = texts(&h);
    assert!(all.iter().any(|t| t == "--:--:--:--"), "{all:?}");
    assert_eq!(
        text_color(&h, "--:--:--:--"),
        Some(theme::TEXT_DISABLED),
        "disabled text"
    );
}

#[test]
fn timeline_draws_nothing_to_press_in_live() {
    let size = W1440;
    let mut h = line(testing::live(), size);
    h.run();
    let p = at_fraction(size, 0.5);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    // The live input bar sits there now. A press may open a selector, but it never seeks.
    let seeks: Vec<_> = seek_actions(&h)
        .into_iter()
        .filter(|a| matches!(a, Action::SeekTo(_) | Action::Scrub(_)))
        .collect();
    assert!(seeks.is_empty(), "{seeks:?}");
    assert!(h.state().view.scrub.is_none());
}

#[test]
fn tick_labels_follow_the_duration() {
    assert_eq!(
        timeline::tick_labels(5.0),
        ["00:00", "00:01", "00:02", "00:03", "00:04", "00:05"]
    );
    assert_eq!(
        timeline::tick_labels(720.0),
        [
            "00:00", "02:00", "04:00", "06:00", "08:00", "10:00", "12:00"
        ]
    );
    assert_eq!(
        timeline::tick_labels(7200.0)[..3],
        ["0:00:00", "0:30:00", "1:00:00"]
    );
    assert_eq!(timeline::tick_labels(0.4), ["00:00"]);
    assert!(timeline::tick_labels(0.0).is_empty());
    assert!(timeline::tick_labels(f64::NAN).is_empty());
    assert!(timeline::tick_labels(-4.0).is_empty());
    // Ticks sit at their true time, not at even divisions of the file.
    let t = timeline::ticks(95.0);
    assert_eq!(t.last().unwrap().1, "01:30");
    assert_eq!(t.last().unwrap().0, 90.0);
}

#[test]
fn tick_labels_never_repeat_and_stay_between_five_and_eight() {
    let mut d = 1.0;
    while d <= 36000.0 {
        let labels = timeline::tick_labels(d);
        let mut sorted = labels.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len(), "duplicate at {d} s: {labels:?}");
        assert!(labels.len() <= 8, "{d} s: {labels:?}");
        if d >= 5.0 {
            assert!(labels.len() >= 4, "{d} s: {labels:?}");
        }
        d += 0.7;
    }
}

#[test]
fn timeline_draws_the_tick_labels_in_text_secondary() {
    let mut vm = testing::normal_file();
    vm.transport.duration = 720.0;
    let h = line(vm, W1440);
    let shown = texts(&h);
    // The label at the end of the file stays and takes the place of 01:10:00:05, which it would touch.
    for l in ["01:00:00:05", "01:06:00:05", "01:12:00:05"] {
        assert!(shown.iter().any(|t| t == l), "{l} in {shown:?}");
        assert_eq!(text_color(&h, l), Some(theme::TEXT_MUTED), "{l}");
    }
    // They sit inside the 36 px track, left to right in order.
    let r = region(W1440).timeline;
    let track = timeline::track_rect(r);
    let rects = text_rects(&h);
    let at = |l: &str| rects.iter().find(|(t, _)| t == l).map(|(_, r)| *r).unwrap();
    assert!(track.contains_rect(at("01:00:00:05")) && track.contains_rect(at("01:12:00:05")));
    assert!(at("01:00:00:05").right() < at("01:06:00:05").left());
    assert!(at("01:06:00:05").right() < at("01:12:00:05").left());
    // No duration, no labels (the Empty state).
    let h = line(testing::empty(), W1440);
    assert!(!texts(&h).iter().any(|t| t.contains(':')));
}

// The speed button. These tests step one frame at a time with a short frame time, so the
// double-click window (egui's 0.3 s) is measured in frames that the test controls.

const DT: f32 = 0.05;
const DOUBLE_CLICK: f32 = 0.3;
const MENU: [(f32, &str); 6] = [
    (0.25, "0.25\u{00d7}"),
    (0.5, "0.50\u{00d7}"),
    (1.0, "1.00\u{00d7}"),
    (1.5, "1.50\u{00d7}"),
    (2.0, "2.00\u{00d7}"),
    (4.0, "4.00\u{00d7}"),
];

/// The panel harness of `common` with a fixed frame time.
fn harness_dt<'a>(
    vm: ViewModel,
    size: [f32; 2],
    pick: Pick,
    show: Show,
    dt: f32,
) -> Harness<'a, Panel> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(dt)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            move |ui, panel| {
                let rect = pick(&Regions::of(ui.ctx().content_rect()));
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        )
}

fn speed_band<'a>(speed: f32, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut vm = testing::normal_file();
    vm.transport.speed = speed;
    vm.transport.playing = true;
    let mut h = harness_dt(vm, size, |r| r.transport, transport::show, DT);
    h.run();
    h
}

fn speed_button(h: &Harness<Panel>) -> Rect {
    h.get_by_label(labels::SPEED).rect()
}

/// Runs `n` frames with no input.
fn frames(h: &mut Harness<Panel>, n: usize) {
    for _ in 0..n {
        h.step();
    }
}

fn press(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
}

fn move_to(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.step();
}

fn release(h: &mut Harness<Panel>, p: Pos2) {
    h.drop_at(p);
    h.step();
}

fn click(h: &mut Harness<Panel>, p: Pos2) {
    press(h, p);
    release(h, p);
}

fn speeds(h: &Harness<Panel>) -> Vec<f32> {
    h.state()
        .actions
        .iter()
        .map(|a| match a {
            Action::SetSpeed(s) => *s,
            other => panic!("not a speed: {other:?}"),
        })
        .collect()
}

fn menu_open(h: &Harness<Panel>) -> bool {
    let shown = MENU
        .iter()
        .filter(|(_, l)| h.query_by_label(l).is_some())
        .count();
    assert!(shown == 0 || shown == MENU.len(), "{shown} menu entries");
    assert_eq!(h.state().view.speed_menu, shown > 0, "view state and menu");
    shown > 0
}

/// Frames after a release that still end inside the double-click window.
fn frames_inside_window() -> usize {
    (DOUBLE_CLICK / DT) as usize - 2
}

#[test]
fn speed_drag_right_raises_speed_in_steps() {
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(11.0, 0.0));
    assert!(speeds(&h).is_empty(), "less than one 12 px step");
    move_to(&mut h, c + vec2(12.0, 0.0));
    move_to(&mut h, c + vec2(30.0, 0.0));
    move_to(&mut h, c + vec2(36.0, 0.0));
    move_to(&mut h, c + vec2(-12.0, 0.0));
    release(&mut h, c + vec2(-12.0, 0.0));
    assert_eq!(speeds(&h), [1.25, 1.5, 1.75, 0.75]);
    frames(&mut h, 10);
    assert!(!menu_open(&h), "a drag never opens the menu");
    assert!(h.state().view.speed_drag.is_none());

    // A drag that starts while playing backward keeps the sign: right is faster backward.
    let mut h = speed_band(-2.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(24.0, 0.0));
    move_to(&mut h, c + vec2(-12.0, 0.0));
    release(&mut h, c + vec2(-12.0, 0.0));
    assert_eq!(speeds(&h), [-2.5, -1.75]);

    // The same works at the smallest window, where the band is tight.
    let mut h = speed_band(1.0, W1280);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(24.0, 0.0));
    release(&mut h, c + vec2(24.0, 0.0));
    assert_eq!(speeds(&h), [1.5]);
}

#[test]
fn speed_drag_clamps_to_range() {
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    for x in [100.0, 400.0, 1000.0] {
        move_to(&mut h, Pos2::new(c.x + x, c.y));
    }
    assert_eq!(speeds(&h).last(), Some(&4.0), "4x at most");
    for x in [-100.0, -400.0, -1000.0] {
        move_to(&mut h, Pos2::new(c.x + x, c.y));
    }
    release(&mut h, Pos2::new(c.x - 1000.0, c.y));
    assert_eq!(speeds(&h).last(), Some(&0.25), "0.25x at least");
    assert!(
        speeds(&h).iter().all(|s| (0.25..=4.0).contains(s)),
        "{:?}",
        speeds(&h)
    );
    // Each value is sent once: the same step does not repeat.
    let all = speeds(&h);
    assert!(all.windows(2).all(|w| w[0] != w[1]), "{all:?}");

    // J at 8x is past the range: a drag starts from 4x backward and stays in range.
    let mut h = speed_band(-8.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(-12.0, 0.0));
    move_to(&mut h, c + vec2(48.0, 0.0));
    release(&mut h, c + vec2(48.0, 0.0));
    assert_eq!(speeds(&h), [-3.75, -4.0]);
}

#[test]
fn speed_small_press_is_a_click() {
    for (dx, dy) in [(3.0, 0.0), (-3.0, 2.0), (0.0, 3.5)] {
        let mut h = speed_band(1.0, W1440);
        let c = speed_button(&h).center();
        press(&mut h, c);
        move_to(&mut h, c + vec2(dx, dy));
        release(&mut h, c + vec2(dx, dy));
        assert!(speeds(&h).is_empty(), "({dx}, {dy}) changed the speed");
        frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
        assert!(menu_open(&h), "({dx}, {dy}) is a click and opens the menu");
    }
    // 4 px of travel starts the drag: no step yet, and no menu.
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(4.0, 0.0));
    release(&mut h, c + vec2(4.0, 0.0));
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(speeds(&h).is_empty());
    assert!(!menu_open(&h), "a 4 px drag is not a click");
}

#[test]
fn speed_click_opens_menu_after_double_click_time() {
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    click(&mut h, c);
    // egui has already reported the click here. The menu waits, because a second press may follow.
    assert!(!menu_open(&h), "the menu opened on the first click");
    frames(&mut h, frames_inside_window());
    assert!(
        !menu_open(&h),
        "the menu opened inside the double-click time"
    );
    frames(&mut h, 3);
    assert!(menu_open(&h), "no menu after the double-click time");
    assert!(speeds(&h).is_empty(), "a click alone sets no speed");
    // The menu sits above the button, inside the window, in menu order.
    let mut h = speed_band(1.0, W1280);
    let b = speed_button(&h);
    click(&mut h, b.center());
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    let rects: Vec<Rect> = MENU.iter().map(|(_, l)| h.get_by_label(l).rect()).collect();
    for r in &rects {
        assert!(r.bottom() <= b.top(), "{r:?} covers the button {b:?}");
        assert!(
            r.right() <= W1280[0] && r.top() >= 0.0,
            "{r:?} off the window"
        );
        assert_eq!(r.height(), theme::SPEED_MENU_ROW_H);
    }
    assert!(rects.windows(2).all(|w| w[0].bottom() <= w[1].top()));
    // The current speed is the selected entry.
    assert!(strokes_at(&h, h.get_by_label("1.00\u{00d7}").rect()).contains(&theme::LATCH));
    assert!(!strokes_at(&h, h.get_by_label("2.00\u{00d7}").rect()).contains(&theme::LATCH));
    // While the menu is open the button shows the selected state.
    assert!(strokes_at(&h, b).contains(&theme::LATCH));
}

#[test]
fn speed_menu_pick_sets_speed() {
    for (value, label) in MENU {
        let mut h = speed_band(1.0, W1440);
        let c = speed_button(&h).center();
        click(&mut h, c);
        frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
        assert!(menu_open(&h));
        h.get_by_label(label).click();
        h.run();
        assert_eq!(speeds(&h), [value], "{label}");
        assert!(!menu_open(&h), "{label}: the menu stays open");
    }
    // A press outside closes the menu and sets nothing.
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    let outside = region(W1440).picture.center();
    click(&mut h, outside);
    assert!(!menu_open(&h));
    // A press on the button closes it too, and that click does not open it again.
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(!menu_open(&h), "the closing click opened the menu again");
    // Esc closes it.
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    h.key_press(egui::Key::Escape);
    h.step();
    assert!(!menu_open(&h));
    assert!(speeds(&h).is_empty());
}

#[test]
fn speed_double_click_resets_to_1x_without_menu() {
    for speed in [2.0, 0.25, -4.0] {
        let mut h = speed_band(speed, W1440);
        let c = speed_button(&h).center();
        click(&mut h, c);
        click(&mut h, c);
        assert_eq!(speeds(&h), [1.0], "from {speed}");
        frames(&mut h, 2 * (DOUBLE_CLICK / DT) as usize);
        assert!(
            !menu_open(&h),
            "from {speed}: the double click opened the menu"
        );
        assert_eq!(speeds(&h), [1.0]);
    }
    // A second click after the window is a new click: the first one has opened the menu by then.
    let mut h = speed_band(2.0, W1440);
    let c = speed_button(&h).center();
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    assert!(speeds(&h).is_empty());
}

#[test]
fn speed_readout_shows_the_model_speed() {
    // The button shows what the model says, so J, K and L presses show in it.
    for (speed, text) in [
        (1.0, " 1.00\u{00d7}"),
        (2.0, " 2.00\u{00d7}"),
        (8.0, " 8.00\u{00d7}"),
        (-4.0, "\u{2212}4.00\u{00d7}"),
        (0.75, " 0.75\u{00d7}"),
        (-2.75, "\u{2212}2.75\u{00d7}"),
    ] {
        for size in [W1440, W1280] {
            let h = speed_band(speed, size);
            let b = speed_button(&h);
            let rects = text_rects(&h);
            let value = rects
                .iter()
                .find(|(t, _)| t.trim_start() == text.trim_start());
            let (_, r) = value.unwrap_or_else(|| panic!("{text} in {rects:?}"));
            assert!(b.contains_rect(*r), "{size:?}: {text} {r:?} outside {b:?}");
            let (_, cap) = rects.iter().find(|(t, _)| t == labels::SPEED).unwrap();
            assert!(b.contains_rect(*cap), "{size:?}: caption outside {b:?}");
        }
    }
}

#[test]
fn speed_text_has_two_decimals() {
    for (speed, text) in [
        (1.0, " 1.00\u{00d7}"),
        (0.25, " 0.25\u{00d7}"),
        (1.75, " 1.75\u{00d7}"),
        (8.0, " 8.00\u{00d7}"),
        (-2.0, "\u{2212}2.00\u{00d7}"),
        (-2.75, "\u{2212}2.75\u{00d7}"),
    ] {
        assert_eq!(transport::speed_text(speed), text);
    }
}

#[test]
fn speed_readout_keeps_its_size_for_every_value() {
    let sizes = |speed: f32| {
        let h = speed_band(speed, W1440);
        let b = speed_button(&h);
        let value = shapes(&h)
            .into_iter()
            .find_map(|s| match s {
                egui::Shape::Text(t)
                    if t.galley.text().trim() == transport::speed_text(speed).trim() =>
                {
                    Some(t)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no value for {speed}"));
        let font = value.galley.job.sections[0].format.font_id.size;
        (b.size(), font, value.galley.size().x)
    };
    let (box_size, font, width) = sizes(1.0);
    assert_eq!(
        box_size,
        vec2(theme::BUTTON_SPEED_WIDTH, theme::AP_TRANSPORT_H)
    );
    assert_eq!(font, theme::READOUT.size);
    for speed in [0.25, 1.75, -2.0, -2.75, 4.0, 8.0, -8.0] {
        let (b, f, w) = sizes(speed);
        assert_eq!(b, box_size, "{speed}: box");
        assert_eq!(f, font, "{speed}: type size");
        // The sign column is reserved, so a minus sign adds no width.
        assert_eq!(w, width, "{speed}: text width");
    }
}

#[test]
fn speed_menu_shows_every_value() {
    let mut h = speed_band(1.0, W1280);
    let c = speed_button(&h).center();
    click(&mut h, c);
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    let rects = text_rects(&h);
    for (_, label) in MENU {
        let (_, r) = rects
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} not painted: {rects:?}"));
        let row = h.get_by_label(label).rect();
        assert!(
            row.contains_rect(*r),
            "{label} {r:?} is cut by its row {row:?}"
        );
    }
}

#[test]
fn speed_menu_is_as_wide_as_the_button() {
    let mut h = speed_band(1.0, W1280);
    let b = speed_button(&h);
    click(&mut h, b.center());
    frames(&mut h, (DOUBLE_CLICK / DT) as usize + 2);
    assert!(menu_open(&h));
    let rows: Vec<Rect> = MENU.iter().map(|(_, l)| h.get_by_label(l).rect()).collect();
    let edge = theme::MENU_PAD + 1.0;
    let left = rows.iter().map(|r| r.left()).fold(f32::MAX, f32::min);
    let right = rows.iter().map(|r| r.right()).fold(f32::MIN, f32::max);
    assert_eq!(right - left + 2.0 * edge, b.width());
    assert_eq!(right + edge, b.right(), "right edges line up");
    assert!(rows.iter().all(|r| r.height() == theme::SPEED_MENU_ROW_H));
}

#[test]
fn speed_button_size_and_place() {
    for size in [W1440, W1280] {
        let h = speed_band(1.0, size);
        let b = speed_button(&h);
        assert_eq!(
            (b.width(), b.height()),
            (theme::BUTTON_SPEED_WIDTH, theme::AP_TRANSPORT_H)
        );
        let r = region(size).transport;
        assert_eq!(
            b.right(),
            r.right() - theme::SPACE_5,
            "{size:?}: at the right end"
        );
        assert_eq!(b.center().y, r.center().y);
    }
    // Disabled in live: no button to press.
    let mut h = band(testing::live(), W1440);
    h.run();
    assert!(h.query_by_label(labels::SPEED).is_none());
}

#[test]
fn readout_fits_beside_the_speed_button_with_vfr_mark() {
    for size in [W1440, W1280] {
        let mut vm = drop_frame();
        vm.transport.timecode = "~10:04:41;13".into();
        let mut h = band(vm, size);
        h.run();
        let b = speed_button(&h);
        let buttons_right = h.get_by_label(labels::GO_TO_END).rect().right();
        for (text, rect) in text_rects(&h) {
            if b.contains_rect(rect) || rect.right() <= buttons_right {
                continue;
            }
            assert!(
                rect.right() <= b.left(),
                "{size:?}: {text:?} runs under the speed button"
            );
            assert!(
                rect.left() >= buttons_right,
                "{size:?}: {text:?} overlaps the buttons"
            );
        }
    }
}

fn text_rect(h: &Harness<Panel>, text: &str) -> Rect {
    let found: Vec<Rect> = text_rects(h)
        .into_iter()
        .filter(|(t, _)| t == text)
        .map(|(_, r)| r)
        .collect();
    assert_eq!(found.len(), 1, "{text:?} painted {} times", found.len());
    found[0]
}

#[test]
fn transport_buttons_have_captions() {
    for size in [W1440, W1280] {
        let mut h = band(testing::normal_file(), size);
        h.run();
        // (button, caption, glyph text instead of an icon)
        let faces = [
            (labels::GO_TO_START, "START", None),
            (labels::STEP_BACK, "FRAME", Some("\u{2212}1")),
            (labels::PLAY_BACKWARD, "BACKWARD", None),
            (labels::PAUSE, "PAUSE", None),
            (labels::PLAY_FORWARD, "FORWARD", None),
            (labels::STEP_FORWARD, "FRAME", Some("+1")),
            (labels::GO_TO_END, "END", None),
        ];
        for (label, caption, glyph) in faces {
            let button = h.get_by_label(label).rect();
            let inside: Vec<(String, Rect)> = text_rects(&h)
                .into_iter()
                .filter(|(_, r)| button.contains_rect(*r))
                .collect();
            let cap: Vec<_> = inside.iter().filter(|(t, _)| t == caption).collect();
            assert_eq!(
                cap.len(),
                1,
                "{size:?} {label}: caption {caption:?} in {inside:?}"
            );
            let cap = cap[0].1;
            assert_eq!(
                text_color_in(&h, button, caption),
                Some(theme::TEXT_MUTED),
                "{label}: caption color"
            );
            assert!(
                cap.width() <= button.width() - 8.0,
                "{label}: caption {cap:?} is too wide for {button:?}"
            );
            match glyph {
                Some(g) => {
                    let (_, gr) = inside.iter().find(|(t, _)| t == g).expect(g);
                    assert!(gr.bottom() <= cap.top(), "{label}: glyph over caption");
                    assert_eq!(gr.center().x.round(), button.center().x.round(), "{label}");
                }
                None => {
                    let icon_fills = polygon_fills_in(&h, button);
                    assert!(!icon_fills.is_empty(), "{label}: no glyph drawn");
                }
            }
            // The caption sits under the glyph and the pair is centered in the 64 px height.
            assert!(cap.center().x.round() - button.center().x.round() <= 1.0);
            assert!(cap.top() > button.center().y - 4.0, "{label}: caption low");
        }
        // The full STE label is the accessible name, and the hover text keeps the key.
        assert!(h.query_by_label(labels::GO_TO_END).is_some());
    }
}

/// Color of a painted text that lies inside `region`.
fn text_color_in<S>(h: &Harness<S>, region: Rect, text: &str) -> Option<egui::Color32> {
    shapes(h).into_iter().find_map(|s| match s {
        egui::Shape::Text(t)
            if t.galley.text() == text && region.contains_rect(t.visual_bounding_rect()) =>
        {
            Some(t.galley.job.sections[0].format.color)
        }
        _ => None,
    })
}

#[test]
fn pause_button_keeps_its_label_during_a_play() {
    for vm in [testing::normal_file(), playing()] {
        let mut h = band(vm, W1440);
        h.run();
        let pause = h.get_by_label(labels::PAUSE).rect();
        assert_eq!(pause.width(), 48.0);
        let all = texts(&h);
        assert!(all.iter().any(|t| t == "PAUSE"), "{all:?}");
        for gone in ["PLAY", "STOP"] {
            assert!(!all.iter().any(|t| t == gone), "{gone}: {all:?}");
        }
        // Two bars.
        assert_eq!(polygon_fills_in(&h, pause).len(), 2);
    }
}

fn caption_of(h: &Harness<Panel>) -> (String, egui::Color32) {
    let all = text_rects(h);
    let tc = all
        .iter()
        .find(|(t, _)| {
            t.chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '~')
        })
        .expect("timecode")
        .1;
    let (text, _) = all
        .iter()
        .find(|(t, r)| t.starts_with("TIME") && r.bottom() <= tc.top() + 2.0)
        .cloned()
        .expect("readout caption");
    let color = text_color(h, &text).unwrap();
    (text, color)
}

#[test]
fn readout_caption_says_not_set_without_file_timecode() {
    let mut vm = testing::normal_file();
    vm.transport.timecode_not_set = true;
    vm.transport.timecode = "00:00:12:05".into();
    let mut h = band(vm, W1440);
    h.run();
    let (text, color) = caption_of(&h);
    assert_eq!(text, labels::TIMECODE_NOT_SET);
    assert_eq!(
        Some(color),
        anyplay_ui::caution::color(labels::TIMECODE_NOT_SET)
    );

    let mut h = band(testing::normal_file(), W1440);
    h.run();
    let (text, color) = caption_of(&h);
    assert_eq!(text, "TIMECODE");
    assert_eq!(color, theme::TEXT_MUTED);
}

#[test]
fn readout_caption_says_df_for_drop_frame() {
    for size in [W1440, W1280] {
        let mut h = band(drop_frame(), size);
        h.run();
        let (text, color) = caption_of(&h);
        assert_eq!(text, "TIMECODE \u{00b7} DF", "{size:?}");
        assert_eq!(color, theme::TEXT_MUTED);
    }
}

#[test]
fn transport_fits_at_1280_with_no_shrink() {
    let mut gaps = Vec::new();
    for size in [W1440, W1280] {
        let mut vm = drop_frame();
        vm.transport.timecode = "~10:04:41;13".into();
        vm.transport.frame_approximate = true;
        let mut h = band(vm, size);
        h.run();
        let order = [
            labels::GO_TO_START,
            labels::STEP_BACK,
            labels::PLAY_BACKWARD,
            labels::PAUSE,
            labels::PLAY_FORWARD,
            labels::STEP_FORWARD,
            labels::GO_TO_END,
        ];
        let rects: Vec<Rect> = order.iter().map(|l| h.get_by_label(l).rect()).collect();
        let between: Vec<f32> = rects
            .windows(2)
            .map(|p| p[1].left() - p[0].right())
            .collect();
        let r = region(size).transport;
        assert_eq!(r.height(), 80.0);
        let speed = speed_button(&h);
        let readout_left = rects[6].right() + theme::SPACE_6;
        let line = text_rect(&h, "FRAME ~300");
        let tc = text_rect(&h, "~10:04:41;13");
        for rect in [line, tc] {
            assert!(rect.left() >= readout_left - 0.5, "{size:?}: {rect:?}");
            assert!(
                rect.right() <= speed.left(),
                "{size:?}: {rect:?} under SPEED"
            );
        }
        assert!(speed.right() <= r.right(), "{size:?}");
        gaps.push((between, readout_left - r.left()));
    }
    assert_eq!(gaps[0], gaps[1], "no gap shrinks at 1280");
}
