//! The readable timeline of SPEC 7.7: big hover time, ruler arrows, RESET IN and RESET OUT, LOOP
//! in the transport row, and the frame number that a click shows.
mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{timeline, transport};
use anyplay_ui::shell::Regions;
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];
const DURATION: f64 = 120.0;
/// `testing::normal_file` is 25 fps.
const FRAME: f64 = 0.04;
/// The hover tag, the scrub tag and the ruler used this type size before ticket 099.
const OLD_TAG_SIZE: f32 = 11.0;
/// The track height before ticket 099.
const OLD_TRACK_HEIGHT: f32 = 36.0;

fn regions(size: [f32; 2]) -> Regions {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1])))
}

fn line<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.timeline, timeline::show);
    h.run();
    h
}

fn band<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.transport, transport::show);
    h.run();
    h
}

fn track(size: [f32; 2]) -> Rect {
    timeline::track_rect(regions(size).timeline)
}

fn ranged(a: Option<f64>, b: Option<f64>) -> ViewModel {
    let mut vm = testing::normal_file();
    if let Some(a) = a {
        vm.range.set_in(a, DURATION);
    }
    if let Some(b) = b {
        vm.range.set_out(b, DURATION);
    }
    vm
}

fn text_shapes<S>(h: &Harness<S>) -> Vec<(String, f32, Rect)> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.job.sections[0].format.font_id.size,
                t.visual_bounding_rect(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn hover_timecode_is_at_least_twice_the_old_size() {
    const { assert!(theme::TIMELINE_HOVER_TEXT.size >= 2.0 * OLD_TAG_SIZE) };
    for size in [W1440, W1280] {
        let mut h = line(testing::normal_file(), size);
        let t = track(size);
        h.hover_at(Pos2::new(t.left() + 0.5 * t.width(), t.center().y));
        h.run();
        let big: Vec<_> = text_shapes(&h)
            .into_iter()
            .filter(|(text, px, _)| text.contains(':') && *px >= 2.0 * OLD_TAG_SIZE)
            .collect();
        assert_eq!(big.len(), 1, "{size:?}: {big:?}");
        // The tag has room: its text sits above the track and inside the window.
        let (_, _, r) = &big[0];
        assert!(r.bottom() <= t.top(), "{size:?}: {r:?} over the track");
        assert!(r.top() >= 0.0 && r.left() >= 0.0, "{size:?}: {r:?}");
    }
}

/// Filled triangles: (tip, base x) of each, pointing left or right.
fn arrows<S>(h: &Harness<S>) -> Vec<Rect> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Path(p) if p.fill != Color32::TRANSPARENT && p.points.len() == 3 => {
                let r = Rect::from_points(&p.points);
                (r.width() <= 8.0 && r.height() <= 8.0).then_some(r)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn ruler_labels_have_arrows_at_the_tick() {
    for size in [W1440, W1280] {
        let h = line(testing::normal_file(), size);
        let t = track(size);
        let labels_: Vec<_> = text_shapes(&h)
            .into_iter()
            .filter(|(text, px, r)| {
                *px == OLD_TAG_SIZE
                    && text.contains(':')
                    && r.top() >= t.top()
                    && r.bottom() <= t.bottom()
            })
            .collect();
        assert!(labels_.len() >= 3, "{size:?}: {labels_:?}");
        let arrows = arrows(&h);
        // Tick lines are the 1 px rectangles of the muted ink on the bottom of the track.
        let ticks: Vec<f32> = shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r)
                    if r.fill == theme::TEXT_MUTED
                        && r.rect.width() == theme::TIMELINE_TICK_WIDTH
                        && r.rect.bottom() == t.bottom() =>
                {
                    Some(r.rect.center().x)
                }
                _ => None,
            })
            .collect();
        for (text, _, label) in &labels_ {
            let arrow = arrows
                .iter()
                .find(|a| {
                    (a.center().y - label.center().y).abs() <= 3.0
                        && (a.right() <= label.left() + 0.5 && label.left() - a.right() <= 6.0
                            || a.left() >= label.right() - 0.5 && a.left() - label.right() <= 6.0)
                })
                .unwrap_or_else(|| panic!("{size:?}: no arrow beside {text} at {label:?}"));
            // The arrow tip is the side that points at the tick: the far side from the label.
            let tip = if arrow.right() <= label.left() + 0.5 {
                arrow.left()
            } else {
                arrow.right()
            };
            // The ends of the track have a label and no tick line.
            let at_end = (tip - t.left()).abs() <= 1.5 || (tip - t.right()).abs() <= 1.5;
            assert!(
                at_end || ticks.iter().any(|x| (x - tip).abs() <= 1.0),
                "{size:?}: the arrow of {text} points at {tip}, no tick there: {ticks:?}"
            );
        }
    }
}

