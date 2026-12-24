//! The fullscreen band's controls and timeline, the floating scope overlay, the pinned picture
//! and the pointer hide (SPEC 7.1).

mod common;

use anyplay_ui::action::Action;
use anyplay_ui::fonts;
use anyplay_ui::model::*;
use anyplay_ui::panels::{timeline, transport};
use anyplay_ui::shell::{self, Corner, Output, OverlayPos, Shell};
use anyplay_ui::{labels, testing, theme};
use egui::{CursorIcon, Key, Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
    actions: Vec<Action>,
}

fn harness<'a>(vm: ViewModel, size: [f32; 2], step_dt: f32) -> Harness<'a, App> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(step_dt)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
                app.last = Some(out);
            },
            App {
                shell: Shell::default(),
                vm,
                last: None,
                actions: Vec::new(),
            },
        )
}

const SIZE: [f32; 2] = [1920.0, 1080.0];

fn window(size: [f32; 2]) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))
}

fn full() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.fullscreen = true;
    vm
}

/// The channel count that sizes the meter overlay.
fn channels(h: &Harness<App>) -> usize {
    h.state().vm.audio.channels.len()
}

fn app_sized<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, App> {
    let mut h = harness(vm, size, 0.25);
    // Two frames (0.5 s): `run` would also wait out the band's 2 s repaint timer.
    h.run_steps(2);
    h
}

fn app<'a>(vm: ViewModel) -> Harness<'a, App> {
    app_sized(vm, SIZE)
}

fn out<'a>(h: &'a Harness<App>) -> &'a Output {
    h.state().last.as_ref().unwrap()
}

fn band(h: &Harness<App>) -> Rect {
    out(h).regions.transport
}

fn take_actions(h: &mut Harness<App>) -> Vec<Action> {
    std::mem::take(&mut h.state_mut().actions)
}

fn press(h: &mut Harness<App>, p: Pos2) {
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
}

/// Drags from `from` to `to` in steps, as a hand would, and lets go.
fn drag(h: &mut Harness<App>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.hover_at(from + (to - from) * 0.5);
    h.step();
    h.hover_at(to);
    h.step();
    h.drop_at(to);
    h.step();
}

