mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::AlphaView;
use anyplay_ui::panels::picture::{self, Framing};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{labels, testing, theme};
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

/// The alarm column, where the minimap sits.
fn alarms() -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).alarms
}

fn map() -> Rect {
    picture::minimap_rect(alarms(), area(), 16.0 / 9.0, true)
}

fn zoomed(h: &mut Harness<Panel>, zoom: f32) {
    h.state_mut().view.framing = Framing::default().zoom_at(Vec2::splat(0.5), zoom);
    h.run();
}

fn pinch(h: &mut Harness<Panel>, at: Pos2, factor: f32) {
    h.hover_at(at);
    h.run();
    h.event(Event::Zoom(factor));
    h.run();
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
        .filter(|a| **a == Action::PlayPause)
        .count()
}

#[test]
fn picture_click_toggles_pause() {
    let mut h = panel();
    h.run();
    press(&mut h, video().center());
    // As Space, never PAUSE: a click while paused plays and does not go to the first frame.
    assert_eq!(h.state().actions, [Action::PlayPause]);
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
fn minimap_shows_at_fit_and_while_zoomed() {
    let mut h = panel();
    h.run();
    let map = map();
    assert!((map.width() / map.height() - 16.0 / 9.0).abs() < 0.02);
    assert!(!fills_at(&h, map).is_empty(), "no minimap at 1x");
    wheel(&mut h, video().center(), 5.0);
    assert!(!fills_at(&h, map).is_empty(), "no minimap while zoomed");
    wheel(&mut h, video().center(), -5.0);
    assert!(!fills_at(&h, map).is_empty(), "the minimap left at 1x");
}

#[test]
fn minimap_rectangle_matches_the_framing() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().left_top() + vec2(100.0, 80.0), 12.0);
    let f = framing(&h);
    let map = map();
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
    let map = map();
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
    assert!(!framing(&h).is_fit(), "plain 0 does not reset the zoom");
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num0);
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

#[test]
fn zoom_resets_when_the_same_file_opens_again() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().center(), 10.0);
    assert!(!framing(&h).is_fit());
    h.state_mut().vm.open_count += 1;
    h.run();
    assert_eq!(framing(&h), Framing::default());
}

#[test]
fn minimap_is_outside_the_video_rect() {
    let mut h = panel();
    h.run();
    let map = map();
    assert!(!map.intersects(video()), "{map:?} {:?}", video());
    assert!(alarms().contains_rect(map), "{map:?} {:?}", alarms());
    zoomed(&mut h, 4.0);
    assert!(!fills_at(&h, map).is_empty(), "the minimap is not drawn");
    // The smallest window still keeps it in the column, under the list.
    let small = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let r = Regions::of(small);
    let m = picture::minimap_rect(r.alarms, r.picture, 16.0 / 9.0, true);
    assert!(r.alarms.contains_rect(m), "{m:?} {:?}", r.alarms);
    assert!(!m.intersects(r.picture));
    // A tall picture still fits the slot.
    let tall = picture::minimap_rect(r.alarms, r.picture, 9.0 / 16.0, true);
    assert!(r.alarms.contains_rect(tall), "{tall:?}");
    // With no column (fullscreen) it takes the picture area's corner.
    let fs = picture::minimap_rect(r.alarms, r.picture, 16.0 / 9.0, false);
    assert!(r.picture.contains_rect(fs));
}

#[test]
fn minimap_shows_the_zoom_factor() {
    let mut h = panel();
    h.run();
    assert!(
        texts(&h).contains(&"1.0\u{d7}".to_string()),
        "{:?}",
        texts(&h)
    );
    assert_eq!(
        text_color(&h, "1.0\u{d7}"),
        Some(theme::now().text_muted),
        "fit is normal"
    );
    zoomed(&mut h, 4.0);
    assert!(
        texts(&h).contains(&"4.0\u{d7}".to_string()),
        "{:?}",
        texts(&h)
    );
    assert_eq!(
        text_color(&h, "4.0\u{d7}"),
        Some(theme::now().status_warn),
        "a zoomed factor is a caution"
    );
    zoomed(&mut h, 2.0);
    let (_, at) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "2.0\u{d7}")
        .unwrap();
    assert!(map().contains_rect(at), "{at:?}");
    // It sits in the top left corner of a reticle that can hold it.
    let view = picture::minimap_view(&framing(&h), map());
    assert!(
        (at.left() - view.left()).abs() < 12.0 && (at.top() - view.top()).abs() < 12.0,
        "{at:?} {view:?}"
    );
    assert_eq!(picture::zoom_text(16.0), "16.0\u{d7}");
}

#[test]
fn zoom_factor_has_no_fill_and_clears_the_reticle() {
    let mut h = panel();
    let map = map();
    for zoom in [1.0, 2.0, 4.0, 10.7, 16.0] {
        for center in [Vec2::ZERO, Vec2::splat(0.5), Vec2::splat(1.0)] {
            h.state_mut().view.framing = Framing::default()
                .zoom_at(Vec2::splat(0.5), zoom)
                .centered_on(center);
            h.run();
            let label = picture::zoom_text(zoom);
            let (_, at) = text_rects(&h)
                .into_iter()
                .find(|(t, _)| *t == label)
                .unwrap();
            let view = picture::minimap_view(&framing(&h), map);
            let inside = view.shrink(theme::STROKE_THICK).contains_rect(at);
            assert!(
                inside || !view.intersects(at),
                "{label} crosses the reticle: {at:?} {view:?}"
            );
            assert!(map.contains_rect(at), "{label} leaves the map: {at:?}");
            let chip = shapes(&h).into_iter().any(|s| {
                matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0
                    && r.rect != map && map.contains_rect(r.rect) && r.rect.intersects(at))
            });
            assert!(!chip, "{label} has a fill behind it");
        }
    }
}

