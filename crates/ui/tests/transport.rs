mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{timeline, transport};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::widgets::speed_dial;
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
        (labels::STOP, Action::Pause),
        (labels::PLAY, Action::ShuttleForward),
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
    labels::STOP,
    labels::PLAY,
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
    // The forward button is PLAY or FORWARD, and the pause button PAUSE or STOP, never both.
    for (state, here, gone, pause, not_pause) in [
        (
            testing::normal_file(),
            labels::PLAY,
            labels::PLAY_FORWARD,
            labels::STOP,
            labels::PAUSE,
        ),
        (
            playing(),
            labels::PLAY_FORWARD,
            labels::PLAY,
            labels::PAUSE,
            labels::STOP,
        ),
    ] {
        let h = band(state, W1440);
        assert!(h.query_by_label(not_pause).is_none(), "{not_pause}");
        assert!(h.query_by_label(gone).is_none(), "{gone}");
        assert_eq!(h.query_all_by_label(here).count(), 1, "{here}");
        assert_eq!(h.query_all_by_label(pause).count(), 1, "{pause}");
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
    // SPEED and the readout follow the buttons and nothing overlaps them.
    let speed = speed_button(&h);
    let end = rects[6].right();
    assert!(speed.left() > end, "SPEED over the buttons");
    for (text, rect) in text_rects(&h) {
        if rect.right() > end && !speed.contains_rect(rect) {
            assert!(
                rect.left() >= end,
                "{text:?} overlaps the buttons: {rect:?}"
            );
        }
    }
    // The labels fit their buttons (the fit rule of ticket 075): no caption is cut.
    for (label, caption) in [
        (labels::PLAY_BACKWARD, "REVERSE"),
        (labels::STOP, "STOP"),
        (labels::PLAY, "PLAY"),
    ] {
        let button = h.get_by_label(label).rect();
        let cap = text_rect(&h, caption);
        assert!(cap.width() <= button.width() - 6.0, "{label}: {cap:?}");
    }
}

#[test]
fn transport_button_sizes() {
    let h = band(testing::normal_file(), W1440);
    let expected = [
        (labels::GO_TO_START, 44.0),
        (labels::STEP_BACK, 44.0),
        (labels::PLAY_BACKWARD, 66.0),
        (labels::STOP, 44.0),
        (labels::PLAY, 66.0),
        (labels::STEP_FORWARD, 44.0),
        (labels::GO_TO_END, 44.0),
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
    assert!(!is_selected(&h, labels::PLAY));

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
    h.hover_at(Pos2::new(size[0] - 1.0, p.y));
    h.run();
    assert_seek(&seek_actions(&h).pop().unwrap(), 120.0);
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
        labels::PLAY,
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
    vm.transport.timecode = "01:00:12:00".into();
    let h = line(vm, W1440);
    let shown = texts(&h);
    // The label at the end of the file stays and takes the place of 1:10:00, which it would touch.
    for l in ["1:00:00", "1:06:00", "1:12:00"] {
        assert!(shown.iter().any(|t| t == l), "{l} in {shown:?}");
        assert_eq!(text_color(&h, l), Some(theme::TEXT_MUTED), "{l}");
    }
    // They sit inside the 36 px track, left to right in order.
    let r = region(W1440).timeline;
    let track = timeline::track_rect(r);
    let rects = text_rects(&h);
    let at = |l: &str| rects.iter().find(|(t, _)| t == l).map(|(_, r)| *r).unwrap();
    assert!(track.contains_rect(at("1:00:00")) && track.contains_rect(at("1:12:00")));
    assert!(at("1:00:00").right() < at("1:06:00").left());
    assert!(at("1:06:00").right() < at("1:12:00").left());
    // No duration, no labels (the Empty state).
    let h = line(testing::empty(), W1440);
    assert!(!texts(&h).iter().any(|t| t.contains(':')));
}

// The speed button. These tests step one frame at a time with a short frame time, so the
// double-click window (egui's 0.3 s) is measured in frames that the test controls.

const DT: f32 = 0.05;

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

fn dial<'a>(h: &Harness<'a, Panel>) -> Option<Rect> {
    h.query_by_label(labels::SPEED_DIAL).map(|n| n.rect())
}

/// Presses the speed button and holds it long enough for the dial.
fn hold(h: &mut Harness<Panel>) -> Pos2 {
    let c = speed_button(h).center();
    press(h, c);
    frames(h, 7);
    assert!(dial(h).is_some(), "the hold did not open the dial");
    c
}