fn rects_with_fill(h: &Harness<App>, fill: egui::Color32) -> Vec<Rect> {
    common::shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn fullscreen_band_holds_pin_meters_scopes_and_fullscreen() {
    let h = app(full());
    let band = band(&h);
    let controls = [
        (labels::PIN, shell::pin_rect(band)),
        (labels::METER_OVERLAY, shell::band_meters_rect(band)),
        (labels::SCOPE_OVERLAY, shell::band_scopes_rect(band)),
        (labels::FULLSCREEN, shell::band_leave_rect(band)),
    ];
    for (label, want) in controls {
        let got = h.get_by_label(label).rect();
        assert_eq!(got, want, "{label}");
        // In the band, not hanging over it.
        assert!(band.contains_rect(got), "{label} {got:?} not in {band:?}");
    }
    // At the right end, in two rows centered on the band, each a full 36 px hit target, and right
    // of the timeline.
    let left = controls.iter().map(|c| c.1.left()).fold(f32::MAX, f32::min);
    let right = controls.iter().map(|c| c.1.right()).fold(0.0, f32::max);
    let top = controls.iter().map(|c| c.1.top()).fold(f32::MAX, f32::min);
    let bottom = controls.iter().map(|c| c.1.bottom()).fold(0.0, f32::max);
    assert_eq!(right, band.right() - theme::SPACE_5);
    assert!(((top + bottom) / 2.0 - band.center().y).abs() < 0.5);
    for (label, r) in controls {
        assert!(r.height() >= theme::CONTROL_H, "{label} {r:?}");
    }
    assert!(out(&h).regions.timeline.right() < left);
    // No two overlap.
    for (i, a) in controls.iter().enumerate() {
        for b in &controls[i + 1..] {
            assert!(!a.1.intersects(b.1), "{} and {}", a.0, b.0);
        }
    }
    // Each one acts: METERS hides the meters, SCOPES asks for the scope, FULLSCREEN leaves.
    let mut h = app(full());
    press(&mut h, shell::band_meters_rect(band).center());
    assert_eq!(out(&h).overlay, None);
    press(&mut h, shell::band_scopes_rect(band).center());
    press(&mut h, shell::band_leave_rect(band).center());
    let actions = take_actions(&mut h);
    assert!(
        actions.contains(&Action::SetScopeOverlay(true)),
        "{actions:?}"
    );
    assert!(
        actions.contains(&Action::SetFullscreen(false)),
        "{actions:?}"
    );
}

#[test]
fn pin_is_an_icon_and_latches_while_pinned() {
    let mut h = app(full());
    let pin = shell::pin_rect(band(&h));
    // An icon: the name is there for the screen reader and the hover, but no text is painted.
    assert!(h.query_by_label(labels::PIN).is_some());
    assert!(!common::texts(&h).iter().any(|t| t == labels::PIN));
    let latched = |h: &Harness<App>| rects_with_fill(h, theme::now().latch).contains(&pin);
    assert!(!latched(&h), "not pinned: grey");
    press(&mut h, pin.center());
    assert!(h.state().shell.view.band_pinned);
    // Move off the pin, so the hover does not change the fill.
    h.hover_at(pos2(600.0, 400.0));
    h.run_steps(1);
    assert!(latched(&h), "pinned: latch");
    // The icon is drawn in the text-on-latch ink.
    let ink = common::polygon_fills_in(&h, pin);
    assert!(ink.contains(&theme::now().text_on_latch), "{ink:?}");
    press(&mut h, pin.center());
    h.hover_at(pos2(600.0, 400.0));
    h.run_steps(1);
    assert!(!h.state().shell.view.band_pinned);
    assert!(!latched(&h), "let go: grey again");
    // The hover text says the name and what it does.
    h.hover_at(pin.center());
    h.run_steps(8);
    let texts = common::texts(&h);
    assert!(
        texts
            .iter()
            .any(|t| t.contains(labels::PIN) && t.contains(labels::HELP_PIN)),
        "{texts:?}"
    );
}

#[test]
fn scopes_toggle_shows_a_floating_scope_overlay() {
    let mut h = app(full());
    assert_eq!(out(&h).scope_overlay, None, "off by default");
    assert!(!out(&h).scopes_wanted, "a hidden overlay bins no frame");
    // Fullscreen has no tabs, so a SCOPES tab left open behind it reads no frame.
    h.state_mut().shell.view.tab = Tab::Scopes;
    h.run_steps(1);
    assert!(!out(&h).scopes_wanted);
    let scopes = shell::band_scopes_rect(band(&h));
    press(&mut h, scopes.center());
    assert_eq!(take_actions(&mut h), [Action::SetScopeOverlay(true)]);
    h.state_mut().vm.scopes.overlay = true;
    h.run_steps(4);
    let r = out(&h)
        .scope_overlay
        .expect("the scope floats over the picture");
    assert!(out(&h).scopes_wanted, "a shown overlay bins the frame");
    assert!(shell::overlay_area(window(SIZE)).contains_rect(r));
    // The SCOPES button is latched while it shows.
    h.hover_at(pos2(600.0, 400.0));
    h.run_steps(1);
    assert!(rects_with_fill(&h, theme::now().latch).contains(&scopes));
    // It has the meter overlay's frame: the strip with HIDE, the rim and the soft shadow.
    let rim = common::shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(x) if x.rect == r
            && x.stroke.color == theme::now().shadow_rim && x.stroke.width == theme::STROKE)
    });
    assert!(rim, "no rim on the scope overlay");
    let shadow = common::shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(x) if x.fill == theme::now().shadow_block && x.blur_width == 24.0
            && r.contains(x.rect.center()))
    });
    assert!(shadow, "no soft shadow under the scope overlay");
    // HIDE asks for it off, and S toggles it as it does windowed.
    press(&mut h, shell::overlay_hide(r).center());
    assert_eq!(take_actions(&mut h), [Action::SetScopeOverlay(false)]);
    h.state_mut().vm.scopes.overlay = false;
    h.run_steps(4);
    assert_eq!(out(&h).scope_overlay, None);
    assert!(!out(&h).scopes_wanted);
    h.key_press(Key::S);
    h.run_steps(1);
    assert_eq!(take_actions(&mut h), [Action::SetScopeOverlay(true)]);
    // No picture (an error in the picture area): no overlay, and SCOPES is off.
    let mut vm = full();
    vm.scopes.overlay = true;
    vm.picture.error = Some((Fault::new(FaultKind::CannotPlayThisFile), String::new()));
    let h = app(vm);
    assert_eq!(out(&h).scope_overlay, None);
    assert!(!out(&h).scopes_wanted);
}

