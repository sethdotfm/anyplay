//! The layout model of the workspace, with no egui.

use anyplay_scopes::ScopeKind;
use anyplay_ui::model::Tab;
use anyplay_ui::panels::meters;
use anyplay_ui::shell::Regions;
use anyplay_ui::theme;
use anyplay_ui::workspace::*;
use egui::{Pos2, Rect, pos2, vec2};

const SIZES: [[f32; 2]; 5] = [
    [1280.0, 720.0],
    [1440.0, 900.0],
    [1920.0, 1080.0],
    [2560.0, 1440.0],
    [1536.0, 864.0],
];
const VIDEO: Unit = Unit::Tab(Tab::Video);
const SCOPES: Unit = Unit::Tab(Tab::Scopes);

fn window([w, h]: [f32; 2]) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}

fn lay(w: &Workspace, size: [f32; 2]) -> Arranged {
    arrange(window(size), w, None, None)
}

/// Every unit is in exactly one place, and the two that must show are docked alone.
fn check(w: &Workspace) {
    for unit in Unit::ALL {
        let docked = DockSide::ALL
            .iter()
            .flat_map(|s| &w.side(*s).groups)
            .flat_map(|g| &g.units)
            .filter(|u| **u == unit)
            .count();
        let away = w.away.iter().filter(|a| a.unit == unit).count();
        // A scope with no place is in the SCOPES tab.
        let places = docked + away;
        let in_tab = matches!(unit, Unit::Scope(_)) && places == 0;
        assert!(places == 1 || in_tab, "{unit:?} in {w:?}");
        if unit.always_shown() {
            let (s, g, _) = w.find(unit).expect("docked");
            assert_eq!(w.side(s).groups[g].units, [unit]);
            assert!(w.is_visible(unit));
        }
    }
    for s in DockSide::ALL {
        for g in &w.side(s).groups {
            assert!(g.active < g.units.len(), "{w:?}");
        }
    }
}

/// The areas do not overlap and fill the window.
fn check_areas(a: &Arranged, size: [f32; 2]) {
    let r = &a.regions;
    let mut rects = vec![r.top_bar, r.fact_strip, r.transport, r.timeline, r.picture];
    rects.extend(a.groups.iter().map(|g| g.rect));
    for (i, x) in rects.iter().enumerate() {
        assert!(window(size).expand(0.1).contains_rect(*x), "{x:?}");
        for y in &rects[i + 1..] {
            let both = x.intersect(*y);
            assert!(both.width() < 0.1 || both.height() < 0.1, "{x:?} on {y:?}");
        }
    }
    let area: f32 = rects.iter().map(|r| r.area()).sum();
    let all = size[0] * size[1];
    assert!((area - all).abs() < all * 0.001, "{area} of {all}");
}

#[test]
fn default_workspace_gives_the_old_regions() {
    for size in SIZES {
        let w = Workspace::default();
        check(&w);
        let a = lay(&w, size);
        assert!(a.fits, "{size:?}");
        check_areas(&a, size);
        let r = a.regions;
        assert_eq!(r, Regions::of(window(size)));
        // The column at the left of the picture, the bands under both, and the right column.
        assert_eq!(r.alarms.left_top(), r.fact_strip.left_bottom());
        assert_eq!(r.alarms.width(), theme::ALARM_SIDEBAR_WIDTH);
        assert_eq!(r.alarms.right_bottom(), r.picture.left_bottom());
        assert_eq!(r.timeline.bottom(), r.transport.top());
        assert_eq!(r.right.height(), size[1] - 96.0);
        assert_eq!(r.meters.left_bottom(), r.loudness.left_top());
        assert_eq!(r.loudness.height(), theme::LOUDNESS_SECTION_HEIGHT);
        assert_eq!(r.tabs.max, window(size).max);
    }
}