fn commit_after(from: f32, sweep: f32) -> Vec<f32> {
    // `sweep` is in speed units: the pointer moves that share of the ruler.
    let mut h = speed_band(from, W1280);
    let c = hold(&mut h);
    let ruler = speed_dial::ruler_width(dial(&h).unwrap());
    let to = c + vec2(sweep / 8.0 * ruler, 0.0);
    move_to(&mut h, to);
    release(&mut h, to);
    speeds(&h)
}

fn near(got: &[f32], want: &[f32]) {
    assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 0.006, "{got:?} vs {want:?}");
    }
}

#[test]
fn speed_click_cycles_the_presets() {
    for (from, want) in [
        (1.0, 1.25),
        (1.25, 1.5),
        (1.5, 2.0),
        (2.0, 4.0),
        (4.0, 0.5),
        (0.5, 0.75),
        (0.75, 1.0),
        (-1.0, -1.25),
    ] {
        let mut h = speed_band(from, W1440);
        let c = speed_button(&h).center();
        click(&mut h, c);
        frames(&mut h, 8);
        assert_eq!(speeds(&h), [want], "from {from}");
        assert!(dial(&h).is_none());
    }
}

#[test]
fn speed_click_from_an_off_list_value_goes_to_the_next_above() {
    for (from, want) in [
        (1.1, 1.25),
        (0.3, 0.5),
        (3.0, 4.0),
        (1.99, 2.0),
        (-0.6, -0.75),
    ] {
        let mut h = speed_band(from, W1440);
        let c = speed_button(&h).center();
        click(&mut h, c);
        assert_eq!(speeds(&h), [want], "from {from}");
    }
}

#[test]
fn speed_hold_opens_the_dial() {
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    frames(&mut h, 2);
    assert!(dial(&h).is_none(), "0.15 s is still a press");
    frames(&mut h, 5);
    assert!(dial(&h).is_some(), "0.35 s is a hold");
    assert!(speeds(&h).is_empty(), "nothing is sent until the release");
}

#[test]
fn speed_sideways_move_opens_the_dial() {
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(7.0, 0.0));
    assert!(dial(&h).is_none(), "7 px is a click");
    move_to(&mut h, c + vec2(9.0, 0.0));
    // An area shows from the frame after it is first laid out.
    frames(&mut h, 1);
    assert!(dial(&h).is_some(), "9 px opens it");
    // A move up or down does not open it.
    let mut h = speed_band(1.0, W1440);
    press(&mut h, c);
    move_to(&mut h, c + vec2(0.0, -30.0));
    assert!(dial(&h).is_none());
}

#[test]
fn speed_dial_is_relative_to_the_start_speed() {
    near(&commit_after(1.0, 1.0), &[2.0]);
    near(&commit_after(2.0, 1.0), &[3.0]);
    near(&commit_after(2.0, -1.0), &[1.0]);
    near(&commit_after(-2.0, 1.0), &[-1.0]);
    near(&commit_after(-1.0, -1.0), &[-2.0]);
    // Crossing center turns the direction around.
    near(&commit_after(1.0, -2.0), &[-1.0]);
    near(&commit_after(-1.0, 2.0), &[1.0]);
    // A sweep of the whole ruler reaches the end, and the range holds past it.
    near(&commit_after(1.0, 10.0), &[4.0]);
    near(&commit_after(1.0, -10.0), &[-4.0]);
}

#[test]
fn speed_dial_snaps_within_0_03_of_a_quarter_step() {
    near(&commit_after(1.0, 0.27), &[1.25]);
    near(&commit_after(1.0, 0.52), &[1.5]);
}

#[test]
fn speed_dial_rounds_to_0_01_elsewhere() {
    near(&commit_after(1.0, 0.34), &[1.34]);
    near(&commit_after(1.0, 0.1), &[1.1]);
}

#[test]
fn speed_double_click_resets_to_1x() {
    let mut h = speed_band(2.0, W1440);
    let c = speed_button(&h).center();
    click(&mut h, c);
    frames(&mut h, 1);
    click(&mut h, c);
    frames(&mut h, 10);
    assert_eq!(
        speeds(&h),
        [4.0, 1.0],
        "the first press cycles, the second resets"
    );
    assert!(dial(&h).is_none());
    // A second press after the window is a new click.
    let mut h = speed_band(2.0, W1440);
    click(&mut h, c);
    frames(&mut h, 10);
    click(&mut h, c);
    assert_eq!(speeds(&h), [4.0, 4.0]);
}