#[test]
fn scope_overlay_drags_and_snaps_like_the_meter_overlay() {
    let mut vm = full();
    vm.scopes.overlay = true;
    let mut h = harness(vm, SIZE, 0.01);
    h.run_steps(40);
    let area = shell::overlay_area(window(SIZE));
    let r = out(&h).scope_overlay.unwrap();
    // The meters hold the top left, so the scope starts in the next corner.
    assert_eq!(
        r,
        shell::scope_rect(area, OverlayPos::Corner(Corner::TopRight), 1)
    );
    let grab = shell::overlay_handle(r).center();
    let corner = shell::scope_rect(area, OverlayPos::Corner(Corner::BottomLeft), 1);
    // Let go 30 px short of the bottom left corner.
    let target = grab + (corner.min - r.min) + vec2(30.0, -10.0);
    h.hover_at(grab);
    h.run_steps(2);
    h.drag_at(grab);
    h.run_steps(2);
    h.hover_at(target);
    h.run_steps(2);
    // No lag: the panel is under the pointer in the frame of the move.
    let held = out(&h).scope_overlay.unwrap();
    assert!(
        (held.min - (r.min + (target - grab))).length() < 1.0,
        "{held:?}"
    );
    h.drop_at(target);
    h.step();
    let first = out(&h).scope_overlay.unwrap();
    assert_ne!(first.min, corner.min, "it glides, it does not jump");
    h.run_steps(30);
    assert_eq!(out(&h).scope_overlay.unwrap(), corner);
    // Far from every corner it stays where it was dropped, and never under the band.
    let r = corner;
    let grab = shell::overlay_handle(r).center();
    drag(&mut h, grab, grab + vec2(600.0, -300.0));
    h.run_steps(30);
    let s = out(&h).scope_overlay.unwrap();
    assert!(
        (s.min - (r.min + vec2(600.0, -300.0))).length() < 1.0,
        "{s:?}"
    );
    drag(
        &mut h,
        shell::overlay_handle(s).center(),
        pos2(900.0, 5000.0),
    );
    h.run_steps(30);
    let s = out(&h).scope_overlay.unwrap();
    assert!(s.bottom() <= band(&h).top(), "{s:?}");
}

