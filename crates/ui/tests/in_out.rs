//! The IN and OUT caps, the range on the track and the LOOP button of SPEC 7.7.
mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::timeline;
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, vec2};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];
/// `testing::normal_file`: 120 s at 25 fps, the playhead at 12 s.
const DURATION: f64 = 120.0;
const FRAME: f64 = 0.04;

fn band() -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).timeline
}

fn track() -> Rect {
    timeline::track_rect(band())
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

fn line(vm: ViewModel) -> Harness<'static, Panel> {
    let mut h = harness(vm, SIZE, |r| r.timeline, timeline::show);
    h.run();
    h
}

fn x(seconds: f64) -> f32 {
    timeline::x_at(track(), seconds, DURATION)
}

/// The cap with this text: its rectangle and fill.
fn cap(h: &Harness<Panel>, text: &str) -> Option<(Rect, Color32)> {
    let (_, r) = text_rects(h).into_iter().find(|(t, _)| t == text)?;
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Rect(b)
            if b.fill != Color32::TRANSPARENT
                && b.rect.contains(r.center())
                && b.rect.height() == theme::TIMELINE_CAP_HEIGHT =>
        {
            Some((b.rect, b.fill))
        }
        _ => None,
    })
}

fn filled(h: &Harness<Panel>, color: Color32) -> Vec<Rect> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.fill == color => Some(r.rect),
            _ => None,
        })
        .collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.6
}

#[test]
fn caps_rest_at_the_ends_with_no_range() {
    let h = line(testing::normal_file());
    let t = track();
    let (in_cap, in_fill) = cap(&h, labels::IN).expect("IN cap");
    let (out_cap, out_fill) = cap(&h, labels::OUT).expect("OUT cap");
    assert!(near(in_cap.left(), t.left()), "{in_cap:?} {t:?}");
    assert!(near(out_cap.right(), t.right()), "{out_cap:?} {t:?}");
    assert!(in_cap.right() < out_cap.left());
    assert_eq!(
        (in_fill, out_fill),
        (theme::TEXT_DISABLED, theme::TEXT_DISABLED)
    );
    assert_eq!(text_color(&h, labels::IN), Some(theme::TEXT_ON_ACCENT));
    // Above the track, in the strip.
    assert!(in_cap.bottom() <= t.top() + 0.01 && in_cap.top() >= band().top());
    // The whole file is in play: nothing is darker and nothing is cyan.
    assert!(filled(&h, theme::AP_TIMELINE_OUTSIDE).is_empty());
    assert!(filled(&h, theme::ACCENT).is_empty());
}

#[test]
fn range_uses_accent_on_the_track() {
    let h = line(ranged(Some(30.0), Some(90.0)));
    let t = track();
    let (in_cap, in_fill) = cap(&h, labels::IN).expect("IN cap");
    let (out_cap, out_fill) = cap(&h, labels::OUT).expect("OUT cap");
    assert_eq!((in_fill, out_fill), (theme::ACCENT, theme::ACCENT));
    // The IN cap grows to the right of its point and the OUT cap to the left.
    assert!(near(in_cap.left(), x(30.0)), "{in_cap:?}");
    assert!(near(out_cap.right(), x(90.0)), "{out_cap:?}");

    let accent = filled(&h, theme::ACCENT);
    let w = theme::TIMELINE_RANGE_WIDTH;
    let down = |f: &dyn Fn(&Rect) -> bool| {
        accent.iter().any(|r| {
            near(r.width(), w) && r.bottom() >= t.bottom() - 0.01 && r.top() <= t.top() && f(r)
        })
    };
    assert!(down(&|r| near(r.left(), x(30.0))), "line at IN: {accent:?}");
    assert!(
        down(&|r| near(r.right(), x(90.0))),
        "line at OUT: {accent:?}"
    );
    let joins = accent.iter().any(|r| {
        near(r.height(), w)
            && near(r.left(), x(30.0))
            && near(r.right(), x(90.0))
            && near(r.bottom(), t.top())
    });
    assert!(joins, "line along the top: {accent:?}");

    // The track outside the range is darker.
    let outside = filled(&h, theme::AP_TIMELINE_OUTSIDE);
    let side = |a: f32, b: f32| {
        outside
            .iter()
            .any(|r| near(r.left(), a) && near(r.right(), b) && near(r.height(), t.height()))
    };
    assert!(side(t.left(), x(30.0)), "{outside:?}");
    assert!(side(x(90.0), t.right()), "{outside:?}");

    // One point set: the range runs to the other end, and both caps are cyan.
    let h = line(ranged(Some(30.0), None));
    assert_eq!(cap(&h, labels::IN).unwrap().1, theme::ACCENT);
    assert_eq!(cap(&h, labels::OUT).unwrap().1, theme::ACCENT);
    let outside = filled(&h, theme::AP_TIMELINE_OUTSIDE);
    assert_eq!(outside.len(), 1, "{outside:?}");
}

