//! The workspace in the shell: the drags, the grips, the windows and the SETTINGS section.

use anyplay_scopes::ScopeKind;
use anyplay_ui::action::Action;
use anyplay_ui::dock::{Drag, grip_rect};
use anyplay_ui::model::{Tab, ViewModel};
use anyplay_ui::panels::tabs;
use anyplay_ui::shell::{Output, Shell, scopes_wanted};
use anyplay_ui::workspace::{DockSide, Place, Target, Unit, Workspace};
use anyplay_ui::{fonts, labels, testing, theme};
use egui::{CursorIcon, Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
    actions: Vec<Action>,
}

const SIZE: [f32; 2] = [1440.0, 900.0];
const SCOPES: Unit = Unit::Tab(Tab::Scopes);
const AUDIO: Unit = Unit::Tab(Tab::Audio);

fn harness<'a>(vm: ViewModel) -> Harness<'a, App> {
    let mut h = Harness::builder()
        .with_size(SIZE)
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
        );
    h.run_steps(2);
    h
}

fn regions(h: &Harness<App>) -> anyplay_ui::shell::Regions {
    h.state().last.as_ref().unwrap().regions
}

fn workspace<'a>(h: &'a Harness<App>) -> &'a Workspace {
    &h.state().shell.view.workspace
}

fn button(h: &mut Harness<App>, pos: Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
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

fn drag(h: &mut Harness<App>, from: Pos2, to: Pos2) {
    hold(h, from, to);
    button(h, to, false);
    h.run_steps(2);
}

fn grip(h: &Harness<App>, unit: Unit, rect: Rect) -> Pos2 {
    let at = grip_rect(unit, rect);
    let name = labels::move_unit(unit.label());
    assert_eq!(h.get_by_label(&name).rect(), at, "{unit:?}");
    at.center()
}

/// The cell of a tab. A name can also be a label in a panel, so the strip says which one.
fn tab_cell(h: &Harness<App>, tab: Tab) -> Pos2 {
    let bar = tabs::bar(regions(h).tabs).expand(1.0);
    h.get_all_by_label(tab.label())
        .map(|n| n.rect())
        .find(|r| bar.contains_rect(*r))
        .unwrap_or_else(|| panic!("{tab:?} has no cell"))
        .center()
}

fn changed(h: &mut Harness<App>) -> bool {
    let a = std::mem::take(&mut h.state_mut().actions);
    a.contains(&Action::WorkspaceChanged)
}

#[test]
fn a_press_on_a_tab_moves_nothing() {
    let mut h = harness(testing::normal_file());
    let p = tab_cell(&h, Tab::Color);
    drag(&mut h, p, p);
    assert!(workspace(&h).is_default());
    assert!(!changed(&mut h));
    assert_eq!(h.state().shell.view.tab, Tab::Color);
    assert!(workspace(&h).is_visible(Unit::Tab(Tab::Color)));
}

#[test]
fn a_tab_drag_reorders_the_strip() {
    let mut h = harness(testing::normal_file());
    let (from, to) = (tab_cell(&h, Tab::File), regions(&h).tabs);
    drag(&mut h, from, to.right_top() + vec2(-6.0, 12.0));
    let (_, _, at) = workspace(&h).find(Unit::Tab(Tab::File)).unwrap();
    assert_eq!(at, 6);
    assert!(changed(&mut h));
    // The strip shows the new order.
    assert!(tab_cell(&h, Tab::File).x > tab_cell(&h, Tab::Captions).x);
}

#[test]
fn a_grip_drag_groups_a_unit_with_the_tabs() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    let from = grip(&h, Unit::Loudness, r.loudness);
    drag(&mut h, from, r.tabs.center());
    let w = workspace(&h);
    assert_eq!(w.find(Unit::Loudness), Some((DockSide::Right, 1, 7)));
    assert!(w.is_in_front(Unit::Loudness));
    // A press on a tab puts the tab in front again.
    let p = tab_cell(&h, Tab::Video);
    drag(&mut h, p, p);
    assert!(!workspace(&h).is_visible(Unit::Loudness));
}