#[test]
fn two_overlays_never_share_a_corner() {
    // The rule: a corner that the other shown overlay holds passes on clockwise.
    assert_eq!(shell::free_corner(Corner::TopLeft, None), Corner::TopLeft);
    assert_eq!(
        shell::free_corner(Corner::TopLeft, Some(Corner::TopLeft)),
        Corner::TopRight
    );
    assert_eq!(
        shell::free_corner(Corner::BottomLeft, Some(Corner::BottomLeft)),
        Corner::TopLeft
    );
    let area = shell::overlay_area(window(SIZE));
    let size = shell::scope_overlay_size(area, 1);
    let near = shell::float_rect(area, size, OverlayPos::Corner(Corner::BottomRight)).min
        - vec2(10.0, 10.0);
    assert_eq!(
        shell::snap_float(area, size, near, Some(Corner::BottomRight)),
        OverlayPos::Corner(Corner::BottomLeft)
    );

    let mut vm = full();
    vm.scopes.overlay = true;
    let mut h = harness(vm, SIZE, 0.01);
    h.run_steps(40);
    let corners = |h: &Harness<App>| {
        let v = &h.state().shell.view;
        (v.meter_float.pos, v.scope_float.pos)
    };
    assert_eq!(
        corners(&h),
        (
            OverlayPos::Corner(Corner::TopLeft),
            OverlayPos::Corner(Corner::TopRight)
        )
    );
    // The meters dropped into the scope's corner take the next free one.
    let m = out(&h).overlay.unwrap();
    let to = shell::overlay_rect(area, OverlayPos::Corner(Corner::TopRight), channels(&h));
    let grab = shell::overlay_handle(m).center();
    drag(&mut h, grab, grab + (to.min - m.min) - vec2(10.0, 0.0));
    h.run_steps(30);
    assert_eq!(
        corners(&h),
        (
            OverlayPos::Corner(Corner::BottomRight),
            OverlayPos::Corner(Corner::TopRight)
        )
    );
    let (m, s) = (out(&h).overlay.unwrap(), out(&h).scope_overlay.unwrap());
    assert!(!m.intersects(s), "{m:?} {s:?}");
    // A hidden overlay holds no corner: with the meters hidden the scope may take theirs.
    h.key_press(Key::M);
    h.run_steps(30);
    assert_eq!(out(&h).overlay, None);
    let s = out(&h).scope_overlay.unwrap();
    let to = shell::scope_rect(area, OverlayPos::Corner(Corner::BottomRight), 1);
    let grab = shell::overlay_handle(s).center();
    drag(&mut h, grab, grab + (to.min - s.min));
    h.run_steps(30);
    assert_eq!(
        h.state().shell.view.scope_float.pos,
        OverlayPos::Corner(Corner::BottomRight)
    );
    // When the meters come back to that corner, the scope moves on.
    h.key_press(Key::M);
    h.run_steps(30);
    assert_eq!(
        corners(&h),
        (
            OverlayPos::Corner(Corner::BottomRight),
            OverlayPos::Corner(Corner::BottomLeft)
        )
    );
    let (m, s) = (out(&h).overlay.unwrap(), out(&h).scope_overlay.unwrap());
    assert!(!m.intersects(s), "{m:?} {s:?}");
}

#[test]
fn fullscreen_band_has_a_timeline() {
    let mut h = app(full());
    let band = band(&h);
    let line = out(&h).regions.timeline;
    assert!(band.contains_rect(line), "{line:?} in {band:?}");
    // Between the readout and the controls.
    let readout_end = transport::readout_left(band, false);
    assert!(line.left() > readout_end);
    assert!(line.right() < shell::band_meters_rect(band).left());
    // It draws the timeline: the track and the playhead at the play position.
    let track = timeline::track_rect_with(line, true);
    assert!(track.width() > 0.0);
    let t = &h.state().vm.transport;
    let head_x = timeline::x_at(track, t.position, t.duration);
    let head = rects_with_fill(&h, theme::now().text)
        .into_iter()
        .any(|r| (r.center().x - head_x).abs() < 1.0 && r.top() < track.top());
    assert!(head, "no playhead in the band");
    // IN and OUT show on it.
    let mut vm = full();
    vm.range.in_point = Some(1.0);
    vm.range.out_point = Some(3.0);
    let with_range = app(vm);
    assert!(with_range.query_by_label(labels::RESET_IN).is_some());
    // A press on the track seeks there, as on the windowed timeline.
    let at = pos2(track.left() + track.width() / 4.0, track.center().y);
    take_actions(&mut h);
    press(&mut h, at);
    let actions = take_actions(&mut h);
    assert!(
        actions.iter().any(|a| matches!(a, Action::SeekTo(_))),
        "{actions:?}"
    );
    // Live has no timeline.
    let mut vm = testing::live();
    vm.fullscreen = true;
    let h = app(vm);
    assert_eq!(out(&h).regions.timeline.width(), 0.0);
}