fn press_and_move(h: &mut Harness<Panel>, from: Pos2, to: &[Pos2]) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for p in to {
        h.hover_at(*p);
        h.run();
        h.run();
    }
}

#[test]
fn cap_drag_moves_in_frame_steps() {
    let mut h = line(testing::normal_file());
    let (in_cap, _) = cap(&h, labels::IN).unwrap();
    let t = track();
    let end = Pos2::new(t.left() + 0.3037 * t.width(), t.center().y);
    let mid = Pos2::new(t.left() + 0.1111 * t.width(), t.center().y);
    press_and_move(&mut h, in_cap.center(), &[mid, end]);
    let scrubs: Vec<f64> = h
        .state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::Scrub(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert!(
        scrubs.len() >= 2,
        "the picture follows: {:?}",
        h.state().actions
    );
    for s in &scrubs {
        let frames = s / FRAME;
        assert!(
            (frames - frames.round()).abs() < 1e-6,
            "{s} is not on a frame"
        );
    }
    assert!(scrubs.windows(2).all(|w| w[0] != w[1]), "{scrubs:?}");
    // The point is set at each step, so the cap and the range follow the pointer.
    let sets: Vec<f64> = h
        .state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::SetIn(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(sets, scrubs);

    h.drop_at(end);
    h.run();
    h.run();
    let actions = &h.state().actions;
    // The playhead goes back to its place and no other point is set.
    assert!(
        matches!(actions.last(), Some(Action::SeekTo(s)) if (*s - 12.0).abs() < 1e-9),
        "{actions:?}"
    );
    assert!(!actions.iter().any(|a| matches!(a, Action::SetOut(_))));
}

#[test]
fn out_cap_drags_from_the_right_end() {
    let mut h = line(testing::normal_file());
    let (out_cap, _) = cap(&h, labels::OUT).unwrap();
    let t = track();
    let end = Pos2::new(t.left() + 0.6 * t.width(), t.center().y);
    press_and_move(&mut h, out_cap.center(), &[end]);
    h.drop_at(end);
    h.run();
    h.run();
    let actions = &h.state().actions;
    assert!(
        actions.iter().any(|a| matches!(a, Action::SetOut(_))),
        "{actions:?}"
    );
    assert!(!actions.iter().any(|a| matches!(a, Action::SetIn(_))));
}

#[test]
fn cap_dragged_to_the_end_of_the_file_means_no_point() {
    let t = track();
    // OUT dragged to the right end of the track: back to its resting place.
    let mut h = line(ranged(None, Some(60.0)));
    let (out_cap, _) = cap(&h, labels::OUT).unwrap();
    let end = Pos2::new(t.right(), t.center().y);
    press_and_move(&mut h, out_cap.center(), &[end]);
    h.drop_at(end);
    h.run();
    h.run();
    let actions = &h.state().actions;
    assert!(actions.contains(&Action::ClearOut), "{actions:?}");
    assert!(
        !actions.iter().any(|a| matches!(a, Action::SetOut(_))),
        "{actions:?}"
    );

    // The same for IN at the left end.
    let mut h = line(ranged(Some(30.0), None));
    let (in_cap, _) = cap(&h, labels::IN).unwrap();
    let start = Pos2::new(t.left(), t.center().y);
    press_and_move(&mut h, in_cap.center(), &[start]);
    h.drop_at(start);
    h.run();
    h.run();
    let actions = &h.state().actions;
    assert!(actions.contains(&Action::ClearIn), "{actions:?}");
    assert!(!actions.iter().any(|a| matches!(a, Action::SetIn(_))));
}

/// One frame for each press and release, 20 ms apart: inside egui's 0.3 s double click limit.
fn quick_line(vm: ViewModel) -> Harness<'static, Panel> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_step_dt(0.02)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = Regions::of(ui.ctx().content_rect()).timeline;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    timeline::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        );
    h.run();
    h
}

fn double_click(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    for _ in 0..2 {
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run();
}

#[test]
fn cap_double_click_clears_its_point() {
    let mut h = quick_line(ranged(Some(30.0), Some(90.0)));
    let (in_cap, _) = cap(&h, labels::IN).unwrap();
    double_click(&mut h, in_cap.center());
    assert_eq!(h.state().actions, vec![Action::ClearIn]);

    let mut h = quick_line(ranged(Some(30.0), Some(90.0)));
    let (out_cap, _) = cap(&h, labels::OUT).unwrap();
    double_click(&mut h, out_cap.center());
    assert_eq!(h.state().actions, vec![Action::ClearOut]);

    // A point at its end has nothing to clear, and one press only grabs the cap.
    let mut h = quick_line(testing::normal_file());
    let (in_cap, _) = cap(&h, labels::IN).unwrap();
    double_click(&mut h, in_cap.center());
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
}

#[test]
fn caps_do_not_block_the_track() {
    let mut h = line(ranged(Some(30.0), Some(90.0)));
    let p = Pos2::new(x(60.0), track().center().y);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    assert!(
        matches!(h.state().actions.first(), Some(Action::SeekTo(s)) if (*s - 60.0).abs() < 0.5)
    );
}

fn loop_button(h: &Harness<Panel>) -> Option<(Rect, Color32)> {
    let (_, r) = text_rects(h).into_iter().find(|(t, _)| t == labels::LOOP)?;
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Rect(b) if b.fill != Color32::TRANSPARENT && b.rect.contains(r.center()) => {
            Some((b.rect, b.fill))
        }
        _ => None,
    })
}