#[test]
fn a_grip_drag_docks_on_each_side() {
    for vm in [
        testing::normal_file(),
        testing::faulty_file(),
        testing::empty(),
    ] {
        for side in [DockSide::Left, DockSide::Top, DockSide::Bottom] {
            let mut h = harness(vm.clone());
            let r = regions(&h);
            let from = grip(&h, Unit::Meters, r.meters);
            let to = match side {
                DockSide::Left => r.picture.left_center() + vec2(20.0, 0.0),
                DockSide::Top => r.picture.center_top() + vec2(0.0, 20.0),
                _ => r.picture.center_bottom() - vec2(0.0, 20.0),
            };
            drag(&mut h, from, to);
            assert!(changed(&mut h), "{side:?}");
            assert_eq!(workspace(&h).find(Unit::Meters).unwrap().0, side);
            let now = regions(&h);
            assert_ne!(now.meters, r.meters);
            assert!(!now.meters.intersect(now.picture).is_positive());
            // And back to the right, over the tabs.
            let from = grip(&h, Unit::Meters, now.meters);
            drag(&mut h, from, now.loudness.center_top() + vec2(0.0, 6.0));
            assert!(workspace(&h).is_default(), "{:?}", workspace(&h));
            assert_eq!(regions(&h), r);
        }
    }
}

#[test]
fn a_tab_docks_beside_the_picture_also_with_no_file() {
    for vm in [testing::normal_file(), testing::empty()] {
        let mut h = harness(vm);
        let r = regions(&h);
        let bar = tabs::bar(r.tabs);
        // The last cell is CAPTIONS.
        let from = bar.right_center() - vec2(20.0, 0.0);
        drag(&mut h, from, r.picture.left_center() + vec2(20.0, 0.0));
        let found = workspace(&h).find(Unit::Tab(Tab::Captions));
        assert_eq!(found, Some((DockSide::Left, 1, 0)));
        // The tab that was in front before the press is in front again.
        assert!(workspace(&h).is_in_front(Unit::Tab(Tab::File)));
    }
}

#[test]
fn escape_stops_a_drag() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    let from = grip(&h, Unit::Meters, r.meters);
    let to = r.picture.left_center() + vec2(20.0, 0.0);
    hold(&mut h, from, to);
    assert_eq!(
        h.state().shell.view.dock_drag,
        Some(Drag::new(Unit::Meters, to))
    );
    h.key_press(Key::Escape);
    h.step();
    assert_eq!(h.state().shell.view.dock_drag, None);
    button(&mut h, to, false);
    h.run_steps(2);
    assert!(workspace(&h).is_default());
    assert!(!changed(&mut h));
}

#[test]
fn a_drag_with_no_room_does_nothing() {
    let mut h = harness(testing::normal_file());
    h.set_size(vec2(1280.0, 720.0));
    h.run_steps(2);
    let r = regions(&h);
    // Meters and their tabs over the picture do not fit in 720 px.
    let w = &mut h.state_mut().shell.view.workspace;
    w.move_to(AUDIO, Target::Side(DockSide::Bottom));
    h.run_steps(2);
    let before = workspace(&h).clone();
    let from = grip(&h, Unit::Meters, regions(&h).meters);
    hold(&mut h, from, r.picture.center_top() + vec2(0.0, 4.0));
    let texts = painted(&h);
    assert!(texts.contains(&labels::NO_ROOM.to_owned()), "{texts:?}");
    // Around the picture, which is under the pointer, and grey.
    let (shown, color) = outline(&h);
    assert_eq!(color, theme::now().text_muted);
    assert_eq!(shown, regions(&h).picture);
    button(&mut h, r.picture.center_top() + vec2(0.0, 4.0), false);
    h.run_steps(2);
    assert_eq!(*workspace(&h), before);
}