#[test]
fn clear_in_button_shows_only_when_in_is_set() {
    let h = line(testing::normal_file(), W1440);
    assert!(h.query_by_label(labels::RESET_IN).is_none());
    assert!(h.query_by_label(labels::RESET_OUT).is_none());

    let mut h = line(ranged(Some(30.0), None), W1440);
    assert!(h.query_by_label(labels::RESET_OUT).is_none());
    h.get_by_label(labels::RESET_IN).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ClearIn]);
}

#[test]
fn clear_out_button_shows_only_when_out_is_set() {
    let h = line(ranged(Some(30.0), None), W1440);
    assert!(h.query_by_label(labels::RESET_OUT).is_none());

    let mut h = line(ranged(None, Some(90.0)), W1440);
    assert!(h.query_by_label(labels::RESET_IN).is_none());
    h.get_by_label(labels::RESET_OUT).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ClearOut]);

    // Both set: both X targets in the band. The strip is 12 px, so a 24 px target reaches into
    // the top of the track, never into its lower half.
    let h = line(ranged(Some(30.0), Some(90.0)), W1280);
    let band = regions(W1280).timeline;
    let t = track(W1280);
    let (a, b) = (
        h.get_by_label(labels::RESET_IN).rect(),
        h.get_by_label(labels::RESET_OUT).rect(),
    );
    for r in [a, b] {
        assert!(band.contains_rect(r), "{r:?} outside {band:?}");
        assert!(r.bottom() < t.center().y, "{r:?} over the track {t:?}");
    }
    assert!(!a.intersects(b));
}

#[test]
fn in_at_zero_and_out_at_end_is_a_valid_range() {
    let mut r = Range::default();
    r.set_in(0.0, DURATION);
    assert_eq!(r.in_point, Some(0.0), "IN at the first frame is kept");
    r.set_out(DURATION, DURATION);
    assert_eq!(r.out_point, Some(DURATION), "OUT at the end is kept");
    assert!(r.is_set());
    assert_eq!(r.start(), 0.0);
    assert_eq!(r.end(DURATION), DURATION);
    assert!(r.looping(), "a new range starts with the loop on");
    assert_eq!(r.loop_bounds(DURATION), Some((0.0, DURATION)));
    // The last frame starts one frame before the end, and is a valid OUT as well.
    let mut r = Range::default();
    r.set_out(DURATION - FRAME, DURATION);
    assert_eq!(r.loop_bounds(DURATION), Some((0.0, DURATION - FRAME)));
    // The range shows: both caps and the joining line are drawn in the accent.
    let h = line(ranged(Some(0.0), Some(DURATION)), W1440);
    assert!(
        shapes(&h)
            .into_iter()
            .any(|s| matches!(s, Shape::Rect(r) if r.fill == theme::ACCENT)),
        "no range drawn"
    );
}

#[test]
fn loop_whole_file_toggle_needs_no_range() {
    let mut r = Range::default();
    assert!(!r.looping());
    r.toggle_loop();
    assert!(r.looping(), "LOOP with no range loops the whole file");
    assert_eq!(r.loop_bounds(DURATION), Some((0.0, DURATION)));
    r.toggle_loop();
    assert!(!r.looping());
    assert_eq!(r.loop_bounds(DURATION), None);
    // A new range starts with the loop on, and X goes back to no loop.
    r.set_in(10.0, DURATION);
    assert!(r.looping());
    r.clear();
    assert!(!r.looping());
}

