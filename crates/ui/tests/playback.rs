//! PLAYBACK, the timeline and the transport as one unit: where it sits, what one drag moves, and
//! that nothing it opens leaves the window at the top.

use anyplay_ui::action::Action;
use anyplay_ui::dock::grip_rect;
use anyplay_ui::model::{EventData, EventKind, FaultEvent, ViewModel};
use anyplay_ui::panels::timeline::{self, CapField, Point};
use anyplay_ui::shell::{Output, Regions, Shell};
use anyplay_ui::workspace::{DockSide, PLAYBACK_HEIGHT, Target, Unit, arrange};
use anyplay_ui::{fonts, labels, testing, theme};
use egui::{Event, PointerButton, Pos2, Rect, Shape, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
    actions: Vec<Action>,
}

const SIZE: [f32; 2] = [1440.0, 900.0];
const MIN: [f32; 2] = [1280.0, 720.0];

fn harness_with<'a>(
    vm: ViewModel,
    size: [f32; 2],
    setting: theme::ThemeSetting,
    set: impl FnOnce(&mut Shell),
) -> Harness<'a, App> {
    let mut shell = Shell::default();
    set(&mut shell);
    let mut h = Harness::builder()
        .with_size(size)
        .with_accessibility_check(false)
        .with_context_setup(move |ctx| {
            theme::apply_setting(ctx, setting);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
                app.last = Some(out);
            },
            App {
                shell,
                vm,
                last: None,
                actions: Vec::new(),
            },
        );
    h.run_steps(4);
    h
}

fn harness<'a>(vm: ViewModel, size: [f32; 2], side: DockSide) -> Harness<'a, App> {
    harness_with(vm, size, theme::ThemeSetting::Dark, |shell| {
        dock(shell, side)
    })
}

fn dock(shell: &mut Shell, side: DockSide) {
    if side != DockSide::Bottom {
        assert!(
            shell
                .view
                .workspace
                .move_to(Unit::Playback, Target::Side(side))
        );
    }
}

fn regions(h: &Harness<App>) -> Regions {
    h.state().last.as_ref().unwrap().regions
}

fn window(size: [f32; 2]) -> Rect {
    Rect::from_min_size(Pos2::ZERO, size.into())
}

fn button(h: &mut Harness<App>, pos: Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
}

fn point(h: &mut Harness<App>, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.run_steps(4);
}

fn hold(h: &mut Harness<App>, from: Pos2, to: Pos2) {
    h.event(Event::PointerMoved(from));
    h.step();
    button(h, from, true);
    for i in 1..=4 {
        h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 4.0)));
        h.step();
    }
}

/// Every painted text with its rect.
fn texts(h: &Harness<App>) -> Vec<(String, Rect)> {
    fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        walk(&s.shape, &mut out);
    }
    out
}

/// The texts that were not there in `before`: what a popup painted.
fn appeared(h: &Harness<App>, before: &[(String, Rect)]) -> Vec<(String, Rect)> {
    texts(h)
        .into_iter()
        .filter(|t| !before.contains(t))
        .collect()
}

fn inside(outer: Rect, inner: Rect) -> bool {
    outer.expand(0.5).contains_rect(inner)
}

fn apart(a: Rect, b: Rect) -> bool {
    !a.shrink(0.5).intersects(b.shrink(0.5))
}

#[test]
fn the_default_keeps_the_old_places() {
    let a = arrange(window(SIZE), &Default::default(), None, None);
    let r = a.regions;
    assert_eq!(r.transport.y_range(), egui::Rangef::new(820.0, 900.0));
    assert_eq!(r.timeline.y_range(), egui::Rangef::new(760.0, 820.0));
    assert_eq!(r.picture.bottom(), 760.0);
    assert_eq!(r.playback().height(), PLAYBACK_HEIGHT);
}