#[test]
fn fullscreen_band_fits_at_1280() {
    const NARROW: [f32; 2] = [1280.0, 720.0];
    let h = app_sized(full(), NARROW);
    let win = window(NARROW);
    let band = band(&h);
    let labels = [
        labels::GO_TO_START,
        labels::STEP_BACK,
        labels::PLAY_BACKWARD,
        labels::STOP,
        labels::PLAY,
        labels::STEP_FORWARD,
        labels::GO_TO_END,
        labels::SPEED,
        labels::LOOP,
        labels::METER_OVERLAY,
        labels::SCOPE_OVERLAY,
        labels::PIN,
        labels::FULLSCREEN,
    ];
    let rects: Vec<(&str, Rect)> = labels
        .iter()
        .map(|l| (*l, h.get_by_label(l).rect()))
        .collect();
    for (l, r) in &rects {
        assert!(band.contains_rect(*r) && win.contains_rect(*r), "{l} {r:?}");
    }
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(!a.1.intersects(b.1), "{} and {}", a.0, b.0);
        }
    }
    // The timeline has a usable track between the readout and the controls.
    let line = out(&h).regions.timeline;
    let track = timeline::track_rect_with(line, true);
    assert!(track.width() >= 300.0, "track {track:?}");
    for (l, r) in &rects {
        assert!(!r.intersects(line), "{l} on the timeline");
    }
    // Every text of the band stays in the window, and the readout does not run into the timeline.
    for (text, r) in common::text_rects(&h) {
        if band.contains(r.center()) {
            assert!(win.contains_rect(r), "{text} {r:?}");
        }
    }
    let readout = common::text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with("01:00:12:05"))
        .unwrap()
        .1;
    assert!(readout.right() < line.left(), "{readout:?} {line:?}");
    // The tick labels on the short track do not run into each other.
    let ticks: Vec<(String, Rect)> = common::text_rects(&h)
        .into_iter()
        .filter(|(_, r)| line.contains(r.center()))
        .collect();
    assert!(!ticks.is_empty());
    for (i, a) in ticks.iter().enumerate() {
        for b in &ticks[i + 1..] {
            assert!(!a.1.intersects(b.1), "{} and {}", a.0, b.0);
        }
    }
}

#[test]
fn pinned_band_moves_the_picture_above_it() {
    let mut h = app(full());
    let win = window(SIZE);
    assert_eq!(
        out(&h).picture_rect,
        win,
        "a band that hides lies over the picture"
    );
    let band = band(&h);
    press(&mut h, shell::pin_rect(band).center());
    h.run_steps(2);
    let o = out(&h);
    assert_eq!(
        o.picture_rect.bottom(),
        band.top(),
        "pinned: the picture ends at the band"
    );
    assert_eq!(o.picture_rect.top(), win.top());
    assert!(o.video_rect.bottom() <= band.top(), "{:?}", o.video_rect);
    // It moves with the menu motion, not in one jump.
    press(&mut h, shell::pin_rect(band).center());
    let mut h2 = harness(full(), SIZE, 0.01);
    h2.run_steps(40);
    h2.state_mut().shell.view.band_pinned = true;
    h2.run_steps(4);
    let mid = out(&h2).picture_rect.bottom();
    assert!(mid < win.bottom() && mid > band.top(), "{mid}");
    h2.run_steps(30);
    assert_eq!(out(&h2).picture_rect.bottom(), band.top());
    h.run_steps(2);
    assert_eq!(
        out(&h).picture_rect,
        win,
        "let go: the picture takes the window again"
    );
}