/// The outline that shows during a drag, and its color.
fn outline(h: &Harness<App>) -> (Rect, egui::Color32) {
    let fill = theme::now().surface_overlay.gamma_multiply(0.82);
    let found = h.output().shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == fill && r.stroke.width == theme::STROKE_THICK => {
            Some((r.rect, r.stroke.color))
        }
        _ => None,
    });
    found.expect("no outline")
}

#[test]
fn the_outline_of_a_drag_is_where_the_unit_goes() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    for to in [
        r.picture.left_center() + vec2(20.0, 0.0),
        r.picture.center_bottom() - vec2(0.0, 20.0),
    ] {
        let mut h = harness(testing::normal_file());
        let from = grip(&h, Unit::Meters, r.meters);
        hold(&mut h, from, to);
        let (shown, color) = outline(&h);
        assert_eq!(color, theme::now().accent);
        button(&mut h, to, false);
        h.run_steps(2);
        assert_eq!(shown, regions(&h).meters);
    }
    // A window of its own: under the pointer, with FLOAT, and small enough to see behind it.
    let from = grip(&h, Unit::Meters, r.meters);
    let to = r.picture.center();
    hold(&mut h, from, to);
    let (shown, color) = outline(&h);
    assert_eq!(color, theme::now().accent);
    assert!(shown.contains(to), "{shown:?}");
    assert_eq!(shown.size(), r.meters.size().min(vec2(360.0, 240.0)));
    assert!(painted(&h).contains(&labels::FLOAT.to_owned()));
}

fn painted(h: &Harness<App>) -> Vec<String> {
    fn walk(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        walk(&s.shape, &mut out);
    }
    out
}

#[test]
fn a_drop_on_the_picture_floats_the_unit() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    let from = grip(&h, Unit::Meters, r.meters);
    drag(&mut h, from, r.picture.center());
    assert!(workspace(&h).is_floating(Unit::Meters));
    assert!(changed(&mut h));
    // The test backend has one window, so the unit is an egui window here. It still draws.
    assert!(painted(&h).contains(&labels::VOLUME.to_owned()));
    assert!(!regions(&h).meters.is_positive());
    // Back to its place.
    h.state_mut().shell.view.workspace.dock(Unit::Meters);
    h.run_steps(2);
    assert_eq!(regions(&h), r);
}

/// The new window starts as large as the unit was, with its grip under the pointer.
#[test]
fn a_floating_window_starts_with_the_size_of_the_unit() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    // The place of the main window on the desktop, which the test backend does not give.
    let origin = egui::pos2(100.0, 50.0);
    let main = Rect::from_min_size(origin, h.ctx.content_rect().size());
    let root = h.input_mut().viewports.entry(egui::ViewportId::ROOT);
    root.or_default().inner_rect = Some(main);
    let from = grip(&h, Unit::Meters, r.meters);
    let to = r.picture.center();
    drag(&mut h, from, to);
    let Some(Place::Floating(Some(window))) = workspace(&h).place(Unit::Meters) else {
        panic!("no window with a place");
    };
    assert_eq!(window.size(), r.meters.size().min(egui::vec2(900.0, 700.0)));
    assert!(window.contains(origin + to.to_vec2()), "{window:?}");
}