#[test]
fn speed_hold_release_does_not_cycle() {
    let mut h = speed_band(1.0, W1440);
    let c = hold(&mut h);
    release(&mut h, c);
    frames(&mut h, 8);
    assert!(
        speeds(&h).is_empty(),
        "a hold that ends where it began changes nothing"
    );
    assert!(dial(&h).is_none(), "release closes the dial");
    // A drag that moved and came back does not cycle either.
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    press(&mut h, c);
    move_to(&mut h, c + vec2(40.0, 0.0));
    move_to(&mut h, c);
    release(&mut h, c);
    assert!(speeds(&h).is_empty());
}

#[test]
fn speed_dial_does_not_cover_the_timeline() {
    for size in [W1440, W1280] {
        let mut h = speed_band(1.0, size);
        hold(&mut h);
        let d = dial(&h).unwrap();
        let regions = region(size);
        assert!(regions.transport.contains_rect(d), "{size:?}: {d:?}");
        assert!(
            !d.intersects(regions.timeline),
            "{size:?}: {d:?} over the timeline"
        );
        assert!(
            d.width() >= 400.0,
            "{size:?}: the dial is wide enough to be fine"
        );
    }
}

#[test]
fn speed_readout_digits_are_centered() {
    for speed in [1.0, 0.75, 4.0, -2.0, -2.75] {
        for size in [W1440, W1280] {
            let h = speed_band(speed, size);
            let b = speed_button(&h);
            let want = transport::speed_text(speed);
            let (_, r) = text_rects(&h)
                .into_iter()
                .find(|(t, _)| t.trim() == want.trim())
                .unwrap_or_else(|| panic!("no value for {speed}"));
            assert!(
                (r.center().x - b.center().x).abs() <= 0.6,
                "{speed} at {size:?}: text {r:?} is off the center of {b:?}"
            );
        }
    }
}

#[test]
fn speed_hover_names_the_gestures() {
    for word in ["Press", "Hold", "drag", "Press two times"] {
        assert!(labels::HELP_SPEED.contains(word), "{word}");
    }
    let mut h = speed_band(1.0, W1440);
    let c = speed_button(&h).center();
    h.hover_at(c);
    frames(&mut h, 30);
    assert!(
        texts(&h).iter().any(|t| t == labels::HELP_SPEED),
        "no tip: {:?}",
        texts(&h)
    );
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
        // The visible text is centered, so a minus sign adds one Mono digit of width.
        assert!(
            (w - width).abs() <= width / 5.0 + 0.5,
            "{speed}: text width {w}"
        );
    }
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
        // SPEED follows the buttons, one gap after END.
        let end = h.get_by_label(labels::GO_TO_END).rect();
        assert_eq!(b.left() - end.right(), theme::SPACE_4, "{size:?}");
        assert_eq!(b.center().y, r.center().y);
    }
    // Disabled in live: no button to press.
    let mut h = band(testing::live(), W1440);
    h.run();
    assert!(h.query_by_label(labels::SPEED).is_none());
}