fn cursor(h: &Harness<App>) -> CursorIcon {
    h.output().platform_output.cursor_icon
}

#[test]
fn pointer_hides_with_the_band() {
    let mut h = app(full());
    h.hover_at(pos2(900.0, 400.0));
    h.run_steps(1);
    assert_ne!(cursor(&h), CursorIcon::None, "it shows after a move");
    h.run_steps(12); // 3 s still
    assert_eq!(cursor(&h), CursorIcon::None, "hidden after 2 s");
    h.hover_at(pos2(910.0, 400.0));
    h.run_steps(1);
    assert_ne!(cursor(&h), CursorIcon::None, "a move shows it again");
    // A pinned band keeps the band, not the pointer.
    let pin = shell::pin_rect(band(&h));
    press(&mut h, pin.center());
    h.hover_at(pos2(900.0, 300.0));
    h.run_steps(12);
    assert_eq!(
        cursor(&h),
        CursorIcon::None,
        "pinned band, still pointer: hidden"
    );
    // Over the band or an overlay the pointer stays.
    h.hover_at(band(&h).center());
    h.run_steps(12);
    assert_ne!(cursor(&h), CursorIcon::None, "over the band");
    let m = out(&h).overlay.unwrap();
    h.hover_at(m.center());
    h.run_steps(12);
    assert_ne!(cursor(&h), CursorIcon::None, "over the meters");
    // Windowed, it never hides.
    let mut w = app(testing::normal_file());
    w.hover_at(pos2(900.0, 400.0));
    w.run_steps(12);
    assert_ne!(cursor(&w), CursorIcon::None);
}

#[test]
fn overlay_grip_dots_center_on_the_whole_overlay() {
    let mut vm = full();
    vm.scopes.overlay = true;
    let mut h = harness(vm, SIZE, 0.01);
    h.run_steps(40);
    for r in [out(&h).overlay.unwrap(), out(&h).scope_overlay.unwrap()] {
        let strip = shell::overlay_handle(r);
        let xs: Vec<f32> = common::shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Circle(c) if c.radius == 1.0 && strip.contains(c.center) => Some(c.center.x),
                _ => None,
            })
            .collect();
        assert_eq!(xs.len(), 12, "{r:?}");
        let mid = (xs.iter().copied().fold(f32::MAX, f32::min)
            + xs.iter().copied().fold(f32::MIN, f32::max))
            / 2.0;
        assert!(
            (mid - r.center().x).abs() < 0.5,
            "{mid} vs {}",
            r.center().x
        );
    }
}

