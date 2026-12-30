//! The IN and OUT caps, the range on the track and the LOOP button of SPEC 7.7.
mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::timeline::{self, Point};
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
    // OUT and the picture go to the same frame, and at the end the playhead returns.
    let [
        ..,
        Action::SetOut(set),
        Action::Scrub(shown),
        Action::SeekTo(back),
    ] = actions[..]
    else {
        panic!("{actions:?}");
    };
    assert_eq!(shown, set);
    // The grab point keeps its place in the cap, so OUT moves as far as the pointer.
    let moved = f64::from((end.x - out_cap.center().x) / t.width()) * DURATION;
    assert!((set - DURATION - moved).abs() <= FRAME, "OUT at {set}");
    assert!((set / FRAME - (set / FRAME).round()).abs() < 1e-6, "{set}");
    assert!((back - 12.0).abs() < 1e-9, "{actions:?}");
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

fn transport_row(vm: ViewModel) -> Harness<'static, Panel> {
    let mut h = harness(
        vm,
        SIZE,
        |r| r.transport,
        anyplay_ui::panels::transport::show,
    );
    h.run();
    h
}

fn loop_button(h: &Harness<Panel>) -> (Rect, Vec<Color32>) {
    let r = egui_kittest::kittest::Queryable::get_by_label(h, labels::LOOP).rect();
    (r, fill_colors_in(h, r.expand(1.0)))
}

#[test]
fn loop_button_shows_the_loop_state() {
    // No range: LOOP is enabled and not selected, and a press asks for the toggle.
    let mut h = transport_row(testing::normal_file());
    let (r, fills) = loop_button(&h);
    assert!(!fills.contains(&theme::LATCH));
    assert_ne!(text_color(&h, labels::LOOP), Some(theme::TEXT_DISABLED));
    h.hover_at(r.center());
    h.run();
    h.drag_at(r.center());
    h.run();
    assert_eq!(h.state().actions, vec![Action::ToggleLoop]);

    // A range: LOOP is on.
    let h = transport_row(ranged(Some(30.0), Some(90.0)));
    let (_, fills) = loop_button(&h);
    assert!(fills.contains(&theme::LATCH));

    // The loop off with the range kept: the button is enabled and not selected.
    let mut vm = ranged(Some(30.0), Some(90.0));
    vm.range.toggle_loop();
    let h = transport_row(vm);
    let (_, fills) = loop_button(&h);
    assert!(!fills.contains(&theme::LATCH));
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
    // A press near the start puts the scrub tag over the IN cap.
    let t = track();
    let p = Pos2::new(t.left() + 20.0, t.center().y);
    h.hover_at(p);
    h.run();
    assert!(
        cap(&h, labels::IN).is_some(),
        "the hover time floats over the picture, so it covers no cap"
    );
    h.drag_at(p);
    h.run();
    h.run();
    assert!(
        cap(&h, labels::IN).is_none(),
        "the IN cap shows under the tag"
    );
    assert!(cap(&h, labels::OUT).is_some());
}

// The reset X beside each set flag.

fn x_rect(h: &Harness<Panel>, label: &str) -> Option<Rect> {
    use egui_kittest::kittest::Queryable;
    h.query_by_label(label).map(|n| n.rect())
}

/// The 2 px strokes of an X inside `area`.
fn strokes_in(h: &Harness<Panel>, area: Rect) -> Vec<[Pos2; 2]> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::LineSegment { points, stroke }
                if stroke.color == theme::TEXT_ON_ACCENT
                    && stroke.width == theme::STROKE_THICK
                    && area.contains(points[0])
                    && area.contains(points[1]) =>
            {
                Some(*points)
            }
            _ => None,
        })
        .collect()
}

/// The painted part of the button whose hit area is `hit`.
fn chip_of(hit: Rect) -> Rect {
    Rect::from_min_size(hit.min, vec2(hit.width(), theme::TIMELINE_CAP_HEIGHT))
}

fn compact(ui: &mut egui::Ui, cx: &mut Cx, rect: Rect) {
    timeline::show_with(ui, cx, rect, true);
}