fn loop_button(h: &Harness<Panel>) -> Rect {
    h.get_by_label(labels::LOOP).rect()
}

#[test]
fn loop_button_is_enabled_without_a_range() {
    let mut h = band(testing::normal_file(), W1440);
    h.get_by_label(labels::LOOP).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ToggleLoop]);
    let r = loop_button(&h);
    // Not the disabled grey: the caption is in the muted ink of an enabled button.
    assert_ne!(
        text_color_in(&h, r, "LOOP"),
        Some(theme::TEXT_DISABLED),
        "LOOP is disabled"
    );
    // The loop is on without a range: the button is selected.
    let mut vm = testing::normal_file();
    vm.range.toggle_loop();
    let h = band(vm, W1440);
    assert!(
        fills_in(&h, loop_button(&h)).contains(&theme::LATCH),
        "LOOP is not selected while the loop runs"
    );
}

fn text_color_in<S>(h: &Harness<S>, region: Rect, text: &str) -> Option<Color32> {
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Text(t)
            if t.galley.text() == text && region.contains_rect(t.visual_bounding_rect()) =>
        {
            Some(t.galley.job.sections[0].format.color)
        }
        _ => None,
    })
}

fn fills_in<S>(h: &Harness<S>, region: Rect) -> Vec<Color32> {
    fill_colors_in(h, region.expand(1.0))
}

#[test]
fn timeline_track_is_taller_than_before() {
    const { assert!(theme::TIMELINE_HEIGHT > OLD_TRACK_HEIGHT) };
    for size in [W1440, W1280] {
        let t = track(size);
        assert_eq!(t.height(), theme::TIMELINE_HEIGHT, "{size:?}");
        let band = regions(size).timeline;
        assert!(band.contains_rect(t));
        let h = line(testing::normal_file(), size);
        assert!(
            !fills_at(&h, t).is_empty(),
            "{size:?}: the track is not painted at {t:?}"
        );
    }
}

#[test]
fn loop_is_in_the_transport_row() {
    for size in [W1440, W1280] {
        let h = band(testing::normal_file(), size);
        let r = loop_button(&h);
        assert!(regions(size).transport.contains_rect(r), "{size:?}: {r:?}");
        // No LOOP button is left in the timeline band.
        let h = line(ranged(Some(10.0), Some(50.0)), size);
        assert!(h.query_by_label(labels::LOOP).is_none(), "{size:?}");
        assert!(!texts(&h).iter().any(|t| t == labels::LOOP), "{size:?}");
    }
}

#[test]
fn speed_and_loop_sit_left_of_the_timecode() {
    for size in [W1440, W1280] {
        let h = band(testing::normal_file(), size);
        let speed = h.get_by_label(labels::SPEED).rect();
        let looped = loop_button(&h);
        let (_, _, tc) = text_shapes(&h)
            .into_iter()
            .find(|(t, _, _)| t == "01:00:12:05")
            .expect("timecode");
        let end = h.get_by_label(labels::GO_TO_END).rect();
        assert!(end.right() < speed.left(), "{size:?}");
        assert!(speed.right() < looped.left(), "{size:?}");
        assert!(looped.right() < tc.left(), "{size:?}");
        assert_eq!(speed.center().y, looped.center().y, "{size:?}");
    }
}

#[test]
fn timeline_track_gains_the_width_loop_left() {
    // The old track stopped before LOOP (70 px) and the to-end readout.
    for size in [W1440, W1280] {
        let band = regions(size).timeline;
        let old_right = band.right()
            - 2.0 * theme::SPACE_5
            - theme::SPACE_3
            - 70.0
            - theme::TIMELINE_TO_END_WIDTH;
        let t = track(size);
        assert!(
            t.right() >= old_right + 70.0,
            "{size:?}: the track ends at {} and used to end at {old_right}",
            t.right()
        );
        assert!(
            t.right() + theme::TIMELINE_TO_END_WIDTH <= band.right(),
            "{size:?}: the to-end readout needs its room"
        );
    }
}