#[test]
fn a_show_tab_finds_the_unit_wherever_it_is() {
    for place in [None, Some(Place::Hidden), Some(Place::Floating(None))] {
        let mut h = harness(testing::normal_file());
        if let Some(p) = place {
            h.state_mut().shell.view.workspace.send_away(AUDIO, p);
        }
        h.run_steps(2);
        // What a press on an alarm does.
        h.state_mut().shell.view.tab = Tab::Audio;
        h.run_steps(2);
        assert!(workspace(&h).is_visible(AUDIO), "{place:?}");
        let floats = matches!(place, Some(Place::Floating(_)));
        assert_eq!(workspace(&h).is_floating(AUDIO), floats);
        assert_eq!(changed(&mut h), place == Some(Place::Hidden));
    }
    // Docked at the other side of the picture.
    let mut h = harness(testing::normal_file());
    let w = &mut h.state_mut().shell.view.workspace;
    w.move_to(AUDIO, Target::Side(DockSide::Left));
    let to = Target::Into {
        side: DockSide::Left,
        group: 1,
        at: 0,
    };
    w.move_to(SCOPES, to);
    h.run_steps(2);
    assert!(!workspace(&h).is_visible(AUDIO));
    h.state_mut().shell.view.tab = Tab::Audio;
    h.run_steps(2);
    assert!(workspace(&h).is_in_front(AUDIO));
    // The strip at the right keeps its own tab.
    assert!(workspace(&h).is_visible(Unit::Tab(Tab::File)));
}

/// AUDIO is the chosen tab before the press, so only the press itself can bring it back.
#[test]
fn a_fact_press_finds_its_unit_wherever_it_is() {
    for place in [Some(Place::Hidden), Some(Place::Floating(None)), None] {
        let mut h = harness(testing::normal_file());
        h.state_mut().shell.view.tab = Tab::Audio;
        h.run_steps(2);
        let w = &mut h.state_mut().shell.view.workspace;
        match place {
            Some(p) => assert!(w.send_away(AUDIO, p)),
            None => assert!(w.move_to(AUDIO, Target::Side(DockSide::Left))),
        }
        h.run_steps(2);
        changed(&mut h);
        let strip = regions(&h).fact_strip;
        let cell = h
            .get_all_by_label(labels::TAB_AUDIO)
            .map(|n| n.rect())
            .find(|r| strip.contains_rect(*r))
            .expect("the AUDIO fact");
        drag(&mut h, cell.center(), cell.center());
        assert!(h.state().actions.contains(&Action::ShowTab(Tab::Audio)));
        assert!(workspace(&h).is_visible(AUDIO), "{place:?}");
        assert_eq!(changed(&mut h), place == Some(Place::Hidden));
    }
}

#[test]
fn scopes_are_read_only_while_one_shows() {
    let mut vm = testing::normal_file();
    let mut shell = Shell::default();
    assert!(!scopes_wanted(&vm, &shell.view));
    let view = &mut shell.view;
    view.workspace.move_to(SCOPES, Target::Side(DockSide::Left));
    assert!(scopes_wanted(&vm, view), "docked beside the picture");
    vm.fullscreen = true;
    assert!(!scopes_wanted(&vm, view), "fullscreen has no docked unit");
    view.workspace.send_away(SCOPES, Place::Floating(None));
    assert!(scopes_wanted(&vm, view), "its window stays");
    vm.fullscreen = false;
    assert!(scopes_wanted(&vm, view));
    view.workspace.send_away(SCOPES, Place::Hidden);
    assert!(!scopes_wanted(&vm, view));
}

#[test]
fn settings_hide_float_and_restore() {
    let mut h = harness(testing::normal_file());
    h.set_size(vec2(1440.0, 2200.0));
    h.state_mut().shell.view.settings_open = true;
    h.run_steps(3);
    let press = |h: &mut Harness<App>, name: &str, nth: usize| {
        let at = h.get_all_by_label(name).nth(nth).unwrap().rect().center();
        drag(h, at, at);
    };
    // The rows are METERS, LOUDNESS and the seven tabs. The alarms and the timeline have none.
    assert_eq!(h.get_all_by_label(labels::FLOAT).count(), 9);
    press(&mut h, labels::HIDE, 0);
    assert_eq!(workspace(&h).place(Unit::Meters), Some(Place::Hidden));
    assert!(changed(&mut h));
    press(&mut h, labels::FLOAT, 1);
    assert!(workspace(&h).is_floating(Unit::Loudness));
    press(&mut h, labels::DOCK, 0);
    assert!(workspace(&h).is_visible(Unit::Meters));
    h.state_mut().shell.view.right_width = Some(600.0);
    h.state_mut().shell.view.meter_height = Some(400.0);
    changed(&mut h);
    h.run_steps(1);
    press(&mut h, labels::RESTORE_DEFAULTS, 0);
    assert!(workspace(&h).is_default());
    let view = &h.state().shell.view;
    assert_eq!((view.right_width, view.meter_height), (None, None));
    let actions = &h.state().actions;
    assert!(actions.contains(&Action::WorkspaceChanged));
    assert!(actions.contains(&Action::SetMeterHeight(None)));
    assert!(actions.contains(&Action::SetRightWidth(theme::RIGHT_COLUMN_WIDTH)));
}