#[test]
fn set_flag_shows_an_x_beside_it() {
    let h = line(testing::normal_file());
    assert!(x_rect(&h, labels::RESET_IN).is_none());
    assert!(x_rect(&h, labels::RESET_OUT).is_none());

    let h = line(ranged(Some(30.0), Some(90.0)));
    let (in_cap, fill) = cap(&h, labels::IN).unwrap();
    let (out_cap, _) = cap(&h, labels::OUT).unwrap();
    let a = x_rect(&h, labels::RESET_IN).expect("IN's X");
    let b = x_rect(&h, labels::RESET_OUT).expect("OUT's X");
    // IN's X just right of the IN cap, OUT's X just left of the OUT cap.
    assert!(
        a.left() >= in_cap.right() - 0.5 && a.left() - in_cap.right() < 2.0,
        "{a:?}"
    );
    assert!(
        b.right() <= out_cap.left() + 0.5 && out_cap.left() - b.right() < 2.0,
        "{b:?}"
    );
    // A button filled as its cap, with an X of two strokes, inside the strip.
    assert_eq!(fill, theme::ACCENT);
    for r in [a, b] {
        assert_eq!(fills_at(&h, chip_of(r)), [fill]);
        let lines = strokes_in(&h, r);
        assert_eq!(lines.len(), 2, "{lines:?}");
        for l in lines {
            for p in l {
                assert!(p.y >= band().top() && p.y <= band().top() + theme::TIMELINE_CAP_HEIGHT);
            }
        }
    }
    // Only the point that is set has an X.
    let h = line(ranged(Some(30.0), None));
    assert!(x_rect(&h, labels::RESET_IN).is_some());
    assert!(x_rect(&h, labels::RESET_OUT).is_none());
}

#[test]
fn x_hit_area_is_at_least_24px() {
    let h = line(ranged(Some(30.0), Some(90.0)));
    for label in [labels::RESET_IN, labels::RESET_OUT] {
        let r = x_rect(&h, label).unwrap();
        assert!(r.width() >= 24.0 && r.height() >= 24.0, "{label}: {r:?}");
        let icon = strokes_in(&h, r)
            .into_iter()
            .flatten()
            .fold(Rect::NOTHING, |b, p| b.union(Rect::from_pos(p)));
        assert!(
            icon.width() < r.width() && icon.height() < r.height(),
            "{icon:?}"
        );
        assert_eq!(icon.width(), theme::TIMELINE_RESET_ICON);
    }
}

#[test]
fn x_button_changes_under_the_pointer() {
    let mut h = line(ranged(Some(30.0), Some(90.0)));
    let a = x_rect(&h, labels::RESET_IN).unwrap();
    let b = x_rect(&h, labels::RESET_OUT).unwrap();
    // Over the part of the hit area that is not painted, too.
    h.hover_at(Pos2::new(a.center().x, a.bottom() - 2.0));
    h.run();
    assert_eq!(fills_at(&h, chip_of(a)), [theme::ACCENT_HOVER]);
    assert_eq!(fills_at(&h, chip_of(b)), [theme::ACCENT]);
}

#[test]
fn press_on_x_resets_only_that_point() {
    use egui_kittest::kittest::Queryable;
    let mut h = line(ranged(Some(30.0), Some(90.0)));
    h.get_by_label(labels::RESET_IN).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ClearIn]);

    let mut h = line(ranged(Some(30.0), Some(90.0)));
    h.get_by_label(labels::RESET_OUT).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ClearOut]);

    // A real press on the part of the X over the track does not seek or open a field.
    let mut h = line(ranged(Some(30.0), Some(90.0)));
    let r = x_rect(&h, labels::RESET_IN).unwrap();
    let p = Pos2::new(r.center().x, r.bottom() - 2.0);
    assert!(track().contains(p));
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    assert_eq!(h.state().actions, [Action::ClearIn]);
    assert!(h.state().view.cap_field.is_none());
}

#[test]
fn press_on_cap_opens_the_field_at_once() {
    let mut h = quick_line(ranged(Some(30.0), Some(90.0)));
    let (in_cap, _) = cap(&h, labels::IN).unwrap();
    h.hover_at(in_cap.center());
    h.run();
    h.drag_at(in_cap.center());
    h.step();
    h.drop_at(in_cap.center());
    h.step();
    // The frame of the release: no wait for a second press.
    let field = h.state().view.cap_field.clone();
    assert_eq!(field.map(|f| f.point), Some(Point::In));
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
}

#[test]
fn x_moves_with_its_flag() {
    let at = |a: f64, b: Option<f64>| {
        let h = line(ranged(Some(a), b));
        x_rect(&h, labels::RESET_IN).unwrap()
    };
    let (one, two) = (at(30.0, None), at(40.0, None));
    assert!(
        near(two.left() - one.left(), x(40.0) - x(30.0)),
        "{one:?} {two:?}"
    );
    // Setting OUT does not move IN's X.
    assert_eq!(at(30.0, None), at(30.0, Some(90.0)));
    let out = |b: f64| {
        let h = line(ranged(None, Some(b)));
        x_rect(&h, labels::RESET_OUT).unwrap()
    };
    let (one, two) = (out(80.0), out(100.0));
    assert!(
        near(two.left() - one.left(), x(100.0) - x(80.0)),
        "{one:?} {two:?}"
    );
}