#[test]
fn loop_button_shows_the_loop_state() {
    // No range: disabled, and a press does nothing.
    let mut h = line(testing::normal_file());
    let (r, fill) = loop_button(&h).expect("LOOP button");
    assert_eq!(fill, theme::SURFACE_CONTROL);
    assert_eq!(text_color(&h, labels::LOOP), Some(theme::TEXT_DISABLED));
    assert!(r.left() >= track().right() && r.right() <= band().right());
    h.hover_at(r.center());
    h.run();
    h.drag_at(r.center());
    h.run();
    h.drop_at(r.center());
    h.run();
    assert!(h.state().actions.is_empty());

    // A range: LOOP is on and a press asks for the toggle.
    let mut h = line(ranged(Some(30.0), Some(90.0)));
    let (r, fill) = loop_button(&h).unwrap();
    assert_eq!(fill, theme::LATCH);
    h.hover_at(r.center());
    h.run();
    h.drag_at(r.center());
    h.run();
    assert_eq!(h.state().actions, vec![Action::ToggleLoop]);

    // The loop off with the range kept: the button is enabled and not selected.
    let mut vm = ranged(Some(30.0), Some(90.0));
    vm.range.toggle_loop();
    let h = line(vm);
    let (_, fill) = loop_button(&h).unwrap();
    assert_eq!(fill, theme::SURFACE_CONTROL);
    assert_eq!(text_color(&h, labels::LOOP), Some(theme::TEXT));
}

#[test]
fn live_bar_has_no_caps_or_loop() {
    let mut vm = testing::live();
    vm.range.set_in(5.0, 60.0);
    let h = line(vm);
    let texts = texts(&h);
    for word in [labels::IN, labels::OUT, labels::LOOP] {
        assert!(!texts.iter().any(|t| t == word), "{word}");
    }
}

#[test]
fn tag_hides_the_cap_it_covers() {
    let mut h = line(testing::normal_file());
    // The pointer at the very start of the track puts the hover tag over the IN cap.
    let t = track();
    h.hover_at(Pos2::new(t.left() + 20.0, t.center().y));
    h.run();
    h.run();
    assert!(
        cap(&h, labels::IN).is_none(),
        "the IN cap shows under the tag"
    );
    assert!(cap(&h, labels::OUT).is_some());
}
