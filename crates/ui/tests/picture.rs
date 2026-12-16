mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::AlphaView;
use anyplay_ui::panels::picture::{self, Framing};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{testing, theme};
use common::*;
use egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, TouchPhase, Vec2, pos2,
    vec2,
};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn area() -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).picture
}

/// Where the video is inside the picture area.
fn video() -> Rect {
    anyplay_ui::panels::alpha_view::video_rects(area(), 16.0 / 9.0, AlphaView::Fill)[0]
}

fn panel<'a>() -> Harness<'a, Panel> {
    harness(
        testing::normal_file(),
        SIZE,
        |r: &Regions| r.picture,
        picture::show,
    )
}

/// The default step of 0.25 s is longer than the 0.3 s of a double click.
fn quick_panel<'a>() -> Harness<'a, Panel> {
    Harness::builder()
        .with_size(SIZE)
        .with_step_dt(0.02)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = Regions::of(ui.ctx().content_rect()).picture;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    picture::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm: testing::normal_file(),
                view: ViewState::default(),
                actions: Vec::new(),
            },
        )
}

fn framing(h: &Harness<Panel>) -> Framing {
    h.state().view.framing
}

fn press(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

fn drag(h: &mut Harness<Panel>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    let mid = from + (to - from) * 0.5;
    h.hover_at(mid);
    h.run();
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
}

fn wheel(h: &mut Harness<Panel>, at: Pos2, notches: f32) {
    h.hover_at(at);
    h.run();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, notches),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    // egui spreads a wheel step over several frames.
    h.run_steps(40);
}

fn anchor_of(p: Pos2) -> Vec2 {
    let v = video();
    vec2((p.x - v.left()) / v.width(), (p.y - v.top()) / v.height())
}

fn toggles(h: &Harness<Panel>) -> usize {
    h.state()
        .actions
        .iter()
        .filter(|a| **a == Action::TogglePlay)
        .count()
}

#[test]
fn picture_click_toggles_pause() {
    let mut h = panel();
    h.run();
    press(&mut h, video().center());
    assert_eq!(h.state().actions, [Action::TogglePlay]);
    // A camera has nothing to pause, and the bars beside the video are not the picture.
    let mut live = panel();
    live.state_mut().vm = testing::live();
    live.run();
    press(&mut live, video().center());
    assert!(live.state().actions.is_empty());
}

#[test]
fn picture_drag_does_not_toggle_pause() {
    let mut h = panel();
    h.run();
    let c = video().center();
    drag(&mut h, c, c + vec2(picture::DRAG_THRESHOLD + 12.0, 0.0));
    assert_eq!(toggles(&h), 0, "{:?}", h.state().actions);
    // A small move is still a click.
    let mut h = panel();
    h.run();
    drag(&mut h, c, c + vec2(picture::DRAG_THRESHOLD - 3.0, 0.0));
    assert_eq!(toggles(&h), 1, "{:?}", h.state().actions);
}

#[test]
fn scroll_zooms_around_the_pointer() {
    let mut h = panel();
    h.run();
    let p = video().left_top() + vec2(video().width() * 0.25, video().height() * 0.3);
    let before = Framing::default().point_at(anchor_of(p));
    wheel(&mut h, p, 1.0);
    let f = framing(&h);
    assert!((f.zoom - picture::WHEEL_STEP).abs() < 1e-3, "{}", f.zoom);
    let after = f.point_at(anchor_of(p));
    assert!((after - before).length() < 1e-4, "{before:?} {after:?}");
    // Scrolling the other way undoes it.
    wheel(&mut h, p, -1.0);
    assert!((framing(&h).zoom - 1.0).abs() < 1e-3);
    assert!(toggles(&h) == 0);
}

#[test]
fn zoom_is_limited_to_1x_and_16x() {
    let mut h = panel();
    h.run();
    let p = video().center();
    wheel(&mut h, p, -5.0);
    assert_eq!(framing(&h), Framing::default());
    for _ in 0..40 {
        wheel(&mut h, p, 3.0);
    }
    assert_eq!(framing(&h).zoom, 16.0);
    let v = framing(&h).visible();
    assert!(v.min.x >= 0.0 && v.min.y >= 0.0 && v.max.x <= 1.0 + 1e-6 && v.max.y <= 1.0 + 1e-6);
    for _ in 0..80 {
        wheel(&mut h, p, -3.0);
    }
    assert_eq!(framing(&h).zoom, 1.0);
    assert_eq!(framing(&h).center, Vec2::splat(0.5), "fit is centered");
}