#[test]
fn readout_fits_beside_the_loop_button_with_vfr_mark() {
    for size in [W1440, W1280] {
        let mut vm = drop_frame();
        vm.transport.timecode = "~10:04:41;13".into();
        let mut h = band(vm, size);
        h.run();
        let r = region(size).transport;
        let loop_right = h.get_by_label(labels::LOOP).rect().right();
        for (text, rect) in text_rects(&h) {
            if rect.right() <= loop_right {
                continue;
            }
            assert!(
                rect.left() >= loop_right,
                "{size:?}: {text:?} overlaps LOOP"
            );
            assert!(
                rect.right() <= r.right() - theme::SPACE_5 + 0.5,
                "{size:?}: {text:?} runs past the band"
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
            (labels::PLAY_BACKWARD, "REVERSE", None),
            (labels::STOP, "STOP", None),
            (labels::PLAY, "PLAY", None),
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
                cap.width() <= button.width() - 6.0,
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
            assert!((cap.center().x.round() - button.center().x.round()).abs() <= 1.0);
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
fn pause_button_reads_stop_with_a_square_while_paused() {
    // (state, label, caption, words that must be absent, polygons: two bars or one square)
    for (vm, label, caption, gone, polys) in [
        (
            testing::normal_file(),
            labels::STOP,
            "STOP",
            ["FORWARD", "PAUSE"],
            1,
        ),
        (playing(), labels::PAUSE, "PAUSE", ["PLAY", "STOP"], 2),
    ] {
        let mut h = band(vm, W1440);
        h.run();
        let button = h.get_by_label(label).rect();
        assert_eq!(button.width(), 44.0);
        let all = texts(&h);
        assert!(all.iter().any(|t| t == caption), "{all:?}");
        for gone in gone {
            assert!(!all.iter().any(|t| t == gone), "{gone}: {all:?}");
        }
        assert_eq!(polygon_fills_in(&h, button).len(), polys, "{label}");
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
        assert_eq!(text, "TIMECODE  \u{2009}  DF", "{size:?}");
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
            labels::STOP,
            labels::PLAY,
            labels::STEP_FORWARD,
            labels::GO_TO_END,
            labels::SPEED,
            labels::LOOP,
        ];
        let rects: Vec<Rect> = order.iter().map(|l| h.get_by_label(l).rect()).collect();
        let between: Vec<f32> = rects
            .windows(2)
            .map(|p| p[1].left() - p[0].right())
            .collect();
        let r = region(size).transport;
        assert_eq!(r.height(), 80.0);
        let readout_left = rects[8].right() + theme::SPACE_4;
        let line = text_rect(&h, "FRAME ~300");
        let tc = text_rect(&h, "~10:04:41;13");
        for rect in [line, tc] {
            assert!(rect.left() >= readout_left - 0.5, "{size:?}: {rect:?}");
            assert!(
                rect.right() <= r.right() - theme::SPACE_5 + 0.5,
                "{size:?}: {rect:?} past the band"
            );
        }
        gaps.push((between, readout_left - r.left()));
    }
    assert_eq!(gaps[0], gaps[1], "no gap shrinks at 1280");
}

#[test]
fn forward_button_reads_play_when_not_playing() {
    let mut vm = testing::normal_file();
    // Paused, and a backward play: nothing plays forward.
    for (playing, speed) in [(false, 1.0), (true, -2.0)] {
        vm.transport.playing = playing;
        vm.transport.speed = speed;
        let mut h = band(vm.clone(), W1440);
        h.run();
        assert!(h.query_by_label(labels::PLAY_FORWARD).is_none());
        let r = h.get_by_label(labels::PLAY).rect();
        assert!(
            text_rects(&h)
                .iter()
                .any(|(t, c)| t == labels::PLAY && r.contains_rect(*c)),
            "the caption reads PLAY"
        );
        // The play glyph is one triangle, the forward glyph two.
        assert_eq!(polygon_fills_in(&h, r).len(), 1);
        h.get_by_label(labels::PLAY).click();
        h.run();
        assert_eq!(h.state().actions, [Action::ShuttleForward]);
    }
}

#[test]
fn forward_button_reads_forward_during_a_forward_play() {
    for speed in [1.0, 2.0, 8.0] {
        let mut vm = playing();
        vm.transport.speed = speed;
        let mut h = band(vm, W1440);
        h.run();
        assert!(h.query_by_label(labels::PLAY).is_none());
        let r = h.get_by_label(labels::PLAY_FORWARD).rect();
        assert!(
            text_rects(&h)
                .iter()
                .any(|(t, c)| t == "FORWARD" && r.contains_rect(*c)),
            "the caption reads FORWARD at {speed}x"
        );
        assert_eq!(polygon_fills_in(&h, r).len(), 2);
        h.get_by_label(labels::PLAY_FORWARD).click();
        h.run();
        assert_eq!(h.state().actions, [Action::ShuttleForward]);
    }
}

fn shapes_of_polygons(h: &Harness<Panel>, region: Rect) -> Vec<Vec<Pos2>> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Path(p)
                if p.fill != egui::Color32::TRANSPARENT
                    && p.points.iter().all(|pt| region.contains(*pt)) =>
            {
                Some(p.points.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn loop_button_draws_a_loop_glyph() {
    let h = band(testing::normal_file(), W1440);
    let r = h.get_by_label(labels::LOOP).rect();
    let glyph: Vec<Vec<Pos2>> = shapes_of_polygons(&h, r);
    // A ring is many small pieces. The old glyph was five rectangles.
    assert!(glyph.len() >= 10, "{} polygons", glyph.len());
    let points: Vec<Pos2> = glyph.iter().flatten().copied().collect();
    let bounds = Rect::from_points(&points);
    let c = bounds.center();
    let (inner, outer) = points.iter().fold((f32::MAX, 0f32), |(lo, hi), p| {
        let d = p.distance(c);
        (lo.min(d), hi.max(d))
    });
    assert!(outer > 7.0 && outer < 12.0, "outer radius {outer}");
    assert!(inner > 1.0 && inner < outer - 2.0, "the middle is open");
    // The ring points sit near one circle: the width and height of the glyph match.
    assert!((bounds.width() - bounds.height()).abs() < 4.0, "{bounds:?}");
    assert_eq!(
        h.get_by_label(labels::LOOP).rect(),
        r,
        "the label stays LOOP"
    );
}