#[test]
fn one_grip_drag_moves_the_timeline_and_the_transport() {
    let mut h = harness(testing::normal_file(), SIZE, DockSide::Bottom);
    let bottom = regions(&h);
    for side in [DockSide::Top, DockSide::Bottom] {
        let r = regions(&h);
        let from = grip_rect(Unit::Playback, r.timeline).center();
        let y = if side == DockSide::Top {
            r.fact_strip.bottom() + 10.0
        } else {
            SIZE[1] - 10.0
        };
        let to = Pos2::new(r.picture.center().x, y);
        hold(&mut h, from, to);
        button(&mut h, to, false);
        h.run_steps(3);
        let r = regions(&h);
        assert_eq!(
            h.state()
                .shell
                .view
                .workspace
                .find(Unit::Playback)
                .unwrap()
                .0,
            side
        );
        assert_eq!(r.timeline.width(), r.transport.width());
        assert_eq!(r.picture.size(), bottom.picture.size(), "{side:?}");
        if side == DockSide::Top {
            // Controls at the window edge, the timeline next to the picture.
            assert_eq!(r.transport.top(), r.fact_strip.bottom());
            assert_eq!(r.timeline.top(), r.transport.bottom());
            assert_eq!(r.picture.top(), r.timeline.bottom());
        } else {
            assert_eq!(r.timeline, bottom.timeline);
            assert_eq!(r.transport, bottom.transport);
        }
    }
}

#[test]
fn the_outline_of_a_playback_drag_has_both_rows() {
    for side in [DockSide::Bottom, DockSide::Top] {
        let mut h = harness(testing::normal_file(), SIZE, side);
        let r = regions(&h);
        let from = grip_rect(Unit::Playback, r.timeline).center();
        let y = if side == DockSide::Top {
            SIZE[1] - 20.0
        } else {
            r.fact_strip.bottom() + 20.0
        };
        let to = Pos2::new(600.0, y);
        hold(&mut h, from, to);
        let fill = theme::now().surface_overlay.gamma_multiply(0.82);
        let outline = h
            .output()
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Rect(r) if r.fill == fill => Some(r.rect),
                _ => None,
            })
            .expect("no outline");
        button(&mut h, to, false);
        h.run_steps(3);
        assert_eq!(outline, regions(&h).playback());
        assert_eq!(outline.height(), PLAYBACK_HEIGHT);
    }
}

#[test]
fn the_playback_grip_covers_no_control() {
    for side in [DockSide::Bottom, DockSide::Top] {
        for live in [false, true] {
            let vm = if live {
                testing::live()
            } else {
                testing::normal_file()
            };
            let mut h = harness(vm, MIN, side);
            let r = regions(&h);
            let grip = grip_rect(Unit::Playback, r.timeline);
            assert!(inside(r.timeline, grip));
            if live {
                let device = h.get_by_label(labels::DEVICE).rect();
                assert!(apart(grip, device));
            } else {
                // The track, and the IN cap above it, start at the same x.
                assert!(grip.right() < timeline::track_rect(r.timeline).left());
                let start = h.get_by_label(labels::GO_TO_START).rect();
                assert!(apart(grip, start));
            }
            // A press on the grip is not a seek.
            hold(&mut h, grip.center(), grip.center() + vec2(2.0, 0.0));
            button(&mut h, grip.center(), false);
            h.run_steps(2);
            let seeks = h
                .state()
                .actions
                .iter()
                .any(|a| matches!(a, Action::SeekTo(_) | Action::Scrub(_)));
            assert!(!seeks, "{side:?}");
        }
    }
}

/// The dots show for the whole unit, not only for the row that holds them.
#[test]
fn the_grip_shows_over_the_transport_row() {
    for side in [DockSide::Bottom, DockSide::Top] {
        let mut h = harness(testing::normal_file(), SIZE, side);
        let r = regions(&h);
        let grip = grip_rect(Unit::Playback, r.timeline);
        let dots = |h: &Harness<App>| {
            h.output()
                .shapes
                .iter()
                .filter(
                    |s| matches!(&s.shape, Shape::Circle(c) if grip.expand(2.0).contains(c.center)),
                )
                .count()
        };
        point(&mut h, r.picture.center());
        assert_eq!(dots(&h), 0);
        point(&mut h, r.transport.right_center() - vec2(40.0, 0.0));
        assert_eq!(dots(&h), 12, "{side:?}");
    }
}