#[test]
fn a_side_edge_resizes_and_resets() {
    let mut h = harness(testing::normal_file());
    let w = &mut h.state_mut().shell.view.workspace;
    w.move_to(AUDIO, Target::Side(DockSide::Left));
    h.run_steps(2);
    let edge = regions(&h).picture.left_center();
    drag(&mut h, edge, edge + vec2(60.0, 0.0));
    assert!(changed(&mut h));
    let wide = regions(&h).picture.left();
    assert!((wide - edge.x - 60.0).abs() < 1.0, "{wide}");
    assert_eq!(workspace(&h).side(DockSide::Left).size, Some(wide));
}

#[test]
fn fullscreen_hides_its_meters_while_they_float() {
    let mut vm = testing::normal_file();
    vm.fullscreen = true;
    let mut h = harness(vm);
    let overlay = |h: &Harness<App>| h.state().last.as_ref().unwrap().overlay;
    h.run_steps(3);
    assert!(overlay(&h).is_some());
    for (place, shown) in [(Place::Floating(None), false), (Place::Hidden, true)] {
        let w = &mut h.state_mut().shell.view.workspace;
        w.send_away(Unit::Meters, place);
        h.run_steps(8);
        assert_eq!(overlay(&h).is_some(), shown, "{place:?}");
    }
}

fn cursor(h: &Harness<App>) -> CursorIcon {
    h.output().platform_output.cursor_icon
}

/// The closed hand shows only during a drag inside the window, and the unit gets its window one
/// frame after the release: the main window can still set its cursor then.
#[test]
fn the_cursor_comes_back_before_a_window_opens() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    let from = grip(&h, Unit::Meters, r.meters);
    let to = r.picture.center();
    hold(&mut h, from, to);
    assert_eq!(cursor(&h), CursorIcon::Grabbing);
    button(&mut h, to, false);
    assert_eq!(cursor(&h), CursorIcon::Default);
    assert!(!workspace(&h).is_floating(Unit::Meters));
    h.step();
    assert!(workspace(&h).is_floating(Unit::Meters));
    assert_eq!(cursor(&h), CursorIcon::Default);

    // A tab, the same way. The test backend draws the window of METERS over the picture.
    h.state_mut().shell.view.workspace.dock(Unit::Meters);
    h.run_steps(2);
    let p = tab_cell(&h, Tab::Color);
    hold(&mut h, p, to);
    assert_eq!(cursor(&h), CursorIcon::Grabbing);
    button(&mut h, to, false);
    assert_eq!(cursor(&h), CursorIcon::Default);
}

#[test]
fn the_cursor_is_an_arrow_outside_the_window_and_after_escape() {
    let mut h = harness(testing::normal_file());
    let r = regions(&h);
    let from = grip(&h, Unit::Meters, r.meters);
    let outside = egui::pos2(SIZE[0] + 100.0, 200.0);
    hold(&mut h, from, outside);
    assert_eq!(cursor(&h), CursorIcon::Default);
    button(&mut h, outside, false);
    assert_eq!(cursor(&h), CursorIcon::Default);
    h.run_steps(2);
    assert!(workspace(&h).is_floating(Unit::Meters));
    h.state_mut().shell.view.workspace.dock(Unit::Meters);
    h.run_steps(2);

    let from = grip(&h, Unit::Loudness, regions(&h).loudness);
    let to = r.picture.center();
    hold(&mut h, from, to);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().shell.view.dock_drag, None);
    assert_ne!(cursor(&h), CursorIcon::Grabbing);
    button(&mut h, to, false);
    h.run_steps(2);
    // The picture has its own hand under the pointer.
    assert!(!matches!(
        cursor(&h),
        CursorIcon::Grab | CursorIcon::Grabbing
    ));
    assert!(!workspace(&h).is_floating(Unit::Loudness));
}