#[test]
fn zoomed_drag_pans_inside_the_picture() {
    let mut h = panel();
    h.run();
    let c = video().center();
    // 1.1^14 is about 3.8x.
    wheel(&mut h, c, 14.0);
    let z = framing(&h).zoom;
    assert!(z > 3.0);
    // Dragging the picture to the left shows more of the right.
    drag(&mut h, c, c + vec2(-100.0, 0.0));
    let f = framing(&h);
    let want = 0.5 + 100.0 / (video().width() * z);
    assert!((f.center.x - want).abs() < 1e-3, "{} {want}", f.center.x);
    assert!((f.center.y - 0.5).abs() < 1e-4);
    assert_eq!(toggles(&h), 0);
    // A far drag stops at the edge of the video.
    drag(&mut h, c, c + vec2(-3000.0, 0.0));
    let f = framing(&h);
    assert!((f.visible().max.x - 1.0).abs() < 1e-5, "{:?}", f.visible());
    drag(&mut h, c, pos2(c.x, c.y + 800.0));
    assert!(framing(&h).visible().min.y >= -1e-6);
    // At fit a drag pans nothing.
    let mut fit = panel();
    fit.run();
    drag(&mut fit, c, c + vec2(-100.0, 0.0));
    assert_eq!(framing(&fit), Framing::default());
}

#[test]
fn minimap_shows_only_when_zoomed() {
    let mut h = panel();
    h.run();
    let map = picture::minimap_rect(video());
    assert!(video().contains_rect(map), "{map:?}");
    assert!(map.right() <= video().right() - theme::SPACE_5 + 0.01);
    assert!(map.bottom() <= video().bottom() - theme::SPACE_5 + 0.01);
    assert!((map.width() / map.height() - 16.0 / 9.0).abs() < 0.02);
    assert!(fills_at(&h, map).is_empty());
    wheel(&mut h, video().center(), 5.0);
    assert!(!fills_at(&h, map).is_empty(), "no minimap while zoomed");
    wheel(&mut h, video().center(), -5.0);
    assert!(fills_at(&h, map).is_empty(), "the minimap stays at 1x");
}

#[test]
fn minimap_rectangle_matches_the_framing() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().left_top() + vec2(100.0, 80.0), 12.0);
    let f = framing(&h);
    let map = picture::minimap_rect(video());
    let view = picture::minimap_view(&f, map);
    assert!(map.contains_rect(view), "{map:?} {view:?}");
    assert!((view.width() / map.width() - 1.0 / f.zoom).abs() < 1e-3);
    assert!((view.height() / map.height() - 1.0 / f.zoom).abs() < 1e-3);
    assert!(
        !strokes_at(&h, view).is_empty(),
        "the frame is not drawn at {view:?}"
    );
    // The framing moves, the rectangle follows it.
    let c = video().center();
    drag(&mut h, c, c + vec2(-60.0, -40.0));
    let moved = picture::minimap_view(&framing(&h), map);
    assert_ne!(moved, view);
    assert!(!strokes_at(&h, moved).is_empty());
}

#[test]
fn minimap_drag_moves_the_frame() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().center(), 20.0);
    let map = picture::minimap_rect(video());
    let target = map.left_top() + vec2(map.width() * 0.25, map.height() * 0.75);
    press(&mut h, target);
    let f = framing(&h);
    assert!((f.center.x - 0.25).abs() < 1e-2, "{:?}", f.center);
    assert!((f.center.y - 0.75).abs() < 1e-2, "{:?}", f.center);
    assert_eq!(
        toggles(&h),
        0,
        "a press on the minimap is not a click on the picture"
    );
    // A drag follows the pointer and stops at the edge.
    drag(&mut h, target, map.left_top() - vec2(30.0, 30.0));
    let v = framing(&h).visible();
    assert!(v.min.x.abs() < 1e-5 && v.min.y.abs() < 1e-5, "{v:?}");
    assert_eq!(toggles(&h), 0);
}

#[test]
fn double_click_and_zero_key_reset_zoom() {
    let c = video().center();
    let mut h = quick_panel();
    h.run();
    wheel(&mut h, c, 10.0);
    assert!(!framing(&h).is_fit());
    h.hover_at(c + vec2(-50.0, 0.0));
    h.run();
    let p = c + vec2(-50.0, 0.0);
    h.drag_at(p);
    h.drop_at(p);
    h.drag_at(p);
    h.drop_at(p);
    h.run();
    assert!(framing(&h).is_fit(), "{:?}", framing(&h));

    let mut h = panel();
    h.run();
    wheel(&mut h, c, 10.0);
    h.key_press(Key::Num0);
    h.run();
    assert_eq!(framing(&h), Framing::default());
    // At fit the key is not taken, so the meters still get it.
    h.key_press(Key::Num0);
    h.run();
    assert_eq!(framing(&h), Framing::default());
}

#[test]
fn zoom_resets_when_a_file_opens() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().center(), 10.0);
    assert!(!framing(&h).is_fit());
    h.state_mut().vm.top_bar.path = "/synthetic/other.mov".into();
    h.run();
    assert_eq!(framing(&h), Framing::default());
    // Close also resets it.
    wheel(&mut h, video().center(), 10.0);
    assert!(!framing(&h).is_fit());
    h.state_mut().vm = testing::empty();
    h.run();
    assert_eq!(framing(&h), Framing::default());
}