#[test]
fn what_the_timeline_opens_at_the_top_stays_over_the_picture() {
    for size in [SIZE, MIN] {
        let mut vm = testing::faulty_file();
        vm.events = vec![FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![2],
                peak_db: Some(-0.04),
                frames: Some(1),
            },
            start: 90.0,
            end: None,
        }];
        let mut h = harness(vm, size, DockSide::Top);
        let r = regions(&h);
        let track = timeline::track_rect(r.timeline);
        let check = |name: &str, new: Vec<(String, Rect)>| {
            assert!(!new.is_empty(), "{name} did not show");
            for (text, rect) in new {
                assert!(inside(window(size), rect), "{name} {text}: {rect:?}");
                assert!(rect.top() >= r.timeline.bottom(), "{name} {text}: {rect:?}");
            }
        };
        let before = texts(&h);
        point(&mut h, Pos2::new(track.left() + 300.0, track.center().y));
        check("hover tag", appeared(&h, &before));

        // The fault box, over the first mark.
        let t = &h.state().vm.transport;
        let at = (h.state().vm.events[0].start / t.duration) as f32;
        let before = texts(&h);
        point(
            &mut h,
            Pos2::new(track.left() + at * track.width() + 0.5, track.center().y),
        );
        check("fault box", appeared(&h, &before));

        point(&mut h, r.picture.center());
        let before = texts(&h);
        let app = h.state_mut();
        let t = &app.vm.transport;
        let field = CapField::new(t, &app.vm.range, t.duration, Point::In);
        app.shell.view.cap_field = Some(field);
        h.run_steps(4);
        let field: Vec<_> = appeared(&h, &before)
            .into_iter()
            // The caps and the reset marks are part of the strip.
            .filter(|(_, rect)| !r.timeline.contains(rect.center()))
            .collect();
        check("cap field", field);
    }
}

#[test]
fn the_speed_dial_and_hint_stay_in_the_window_at_the_top() {
    let mut h = harness(testing::normal_file(), MIN, DockSide::Top);
    let r = regions(&h);
    let speed = h.get_by_label(labels::SPEED).rect();
    let before = texts(&h);
    point(&mut h, speed.center());
    let hint = appeared(&h, &before);
    assert!(
        hint.iter().any(|(t, _)| t == labels::HELP_SPEED),
        "{hint:?}"
    );
    for (text, rect) in hint {
        assert!(inside(window(MIN), rect), "{text}: {rect:?}");
    }
    button(&mut h, speed.center(), true);
    h.run_steps(4);
    let dial = h.get_by_label(labels::SPEED_DIAL).rect();
    assert!(inside(r.transport, dial), "{dial:?}");
}

#[test]
fn the_camera_panel_opens_below_the_input_bar_at_the_top() {
    for side in [DockSide::Top, DockSide::Bottom] {
        let mut h = harness(testing::live(), MIN, side);
        let r = regions(&h);
        h.get_by_label(labels::DEVICE).click();
        h.run_steps(20);
        let id = egui::Id::NULL.with("source_panel");
        let panel = h.ctx.memory(|m| m.area_rect(id)).expect("no camera panel");
        assert!(inside(window(MIN), panel), "{side:?} {panel:?}");
        if side == DockSide::Top {
            assert!(panel.top() >= r.timeline.bottom(), "{panel:?}");
        } else {
            assert!(panel.bottom() <= r.timeline.top(), "{panel:?}");
        }
    }
}

/// A saved place at the top must not turn the popups of the fullscreen band downward.
#[test]
fn fullscreen_popups_still_open_upward() {
    let mut vm = testing::normal_file();
    vm.fullscreen = true;
    let mut h = harness(vm, SIZE, DockSide::Top);
    let r = regions(&h);
    let before = texts(&h);
    let track = timeline::track_rect_with(r.timeline, true);
    point(&mut h, track.center());
    let tag = appeared(&h, &before);
    assert!(!tag.is_empty());
    for (text, rect) in tag {
        assert!(rect.bottom() <= r.timeline.top() + 0.5, "{text}: {rect:?}");
    }
}

/// The reset X of a range near the start of the file looks for room in the grip's margin.
#[test]
fn the_grip_covers_no_reset_x() {
    for side in [DockSide::Bottom, DockSide::Top] {
        let mut h = harness(testing::normal_file(), MIN, side);
        let r = regions(&h);
        let grip = grip_rect(Unit::Playback, r.timeline);
        let track = timeline::track_rect(r.timeline);
        let second = h.state().vm.transport.duration / f64::from(track.width());
        for px in (0..48).step_by(2) {
            let range = &mut h.state_mut().vm.range;
            range.in_point = Some(f64::from(px) * second);
            range.out_point = Some(f64::from(px + 6) * second);
            h.run_steps(2);
            for label in [labels::RESET_IN, labels::RESET_OUT] {
                let x = h.get_by_label(label).rect();
                assert!(apart(grip, x), "{side:?} {px} {label}: {x:?}");
            }
            h.state_mut().actions.clear();
            h.get_by_label(labels::RESET_IN).click();
            h.run_steps(2);
            assert!(h.state().actions.contains(&Action::ClearIn), "{px}");
        }
    }
}