#[test]
fn minimap_wheel_zooms_about_the_pointer() {
    let mut h = panel();
    h.run();
    zoomed(&mut h, 4.0);
    let before = framing(&h);
    let m = map();
    // A point of the picture inside the visible part.
    let q = vec2(0.58, 0.54);
    let at = m.min + q * m.size();
    wheel(&mut h, at, 5.0);
    let after = framing(&h);
    assert!(after.zoom > before.zoom * 1.5, "{after:?}");
    let place = |f: &Framing| (q - f.visible().min.to_vec2()) / Vec2::splat(1.0 / f.zoom);
    assert!((place(&before) - place(&after)).length() < 1e-3);
    // The wheel on the minimap does not zoom the picture twice.
    wheel(&mut h, at, -50.0);
    assert!(framing(&h).is_fit());
}

#[test]
fn minimap_pinch_zooms() {
    let mut h = panel();
    h.run();
    zoomed(&mut h, 4.0);
    let m = map();
    let q = vec2(0.45, 0.5);
    let at = m.min + q * m.size();
    let before = framing(&h);
    pinch(&mut h, at, 2.0);
    let after = framing(&h);
    assert!((after.zoom - 8.0).abs() < 1e-3, "{after:?}");
    let place = |f: &Framing| (q - f.visible().min.to_vec2()) / Vec2::splat(1.0 / f.zoom);
    assert!((place(&before) - place(&after)).length() < 1e-3);
    pinch(&mut h, at, 0.01);
    assert!(framing(&h).is_fit());
    assert_eq!(toggles(&h), 0);
}

#[test]
fn minimap_double_click_goes_back_to_fit() {
    let mut h = quick_panel();
    h.run();
    zoomed(&mut h, 6.0);
    let p = map().center() + vec2(10.0, 5.0);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.drop_at(p);
    h.drag_at(p);
    h.drop_at(p);
    h.run();
    assert!(framing(&h).is_fit(), "{:?}", framing(&h));
    assert_eq!(toggles(&h), 0);
}

#[test]
fn pinch_zooms_the_picture_about_the_pointer() {
    let mut h = panel();
    h.run();
    let at = video().left_top() + vec2(120.0, 90.0);
    let point = Framing::default().point_at(anchor_of(at));
    pinch(&mut h, at, 2.0);
    let f = framing(&h);
    assert!((f.zoom - 2.0).abs() < 1e-3, "{f:?}");
    let now = f.point_at(anchor_of(at));
    assert!((now - point).length() < 1e-3, "{now:?} {point:?}");
    // Pinching in again from the same spot keeps the point fixed.
    pinch(&mut h, at, 1.5);
    let g = framing(&h);
    assert!((g.zoom - 3.0).abs() < 1e-3, "{g:?}");
    assert!((g.point_at(anchor_of(at)) - point).length() < 1e-3);
    // A pinch is not a wheel step and not a click.
    assert_eq!(toggles(&h), 0);
}

#[test]
fn pinch_respects_the_zoom_limits() {
    let mut h = panel();
    h.run();
    let c = video().center();
    pinch(&mut h, c, 100.0);
    assert_eq!(framing(&h).zoom, picture::ZOOM_MAX);
    pinch(&mut h, c, 2.0);
    assert_eq!(framing(&h).zoom, picture::ZOOM_MAX);
    pinch(&mut h, c, 0.001);
    assert_eq!(framing(&h), Framing::default());
    // Out from fit stays at fit.
    pinch(&mut h, c, 0.5);
    assert!(framing(&h).is_fit());
    // A pinch over the black surround is not on the picture.
    let beside = pos2(area().center().x, area().top() + 2.0);
    assert!(!video().contains(beside), "no surround at {beside:?}");
    pinch(&mut h, beside, 2.0);
    assert!(framing(&h).is_fit());
}

#[test]
fn shift_zero_resets_the_zoom() {
    let mut h = panel();
    h.run();
    wheel(&mut h, video().center(), 10.0);
    assert!(!framing(&h).is_fit());
    h.key_press(Key::Num0);
    h.run();
    assert!(!framing(&h).is_fit(), "plain 0 is the jump to the start");
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num0);
    h.run();
    assert_eq!(framing(&h), Framing::default());
}

#[test]
fn picture_has_no_alpha_badge() {
    for view in AlphaView::ALL {
        let mut vm = testing::normal_file();
        vm.picture.alpha = true;
        vm.picture.alpha_view = view;
        let mut h = harness(vm, SIZE, |r: &Regions| r.picture, picture::show);
        h.run();
        // No ALPHA word and no box at the top left, where the badge was: the CODEC cell carries the ALPHA tag.
        assert!(
            !texts(&h).iter().any(|t| t == labels::ALPHA),
            "{view:?}: {:?}",
            texts(&h)
        );
        let corner = Rect::from_min_size(area().min, vec2(116.0, 64.0));
        assert!(fill_colors_in(&h, corner).is_empty(), "{view:?}");
        assert!(strokes_at(&h, corner).is_empty(), "{view:?}");
        assert!(
            !text_rects(&h).iter().any(|(_, r)| corner.intersects(*r)),
            "{view:?}"
        );
    }
}

#[test]
fn an_open_settings_panel_keeps_the_minimap_and_takes_the_press() {
    let mut h = panel();
    zoomed(&mut h, 4.0);
    h.state_mut().vm.settings_open = true;
    h.run();
    let before = framing(&h);
    press(&mut h, video().center());
    press(&mut h, map().min + vec2(4.0, 4.0));
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    assert_eq!(framing(&h), before);
    assert!(
        texts(&h).contains(&picture::zoom_text(4.0)),
        "the minimap goes away while SETTINGS is open"
    );
}