#[test]
fn transport_row_fits_at_1280_with_speed_and_loop() {
    let mut vm = testing::normal_file();
    vm.transport.timecode = "~10:04:41;13".into();
    vm.transport.frame_approximate = true;
    vm.transport.speed = -2.75;
    vm.transport.frame_number = Some(1_234_567);
    for size in [W1440, W1280] {
        let h = band(vm.clone(), size);
        let r = regions(size).transport;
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
        for (label, rect) in order.iter().zip(&rects) {
            assert!(r.contains_rect(*rect), "{size:?}: {label} {rect:?}");
        }
        for pair in rects.windows(2) {
            assert!(pair[0].right() < pair[1].left(), "{size:?}: {pair:?}");
        }
        let last = rects[rects.len() - 1];
        for (text, px, rect) in text_shapes(&h) {
            if rect.right() <= last.right() {
                continue;
            }
            assert!(
                rect.left() > last.right() && rect.right() <= r.right() - theme::SPACE_5 + 0.5,
                "{size:?}: {text:?} ({px}) {rect:?} does not fit"
            );
        }
        // Each caption sits inside its button with 3 px to spare on each side.
        for (label, rect) in order.iter().zip(&rects) {
            let caption = match *label {
                l if l == labels::GO_TO_START => "START",
                l if l == labels::GO_TO_END => "END",
                l if l == labels::PLAY_BACKWARD => "REVERSE",
                l if l == labels::PLAY => "PLAY",
                l if l == labels::PLAY_FORWARD => "FORWARD",
                l if l == labels::STEP_BACK || l == labels::STEP_FORWARD => "FRAME",
                l if l == labels::STOP => "STOP",
                l if l == labels::LOOP => "LOOP",
                _ => continue,
            };
            let (_, _, cap) = text_shapes(&h)
                .into_iter()
                .find(|(t, _, c)| t == caption && rect.contains_rect(*c))
                .unwrap_or_else(|| panic!("{size:?}: no caption {caption} in {label}"));
            assert!(
                cap.width() <= rect.width() - 6.0,
                "{size:?}: {caption} {cap:?} is cut by {rect:?}"
            );
        }
    }
}

/// A harness of the full shell, so that the timeline and the transport band share one context.
mod shell {
    use super::*;
    use anyplay_ui::shell::Shell;

    pub struct App {
        pub shell: Shell,
        pub vm: ViewModel,
        pub actions: Vec<Action>,
    }

    pub fn harness<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, App> {
        // A short frame time keeps a pending seek inside its one second.
        let mut h = Harness::builder()
            .with_size(size)
            .with_step_dt(0.01)
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                theme::apply(ctx);
                fonts::install(ctx);
            })
            .build_ui_state(
                |ui, app: &mut App| {
                    let out = app.shell.show(ui, &app.vm);
                    app.actions.extend(out.actions.iter().cloned());
                },
                App {
                    shell: Shell::default(),
                    vm,
                    actions: Vec::new(),
                },
            );
        h.run();
        h
    }
}

/// A point in the track that is `frames` and a `part` of a frame into the file.
fn point_at(size: [f32; 2], frames: u32, part: f64) -> (Pos2, u32) {
    let t = track(size);
    let seconds = (f64::from(frames) + part) * FRAME;
    let x = timeline::x_at(t, seconds, DURATION);
    (Pos2::new(x, t.center().y), frames)
}

/// The number after the separator in a scrub tag, such as `01:00:13:05  \u{2009}  330`.
fn tag_frame<S>(h: &Harness<S>) -> Option<u32> {
    text_shapes(h).into_iter().find_map(|(text, _, _)| {
        let (_, n) = text.split_once(labels::SEPARATOR)?;
        n.trim_start_matches('~').parse().ok()
    })
}