#[test]
fn overlays_resize_from_their_corner() {
    let mut vm = full();
    vm.scopes.overlay = true;
    let mut h = harness(vm, SIZE, 0.01);
    h.run_steps(40);
    let win = window(SIZE);
    let area = shell::overlay_area(win);
    // A pointer never leaves the screen, so every drag here stays in the window.
    let sized = |h: &mut Harness<App>, from: Pos2, by: egui::Vec2| {
        let to = (from + by).clamp(win.min, win.max - vec2(1.0, 1.0));
        drag(h, from, to);
        h.run_steps(30);
    };
    // The meters in the top left grow from their bottom right corner; the top left stays.
    let m = out(&h).overlay.unwrap();
    let grip = shell::overlay_resize_grip(m, area);
    assert_eq!(grip.right_bottom(), m.right_bottom());
    sized(&mut h, grip.center(), vec2(120.0, 90.0));
    let grown = out(&h).overlay.unwrap();
    assert_eq!(grown.min, m.min);
    assert!(
        (grown.size() - (m.size() + vec2(120.0, 90.0))).length() < 1.0,
        "{grown:?}"
    );
    assert_eq!(
        h.state().shell.view.meter_float.pos,
        OverlayPos::Corner(Corner::TopLeft),
        "it keeps its corner"
    );
    // The scope in the top right grows to the left and down: its grip faces the middle, and its
    // top right corner stays.
    let s = out(&h).scope_overlay.unwrap();
    let grip = shell::overlay_resize_grip(s, area);
    assert_eq!(grip.left_bottom(), s.left_bottom());
    sized(&mut h, grip.center(), vec2(-150.0, 100.0));
    let big = out(&h).scope_overlay.unwrap();
    assert_eq!(big.right_top(), s.right_top());
    assert!(
        (big.size() - (s.size() + vec2(150.0, 100.0))).length() < 1.0,
        "{big:?}"
    );
    assert_eq!(
        h.state().shell.view.scope_float.pos,
        OverlayPos::Corner(Corner::TopRight)
    );
    // It shrinks to its minimum and no further.
    let grip = shell::overlay_resize_grip(big, area);
    sized(&mut h, grip.center(), vec2(900.0, -900.0));
    assert_eq!(
        out(&h).scope_overlay.unwrap().size(),
        shell::SCOPE_OVERLAY_MIN
    );
    // A double click on the grip goes back to the default size.
    let grip = shell::overlay_resize_grip(out(&h).scope_overlay.unwrap(), area).center();
    h.hover_at(grip);
    h.step();
    for _ in 0..2 {
        h.drag_at(grip);
        h.step();
        h.drop_at(grip);
        h.step();
    }
    h.run_steps(30);
    assert_eq!(
        out(&h).scope_overlay.unwrap().size(),
        shell::scope_overlay_size(area, 1)
    );

    // In a bottom corner a drag up and toward the middle grows it, and it never goes under the
    // band.
    let mut vm = full();
    vm.scopes.overlay = true;
    let mut h = harness(vm, SIZE, 0.01);
    h.run_steps(40);
    let m = out(&h).overlay.unwrap();
    let to = shell::overlay_rect(area, OverlayPos::Corner(Corner::BottomLeft), channels(&h));
    let grab = shell::overlay_handle(m).center();
    drag(&mut h, grab, grab + (to.min - m.min));
    h.run_steps(30);
    let m = out(&h).overlay.unwrap();
    assert_eq!(m, to);
    let grip = shell::overlay_resize_grip(m, area);
    assert_eq!(grip.right_bottom(), m.right_bottom());
    let sized = |h: &mut Harness<App>, from: Pos2, by: egui::Vec2| {
        drag(
            h,
            from,
            (from + by).clamp(win.min, win.max - vec2(1.0, 1.0)),
        );
        h.run_steps(30);
    };
    sized(&mut h, grip.center(), vec2(80.0, -120.0));
    let grown = out(&h).overlay.unwrap();
    assert_eq!(grown.left_bottom(), m.left_bottom());
    assert!(
        (grown.size() - (m.size() + vec2(80.0, 120.0))).length() < 1.0,
        "{grown:?}"
    );
    assert!(grown.bottom() <= band(&h).top());
    // At its smallest the meters' controls still do not overlap.
    let grip = shell::overlay_resize_grip(grown, area);
    sized(&mut h, grip.center(), vec2(-900.0, 900.0));
    let small = out(&h).overlay.unwrap();
    // The floor is the compact size that follows the channel count.
    let floor = shell::overlay_size(area, channels(&h));
    assert_eq!(small.width(), floor.x);
    // The screen's bottom edge stops the drag before the height floor; the scope above checks it.
    assert!(small.height() >= floor.y);
    let words = [labels::SOLO, labels::MUTE, labels::MONITOR, labels::RESET];
    let mut rects: Vec<(String, Rect)> = common::text_rects(&h)
        .into_iter()
        .filter(|(t, r)| words.contains(&t.as_str()) && small.contains(r.center()))
        .collect();
    assert_eq!(rects.len(), words.len(), "{rects:?}");
    rects.push((
        labels::VOLUME.to_owned(),
        h.get_by_label(labels::VOLUME).rect(),
    ));
    for (i, a) in rects.iter().enumerate() {
        assert!(small.contains_rect(a.1), "{} {:?}", a.0, a.1);
        for b in &rects[i + 1..] {
            assert!(!a.1.intersects(b.1), "{} and {}", a.0, b.0);
        }
    }
}