#[test]
fn units_move_between_groups_and_sides() {
    let mut w = Workspace::default();
    // Reorder inside the strip: VIDEO behind COLOR.
    let tabs = |w: &Workspace| w.side(DockSide::Right).groups.last().unwrap().units.clone();
    let into = |at| Target::Into {
        side: DockSide::Right,
        group: 2,
        at,
    };
    assert!(w.move_to(VIDEO, into(4)));
    assert_eq!(
        tabs(&w)[..4],
        [Tab::File, Tab::Audio, Tab::Color, Tab::Video].map(Unit::Tab)
    );
    assert!(w.is_in_front(VIDEO));
    // LOUDNESS joins the strip, and its old group goes.
    assert!(w.move_to(Unit::Loudness, into(0)));
    assert_eq!(w.side(DockSide::Right).groups.len(), 2);
    assert_eq!(tabs(&w)[0], Unit::Loudness);
    // METERS to the left, above the alarms.
    let left = |index| Target::Beside {
        side: DockSide::Left,
        index,
    };
    assert!(w.move_to(Unit::Meters, left(0)));
    assert_eq!(w.find(Unit::Meters), Some((DockSide::Left, 0, 0)));
    assert_eq!(w.find(Unit::Alarms), Some((DockSide::Left, 1, 0)));
    // Below them: its own old group does not count.
    assert!(w.move_to(Unit::Meters, left(2)));
    assert_eq!(w.find(Unit::Meters), Some((DockSide::Left, 1, 0)));
    // The same place again is no change.
    assert!(!w.move_to(Unit::Meters, left(2)));
    check(&w);
}