fn scopes_harness<'a>() -> Harness<'a, App> {
    let mut vm = testing::normal_file();
    vm.scopes.kinds = ScopeKind::ALL.to_vec();
    let mut h = harness(vm);
    h.state_mut().shell.view.tab = Tab::Scopes;
    h.run_steps(2);
    h
}

/// The grip of a scope, which is in the tab or in a place of its own.
fn scope_grip(h: &Harness<App>, kind: ScopeKind) -> Pos2 {
    let name = labels::move_unit(Unit::Scope(kind).label());
    h.get_by_label(&name).rect().center()
}

fn kinds<'a>(h: &'a Harness<App>) -> &'a [ScopeKind] {
    &h.state().last.as_ref().unwrap().scope_kinds
}

#[test]
fn each_scope_drags_out_of_the_tab_and_back() {
    let mut h = scopes_harness();
    for kind in ScopeKind::ALL {
        // One at a time: four do not all fit in the tab without a scroll.
        h.state_mut().vm.scopes.kinds = vec![kind];
        h.run_steps(2);
        let unit = Unit::Scope(kind);
        let r = regions(&h);
        let from = scope_grip(&h, kind);
        drag(&mut h, from, r.picture.left_center() + vec2(20.0, 0.0));
        assert_eq!(
            workspace(&h).find(unit).unwrap().0,
            DockSide::Left,
            "{kind:?}"
        );
        assert_eq!(kinds(&h), [kind], "once, in the column");
        // Back onto the body of the tab.
        let from = scope_grip(&h, kind);
        let body = tabs::body(regions(&h).tabs).center();
        drag(&mut h, from, body);
        assert!(workspace(&h).in_scopes_tab(kind), "{kind:?}");
        assert!(workspace(&h).is_default(), "{kind:?}");
    }
    h.state_mut().vm.scopes.kinds = vec![ScopeKind::Vectorscope];
    h.run_steps(2);
    let from = scope_grip(&h, ScopeKind::Vectorscope);
    let middle = regions(&h).picture.center();
    drag(&mut h, from, middle);
    assert!(workspace(&h).is_floating(Unit::Scope(ScopeKind::Vectorscope)));
    assert!(changed(&mut h));
}

/// Only what is on screen is binned, and each scope once.
#[test]
fn only_the_scopes_on_screen_are_binned() {
    use ScopeKind::{Histogram, Parade, Vectorscope, Waveform};
    let mut h = scopes_harness();
    h.state_mut().vm.scopes.kinds = vec![Waveform, Parade];
    let w = &mut h.state_mut().shell.view.workspace;
    // Out of the tab, also while it is off there.
    assert!(w.move_to(Unit::Scope(Histogram), Target::Side(DockSide::Left)));
    h.run_steps(2);
    assert_eq!(kinds(&h), [Waveform, Parade, Histogram]);
    // The tab is behind: only the scope of its own place is left.
    h.state_mut().shell.view.tab = Tab::Audio;
    h.run_steps(2);
    assert_eq!(kinds(&h), [Histogram]);
    let w = &mut h.state_mut().shell.view.workspace;
    assert!(w.send_away(Unit::Scope(Vectorscope), Place::Floating(None)));
    h.run_steps(2);
    assert_eq!(kinds(&h), [Vectorscope, Histogram]);
    // Fullscreen keeps the window only, and the overlay shows the scopes that are on.
    h.state_mut().vm.fullscreen = true;
    h.run_steps(2);
    assert_eq!(kinds(&h), [Vectorscope]);
    h.state_mut().vm.scopes.overlay = true;
    h.run_steps(2);
    assert_eq!(kinds(&h), [Waveform, Parade, Vectorscope]);
}