#[test]
fn click_never_shows_another_frame_than_the_target() {
    // The frame under the pointer is the frame that a seek lands on: the one that holds the
    // time. A pointer 0.7 of the way into a frame must not show the next frame.
    for size in [W1440, W1280] {
        for (frames, part) in [
            (330u32, 0.7),
            (331, 0.5),
            (500, 0.99),
            (777, 0.0),
            (1000, 0.3),
        ] {
            let (p, want) = point_at(size, frames, part);
            let mut h = harness(testing::normal_file(), size, |r| r.timeline, timeline::show);
            h.run();
            h.hover_at(p);
            h.run();
            h.drag_at(p);
            h.run();
            h.run();
            let shown = tag_frame(&h).expect("the scrub tag");
            // The test model starts at frame 300 for 12 s: the numbers are the file frame.
            assert_eq!(shown, want, "{size:?}: {frames} + {part} shows {shown}");
        }
    }
}

#[test]
fn seek_shows_the_target_frame_while_the_seek_is_pending() {
    // The press and the lift send the seek. The position in the model still has the old value:
    // mpv has not answered yet. The band and the readout must show the target, not jump back.
    let size = W1440;
    let (p, want) = point_at(size, 600, 0.6);
    let mut h = shell::harness(testing::normal_file(), size);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    h.run();
    assert!(
        h.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::SeekTo(_))),
        "{:?}",
        h.state().actions
    );
    let all = texts(&h);
    let target = format!("{} {want}", labels::FRAME);
    assert!(all.contains(&target), "{target:?} not in {all:?}");
    let old = format!("{} 300", labels::FRAME);
    assert!(!all.contains(&old), "the old frame shows: {all:?}");
    // The model catches up: the pending target goes away and the model value shows.
    let mut vm = testing::normal_file();
    vm.transport.position = f64::from(want) * FRAME;
    vm.transport.frame_number = Some(u64::from(want));
    h.state_mut().vm = vm.clone();
    h.run();
    assert!(texts(&h).contains(&target));
    // Playback goes on at once: the readout follows the model and does not stay on the target.
    vm.transport.position += 2.0 * FRAME;
    vm.transport.frame_number = Some(u64::from(want) + 2);
    h.state_mut().vm = vm;
    h.run();
    let next = format!("{} {}", labels::FRAME, want + 2);
    assert!(texts(&h).contains(&next), "{:?}", texts(&h));
}

#[test]
fn a_seek_with_no_answer_gives_the_model_back() {
    let size = W1440;
    let (p, want) = point_at(size, 600, 0.6);
    let mut h = shell::harness(testing::normal_file(), size);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    assert!(texts(&h).contains(&format!("{} {want}", labels::FRAME)));
    // The clock of the harness, not the wall clock.
    let end = h.ctx.input(|i| i.time) + 1.5;
    while h.ctx.input(|i| i.time) < end {
        h.step();
    }
    let all = texts(&h);
    assert!(all.contains(&format!("{} 300", labels::FRAME)), "{all:?}");
}

#[test]
fn frame_count_and_timecode_agree_after_a_click() {
    let size = W1440;
    let (p, want) = point_at(size, 900, 0.8);
    let mut h = shell::harness(testing::normal_file(), size);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    h.run();
    // 01:00:12:05 is frame 300: a frame `want` is `want - 300` frames later at 25 fps.
    let frames_after = i64::from(want) - 300;
    let base = 12 * 25 + 5;
    let total = base + frames_after;
    let expect = format!(
        "01:{:02}:{:02}:{:02}",
        (total / 25 / 60) % 60,
        (total / 25) % 60,
        total % 25
    );
    let all = texts(&h);
    let timecodes: Vec<_> = all
        .iter()
        .filter(|t| t.len() == 11 && t.matches(':').count() == 3)
        .collect();
    assert!(
        timecodes.iter().any(|t| **t == expect),
        "the readout should say {expect}: {timecodes:?}"
    );
    assert!(
        all.iter()
            .any(|t| *t == format!("{} {want}", labels::FRAME)),
        "frame {want} missing: {all:?}"
    );
}