#[test]
fn a_still_and_the_empty_state_keep_the_unit_at_the_top() {
    let file = regions(&harness(testing::normal_file(), MIN, DockSide::Top));
    let mut still = testing::normal_file();
    still.transport.still = true;
    still.transport.duration = 0.0;
    for vm in [testing::empty(), still] {
        let mut h = harness(vm, MIN, DockSide::Top);
        let r = regions(&h);
        assert_eq!((r.timeline, r.transport), (file.timeline, file.transport));
        let play = h
            .get_all_by_label(labels::PLAY)
            .find(|n| inside(r.transport, n.rect()))
            .expect("no PLAY");
        assert!(play.accesskit_node().is_disabled());
        let from = grip_rect(Unit::Playback, r.timeline).center();
        let to = Pos2::new(r.picture.center().x, MIN[1] - 10.0);
        hold(&mut h, from, to);
        button(&mut h, to, false);
        h.run_steps(3);
        assert_eq!(regions(&h).transport.bottom(), MIN[1]);
    }
}

/// The minimum window, both themes, the widest right column and a panel on each side.
#[test]
fn the_minimum_window_keeps_the_transport_on_one_row() {
    let row = [
        labels::GO_TO_START,
        labels::STEP_BACK,
        labels::PLAY_BACKWARD,
        labels::STOP,
        labels::PLAY,
        labels::STEP_FORWARD,
        labels::GO_TO_END,
        labels::SPEED,
    ];
    let sides = [
        (Unit::Meters, DockSide::Left),
        (Unit::Loudness, DockSide::Top),
        (Unit::Tab(anyplay_ui::model::Tab::File), DockSide::Bottom),
    ];
    for setting in [theme::ThemeSetting::Dark, theme::ThemeSetting::Light] {
        for side in [DockSide::Top, DockSide::Bottom] {
            for (all, wide) in [(false, false), (false, true), (true, false), (true, true)] {
                let mut vm = testing::normal_file();
                vm.transport.playing = false;
                // At the minimum width the column is already at its limit.
                let size = if wide { [1920.0, MIN[1]] } else { MIN };
                let h = harness_with(vm, size, setting, |shell| {
                    dock(shell, side);
                    if all {
                        for (unit, to) in sides {
                            assert!(shell.view.workspace.move_to(unit, Target::Side(to)));
                        }
                    }
                    if wide {
                        shell.view.right_width = Some(4000.0);
                    }
                });
                let case = format!("{setting:?} {side:?} all {all} wide {wide}");
                let r = regions(&h);
                assert!(
                    r.transport.width() >= theme::LEFT_COLUMN_MIN_WIDTH,
                    "{case}"
                );
                let mut buttons = Vec::new();
                for name in row {
                    let found = h
                        .get_all_by_label(name)
                        .map(|n| n.rect())
                        .find(|b| inside(r.transport, *b));
                    buttons.push(found.unwrap_or_else(|| panic!("{case}: no {name}")));
                }
                for pair in buttons.windows(2) {
                    assert!(apart(pair[0], pair[1]), "{case}: {pair:?}");
                    assert_eq!(pair[0].center().y, pair[1].center().y, "{case}");
                }
                let timecode = texts(&h)
                    .into_iter()
                    .find(|(t, rect)| {
                        t == &h.state().vm.transport.timecode && r.transport.contains(rect.center())
                    })
                    .unwrap_or_else(|| panic!("{case}: no timecode"));
                assert!(inside(r.transport, timecode.1), "{case}");

                let a = arrange(
                    window(size),
                    &h.state().shell.view.workspace,
                    h.state().shell.view.right_width,
                    None,
                );
                let mut areas: Vec<Rect> = a.groups.iter().map(|g| g.rect).collect();
                areas.extend([r.top_bar, r.fact_strip, r.picture, r.transport, r.timeline]);
                for (i, one) in areas.iter().enumerate() {
                    assert!(inside(window(size), *one), "{case}: {one:?}");
                    for other in &areas[i + 1..] {
                        assert!(apart(*one, *other), "{case}: {one:?} {other:?}");
                    }
                }
            }
        }
    }
}