#[test]
fn the_name_of_a_scope_that_is_out_brings_it_back() {
    let mut h = scopes_harness();
    h.state_mut().vm.scopes.kinds = vec![ScopeKind::Waveform];
    let unit = Unit::Scope(ScopeKind::Parade);
    let w = &mut h.state_mut().shell.view.workspace;
    assert!(w.move_to(unit, Target::Side(DockSide::Left)));
    h.run_steps(2);
    changed(&mut h);
    let tabs = regions(&h).tabs;
    let button = h
        .get_all_by_label(labels::PARADE)
        .map(|n| n.rect())
        .find(|r| tabs.contains_rect(*r))
        .expect("the PARADE button")
        .center();
    drag(&mut h, button, button);
    assert!(workspace(&h).in_scopes_tab(ScopeKind::Parade));
    let asked = Action::ToggleScopeKind(ScopeKind::Parade);
    assert!(h.state().actions.contains(&asked), "it shows there again");
    assert!(changed(&mut h));
}

#[test]
fn settings_has_a_row_only_for_a_scope_that_is_out() {
    let mut h = scopes_harness();
    h.set_size(vec2(1440.0, 2400.0));
    h.state_mut().shell.view.settings_open = true;
    h.run_steps(3);
    // One FLOAT for each row of a unit.
    let rows = |h: &Harness<App>| h.get_all_by_label(labels::FLOAT).count();
    assert_eq!(rows(&h), 9);
    let unit = Unit::Scope(ScopeKind::Histogram);
    let w = &mut h.state_mut().shell.view.workspace;
    assert!(w.move_to(unit, Target::Side(DockSide::Left)));
    h.run_steps(2);
    assert_eq!(rows(&h), 10);
    // Its row is under SCOPES. DOCK puts it back in the tab.
    let dock = h
        .get_all_by_label(labels::DOCK)
        .nth(8)
        .unwrap()
        .rect()
        .center();
    drag(&mut h, dock, dock);
    assert!(workspace(&h).in_scopes_tab(ScopeKind::Histogram));
    assert_eq!(rows(&h), 9);
}

#[test]
fn a_scope_docks_after_the_scopes_group() {
    let mut h = scopes_harness();
    h.state_mut().vm.scopes.kinds = vec![ScopeKind::Waveform];
    h.run_steps(2);
    let from = scope_grip(&h, ScopeKind::Waveform);
    let tabs = regions(&h).tabs;
    drag(
        &mut h,
        from,
        egui::pos2(tabs.center().x, tabs.bottom() - 8.0),
    );
    let w = workspace(&h);
    let (side, at, _) = w.find(Unit::Scope(ScopeKind::Waveform)).expect("out");
    assert_eq!((side, at), (DockSide::Right, w.find(SCOPES).unwrap().1 + 1));
}

#[test]
fn restore_defaults_shows_a_scope_that_was_out_and_off() {
    let mut h = scopes_harness();
    h.set_size(vec2(1440.0, 2400.0));
    h.state_mut().vm.scopes.kinds = vec![ScopeKind::Waveform];
    let unit = Unit::Scope(ScopeKind::Parade);
    let w = &mut h.state_mut().shell.view.workspace;
    assert!(w.move_to(unit, Target::Side(DockSide::Left)));
    h.state_mut().shell.view.settings_open = true;
    h.run_steps(3);
    let at = h.get_by_label(labels::RESTORE_DEFAULTS).rect().center();
    drag(&mut h, at, at);
    assert!(workspace(&h).is_default());
    let asked = Action::ToggleScopeKind(ScopeKind::Parade);
    assert!(h.state().actions.contains(&asked));
}