#[test]
fn fullscreen_band_timeline_has_no_to_end_readout() {
    let h = app(full());
    let line = out(&h).regions.timeline;
    let track = timeline::track_rect_with(line, true);
    // The track runs to the band's inset: no readout at its right end.
    assert_eq!(track.right(), line.right() - theme::SPACE_5);
    let t = &h.state().vm.transport;
    let to_end = timeline::to_end_text(t, t.position);
    let texts = common::texts(&h);
    assert!(!texts.contains(&to_end), "{to_end} in {texts:?}");
    for (text, r) in common::text_rects(&h) {
        assert!(
            !(line.contains(r.center()) && r.left() >= track.right()),
            "{text} right of the track"
        );
    }
}

#[test]
fn windowed_timeline_keeps_the_to_end_readout() {
    let h = app(testing::normal_file());
    let line = out(&h).regions.timeline;
    let track = timeline::track_rect(line);
    assert_eq!(track, timeline::track_rect_with(line, false));
    assert_eq!(
        track.right(),
        line.right() - 2.0 * theme::SPACE_5 - theme::TIMELINE_TO_END_WIDTH
    );
    let t = &h.state().vm.transport;
    let texts = common::texts(&h);
    for want in [
        timeline::to_end_text(t, t.position),
        timeline::runtime_text(t),
    ] {
        assert!(texts.contains(&want), "{want} not in {texts:?}");
    }
}

#[test]
fn cap_let_go_in_fullscreen_leaves_the_timeline_free() {
    let mut h = app(testing::normal_file());
    let track = |h: &Harness<App>| timeline::track_rect(out(h).regions.timeline);
    let t = track(&h);
    let at = |s: f32| pos2(t.left() + t.width() * s / 120.0, t.center().y);
    // Hold the IN cap and move it, then go to fullscreen and let go there.
    let cap = pos2(t.left() + 8.0, t.top() - theme::TIMELINE_CAP_HEIGHT / 2.0);
    h.hover_at(cap);
    h.step();
    h.drag_at(cap);
    h.step();
    h.hover_at(at(30.0));
    h.step();
    h.step();
    assert!(
        take_actions(&mut h)
            .iter()
            .any(|a| matches!(a, Action::SetIn(_))),
        "the cap is held"
    );
    h.state_mut().vm.fullscreen = true;
    h.run_steps(2);
    h.drop_at(at(30.0));
    h.run_steps(2);
    h.state_mut().vm.fullscreen = false;
    h.run_steps(2);
    assert_eq!(track(&h), t);
    take_actions(&mut h);

    press(&mut h, at(60.0));
    let actions = take_actions(&mut h);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::SeekTo(s) if (s - 60.0).abs() < 0.2)),
        "{actions:?}"
    );
}

/// The minimap shows while the picture is zoomed (SPEC 7.1), so the band must not cover it.
#[test]
fn the_band_does_not_cover_the_minimap() {
    use anyplay_ui::panels::picture::{Framing, minimap_view};
    let mut h = app(full());
    let framing = Framing::default().zoom_at(egui::Vec2::splat(0.5), 2.0);
    h.state_mut().shell.view.framing = framing;
    h.hover_at(pos2(900.0, 500.0));
    h.run_steps(3);
    let band = band(&h);
    // The minimap is the filled rect that has the box of the part in view inside it.
    let shapes = common::shapes(&h);
    let map = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if (r.rect.width() - 150.0).abs() < 1.0 => Some(r.rect),
            _ => None,
        })
        .find(|r| !common::strokes_at(&h, minimap_view(&framing, *r)).is_empty())
        .expect("the minimap");
    assert!(!map.intersects(band), "minimap {map:?}, band {band:?}");
}