#[test]
fn close_flags_put_their_x_outside() {
    for (a, b) in [(50.0, 50.2), (50.0, 52.0), (60.0, 61.0)] {
        let h = line(ranged(Some(a), Some(b)));
        let (in_cap, _) = cap(&h, labels::IN).unwrap();
        let (out_cap, _) = cap(&h, labels::OUT).unwrap();
        let xi = x_rect(&h, labels::RESET_IN).unwrap();
        let xo = x_rect(&h, labels::RESET_OUT).unwrap();
        // The two are outside the caps, and each is next to its own cap.
        let gap = |r: Rect, c: Rect| (r.left() - c.right()).max(c.left() - r.right());
        assert!(gap(xi, in_cap) < 2.0, "{a}: {xi:?} {in_cap:?}");
        assert!(gap(xo, out_cap) < 2.0, "{b}: {xo:?} {out_cap:?}");
        let caps = in_cap.union(out_cap);
        assert!(!xi.intersects(caps) && !xo.intersects(caps), "{a} {b}");
        for r in [xi, xo] {
            assert!(!r.intersects(in_cap) && !r.intersects(out_cap), "{r:?}");
        }
    }
    // IN alone near the end: its X stays off the resting OUT cap.
    let h = line(ranged(Some(119.0), None));
    let (out_cap, _) = cap(&h, labels::OUT).unwrap();
    let xi = x_rect(&h, labels::RESET_IN).unwrap();
    assert!(!xi.intersects(out_cap), "{xi:?} {out_cap:?}");
}

#[test]
fn fullscreen_band_x_does_not_overlap_the_caps() {
    let size = [1280.0, 720.0];
    for (a, b) in [
        (Some(30.0), Some(90.0)),
        (Some(30.0), Some(119.5)),
        (Some(0.5), Some(1.0)),
        (Some(118.0), Some(119.0)),
        (None, Some(119.8)),
        (Some(60.0), Some(60.5)),
    ] {
        let mut h = harness(ranged(a, b), size, |r| r.timeline, compact);
        h.run();
        let band = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))).timeline;
        let caps: Vec<Rect> = [labels::IN, labels::OUT]
            .iter()
            .filter_map(|l| cap(&h, l).map(|c| c.0))
            .collect();
        assert_eq!(caps.len(), 2);
        let xs: Vec<Rect> = [labels::RESET_IN, labels::RESET_OUT]
            .iter()
            .filter_map(|l| x_rect(&h, l))
            .collect();
        assert_eq!(
            xs.len(),
            usize::from(a.is_some()) + usize::from(b.is_some())
        );
        for r in &xs {
            assert!(
                band.contains_rect(*r),
                "{a:?} {b:?}: {r:?} outside {band:?}"
            );
            for c in &caps {
                assert!(!r.intersects(*c), "{a:?} {b:?}: {r:?} over the cap {c:?}");
            }
        }
        if let [p, q] = xs[..] {
            assert!(!p.intersects(q), "{p:?} {q:?}");
        }
    }
}

#[test]
fn strip_has_no_separate_reset_buttons() {
    for vm in [ranged(Some(30.0), Some(90.0)), ranged(Some(100.0), None)] {
        let h = line(vm);
        let shown = texts(&h);
        assert!(
            !shown
                .iter()
                .any(|t| t == labels::RESET_IN || t == labels::RESET_OUT),
            "{shown:?}"
        );
        // Nothing over the to-end readout: the X sits by its flag.
        let readout = Rect::from_min_max(
            Pos2::new(
                band().right() - theme::SPACE_5 - theme::TIMELINE_TO_END_WIDTH,
                band().top(),
            ),
            band().max,
        );
        for label in [labels::RESET_IN, labels::RESET_OUT] {
            if let Some(r) = x_rect(&h, label) {
                assert!(!r.intersects(readout), "{label} {r:?}");
            }
        }
    }
}

#[test]
fn double_press_on_cap_does_not_reset() {
    for (point, label) in [(Point::In, labels::IN), (Point::Out, labels::OUT)] {
        let mut h = quick_line(ranged(Some(30.0), Some(90.0)));
        let (rect, _) = cap(&h, label).unwrap();
        double_click(&mut h, rect.center());
        let actions = &h.state().actions;
        assert!(
            !actions.contains(&Action::ClearIn) && !actions.contains(&Action::ClearOut),
            "{actions:?}"
        );
        // The field the first press opened stays open: it does not flash.
        let field = h.state().view.cap_field.clone();
        assert_eq!(field.map(|f| f.point), Some(point));
    }
}