#[test]
fn every_side_takes_a_unit_and_the_areas_stay_whole() {
    for size in SIZES {
        for unit in Unit::ALL {
            for side in DockSide::ALL {
                let mut w = Workspace::default();
                let ok = w.move_to(unit, Target::Side(side));
                check(&w);
                if unit == Unit::Playback && side.is_column() {
                    assert!(!ok, "a narrow playhead");
                    continue;
                }
                let a = lay(&w, size);
                check_areas(&a, size);
                assert_eq!(w.find(unit).unwrap().0, side);
                if a.fits {
                    for g in &a.groups {
                        for u in &g.units {
                            let (min, r) = (u.min_size(), g.rect);
                            // The right column has the limits it always had.
                            let wide = side == DockSide::Right || r.width() >= min.x - 0.5;
                            assert!(wide, "{u:?} {r:?}");
                            assert!(r.height() >= min.y - 0.5, "{u:?} {r:?} at {size:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_side_can_be_empty_and_the_picture_takes_its_room() {
    let mut w = Workspace::default();
    for u in Unit::ALL {
        let hides = !u.always_shown() && !matches!(u, Unit::Scope(_));
        assert_eq!(w.send_away(u, Place::Hidden), hides, "{u:?}");
    }
    check(&w);
    let size = [1440.0, 900.0];
    let a = lay(&w, size);
    check_areas(&a, size);
    assert_eq!(a.regions.picture.right(), 1440.0);
    assert_eq!(a.regions.timeline.right(), 1440.0);
    assert!(!a.side(DockSide::Right).is_positive());
}

#[test]
fn the_alarms_and_playback_always_show() {
    let mut w = Workspace::default();
    for unit in [Unit::Alarms, Unit::Playback] {
        assert!(!w.send_away(unit, Place::Hidden));
        assert!(!w.move_to(unit, Target::Float));
        assert!(!w.move_to(
            unit,
            Target::Into {
                side: DockSide::Right,
                group: 2,
                at: 0
            }
        ));
    }
    // Nothing joins the alarms either: they would go behind a tab.
    assert!(!w.move_to(
        Unit::Loudness,
        Target::Into {
            side: DockSide::Left,
            group: 0,
            at: 0
        }
    ));
    assert!(w.is_default());
    assert!(w.move_to(Unit::Playback, Target::Side(DockSide::Top)));
    let a = lay(&w, SIZES[1]);
    assert_eq!(a.regions.transport.top(), a.regions.fact_strip.bottom());
    assert_eq!(a.regions.timeline.top(), a.regions.transport.bottom());
    assert_eq!(a.regions.picture.top(), a.regions.timeline.bottom());
    check_areas(&a, SIZES[1]);
}

#[test]
fn a_unit_comes_back_where_it_was() {
    for unit in Unit::ALL.into_iter().filter(|u| !u.always_shown()) {
        for place in [Place::Hidden, Place::Floating(None)] {
            if matches!(unit, Unit::Scope(_)) && place == Place::Hidden {
                continue;
            }
            let mut w = Workspace::default();
            assert!(w.send_away(unit, place));
            check(&w);
            assert_eq!(w.is_visible(unit), place != Place::Hidden);
            assert!(w.dock(unit));
            assert!(w.is_default(), "{unit:?}: {w:?}");
        }
    }
    // All seven tabs leave one after the other and come back in the same order.
    let mut w = Workspace::default();
    for t in Tab::ALL {
        w.send_away(Unit::Tab(t), Place::Hidden);
    }
    assert_eq!(w.side(DockSide::Right).groups.len(), 2);
    for t in Tab::ALL {
        w.dock(Unit::Tab(t));
        check(&w);
    }
    assert!(w.is_default(), "{w:?}");
}

#[test]
fn reveal_finds_a_unit_wherever_it_is() {
    let mut w = Workspace::default();
    assert!(!w.is_visible(SCOPES));
    assert!(!w.reveal(SCOPES), "behind a tab: it does not move");
    assert!(w.is_visible(SCOPES));
    w.send_away(SCOPES, Place::Hidden);
    assert!(!w.is_visible(SCOPES));
    assert!(w.reveal(SCOPES), "hidden: it docks");
    assert!(w.is_in_front(SCOPES));
    w.send_away(SCOPES, Place::Floating(None));
    assert!(!w.reveal(SCOPES));
    assert!(w.is_floating(SCOPES), "its window stays");
    check(&w);
}

#[test]
fn normalize_repairs_any_layout() {
    // Nothing at all is the default layout.
    assert!(Workspace::empty().normalize().is_default());
    // A unit twice, the timeline in a column and in a strip, the alarms hidden, no other unit.
    let mut w = Workspace::empty();
    w.side_mut(DockSide::Left).groups = vec![
        Group::of(&[Unit::Meters, Unit::Playback, Unit::Meters]),
        Group::of(&[]),
    ];
    w.side_mut(DockSide::Top).groups = vec![Group::of(&[Unit::Meters, VIDEO])];
    w.away.push(Away {
        unit: Unit::Alarms,
        place: Place::Hidden,
        home: Home {
            side: DockSide::Left,
            index: 9,
            mates: vec![],
            at: 9,
        },
    });
    let w = w.normalize();
    check(&w);
    assert_eq!(w.find(Unit::Meters), Some((DockSide::Left, 1, 0)));
    assert_eq!(w.find(Unit::Playback).unwrap().0, DockSide::Bottom);
    // The tabs that the file does not name join the one that it does.
    assert_eq!(w.find(SCOPES).unwrap().0, DockSide::Top);
    let again = w.clone().normalize();
    assert_eq!(again, w);
}

/// Many moves in a row, from a fixed seed: no unit is lost and the picture always has an area.
#[test]
fn any_order_of_moves_keeps_every_unit() {
    let mut seed = 7u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let mut w = Workspace::default();
    for _ in 0..4000 {
        let unit = Unit::ALL[next(Unit::ALL.len())];
        let side = DockSide::ALL[next(4)];
        match next(7) {
            0 => drop(w.send_away(unit, Place::Hidden)),
            1 => drop(w.move_to(unit, Target::Float)),
            2 => drop(w.dock(unit)),
            3 => drop(w.reveal(unit)),
            4 => drop(w.move_to(unit, Target::Side(side))),
            5 => {
                let index = next(4);
                w.move_to(unit, Target::Beside { side, index });
            }
            _ => {
                let (group, at) = (next(3), next(5));
                w.move_to(unit, Target::Into { side, group, at });
            }
        }
        check(&w);
        let size = SIZES[next(SIZES.len())];
        let a = lay(&w, size);
        check_areas(&a, size);
        assert!(a.regions.picture.is_positive(), "{w:?}");
        assert_eq!(w.clone().normalize().is_default(), w.is_default());
    }
}

#[test]
fn sizes_stop_at_the_minimum() {
    let size = [1440.0, 900.0];
    let mut w = Workspace::default();
    w.move_to(Unit::Meters, Target::Side(DockSide::Left));
    for asked in [1.0, 500.0, 9999.0, f32::NAN] {
        w.side_mut(DockSide::Left).size = Some(asked);
        w.side_mut(DockSide::Left).groups[0].size = Some(asked);
        let a = lay(&w, size);
        assert!(a.fits, "{asked}");
        check_areas(&a, size);
        assert!(a.side(DockSide::Left).width() >= NARROW_MIN);
        assert!(a.regions.picture.width() >= PICTURE_MIN.x);
        let min = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
        assert!(a.regions.meters.height() >= min - 0.5);
        assert!(a.regions.alarms.height() >= Unit::Alarms.min_size().y - 0.5);
    }
}

#[test]
fn the_pointer_picks_a_target() {
    let size = [1440.0, 900.0];
    let w = Workspace::default();
    let a = lay(&w, size);
    let at = |unit, p| target_at(&w, &a, window(size), unit, p);
    let pic = a.regions.picture;
    let c = pic.center();
    let m = Unit::Meters;
    assert_eq!(at(m, c), Some(Target::Float));
    assert_eq!(at(m, pos2(-20.0, 300.0)), Some(Target::Float));
    let edges = [
        (pos2(pic.left() + 10.0, c.y), DockSide::Left),
        (pos2(c.x, pic.top() + 10.0), DockSide::Top),
        (pos2(pic.right() - 10.0, c.y), DockSide::Right),
        (pos2(c.x, pic.bottom() - 10.0), DockSide::Bottom),
    ];
    for (p, side) in edges {
        assert_eq!(at(m, p), Some(Target::Side(side)));
    }
    let tabs = a.regions.tabs;
    let into = |at| Target::Into {
        side: DockSide::Right,
        group: 2,
        at,
    };
    assert_eq!(at(m, tabs.left_top() + vec2(4.0, 10.0)), Some(into(0)));
    assert_eq!(at(m, tabs.right_top() + vec2(-4.0, 10.0)), Some(into(7)));
    assert_eq!(at(m, tabs.center()), Some(into(7)));
    let beside = |index| Target::Beside {
        side: DockSide::Right,
        index,
    };
    assert_eq!(
        at(m, tabs.center_bottom() - vec2(0.0, 4.0)),
        Some(beside(3))
    );
    // Over itself nothing changes, and the alarms never join a strip.
    assert_eq!(at(m, a.regions.meters.center()), None);
    assert_eq!(at(Unit::Alarms, c), None);
    assert_eq!(
        at(Unit::Alarms, tabs.center() - vec2(0.0, 9.0)),
        Some(beside(2))
    );
    // The timeline has two places.
    assert_eq!(at(Unit::Playback, c + vec2(0.0, 200.0)), None);
    let top = Some(Target::Side(DockSide::Top));
    assert_eq!(at(Unit::Playback, pic.center_top()), top);
}

#[test]
fn a_scope_leaves_the_tab_and_comes_back() {
    let scope = Unit::Scope(ScopeKind::Vectorscope);
    let mut w = Workspace::default();
    // In the tab: no place of its own, and nothing to dock or hide.
    assert_eq!((w.find(scope), w.place(scope)), (None, None));
    assert!(!w.dock(scope));
    assert!(w.send_away(scope, Place::Floating(None)));
    assert!(!w.in_scopes_tab(ScopeKind::Vectorscope));
    assert!(w.dock(scope));
    assert!(w.is_default());
    assert!(w.move_to(scope, Target::Side(DockSide::Left)));
    assert!(w.is_visible(scope));
    assert!(w.move_to(scope, Target::Scopes));
    assert!(w.is_default());
    // Only a scope goes into the tab.
    assert!(!w.allows(Unit::Meters, Target::Scopes));
    // The tab turns a scope off; there is no hidden one.
    assert!(!w.send_away(scope, Place::Hidden));
    assert!(w.is_default());
}
