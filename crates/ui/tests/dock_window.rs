//! A drag that starts in a floating window. Each window has its own input and its own place on the
//! desktop, so this drives two viewports, not the one window of the test harness.

use anyplay_scopes::ScopeKind;
use anyplay_ui::dock::grip_rect;
use anyplay_ui::model::{Tab, ViewModel};
use anyplay_ui::shell::{Output, Shell};
use anyplay_ui::workspace::{DockSide, Place, Unit};
use anyplay_ui::{fonts, labels, testing, theme};
use egui::{
    Context, CursorIcon, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
    ViewportCommand, ViewportId, ViewportInfo, pos2, vec2,
};
use std::cell::RefCell;
use std::rc::Rc;

const MAIN: Vec2 = vec2(1440.0, 900.0);
const MAIN_AT: Pos2 = pos2(100.0, 50.0);
/// Right of the main window, with no overlap.
const FLOAT_AT: Pos2 = pos2(1700.0, 100.0);
const FLOAT: Vec2 = vec2(560.0, 420.0);
const METERS: Unit = Unit::Meters;

/// What the floating window gets and gives.
#[derive(Default)]
struct Child {
    at: Pos2,
    events: Vec<Event>,
    cursor: CursorIcon,
    frames: usize,
    /// The grip of WAVEFORM, when the window shows one.
    grip: Option<Pos2>,
}

struct Rig {
    ctx: Context,
    shell: Shell,
    vm: ViewModel,
    child: Rc<RefCell<Child>>,
    last: Option<Output>,
    cursor: CursorIcon,
    focused_main: bool,
}

fn info(at: Pos2, size: Vec2) -> ViewportInfo {
    ViewportInfo {
        inner_rect: Some(Rect::from_min_size(at, size)),
        outer_rect: Some(Rect::from_min_size(at, size)),
        ..Default::default()
    }
}

fn input(id: ViewportId, at: Pos2, size: Vec2, events: Vec<Event>) -> RawInput {
    RawInput {
        viewport_id: id,
        viewports: [(id, info(at, size))].into_iter().collect(),
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        focused: true,
        events,
        ..Default::default()
    }
}

impl Rig {
    /// METERS in its own window at `at`.
    fn new(at: Pos2) -> Self {
        Self::of(METERS, at)
    }

    fn of(unit: Unit, at: Pos2) -> Self {
        let ctx = Context::default();
        theme::apply(&ctx);
        fonts::install(&ctx);
        ctx.set_embed_viewports(false);
        ctx.enable_accesskit();
        let child = Rc::new(RefCell::new(Child {
            at,
            ..Default::default()
        }));
        let window = child.clone();
        Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let (at, events) = {
                let mut c = window.borrow_mut();
                c.frames += 1;
                (c.at, std::mem::take(&mut c.events))
            };
            let mut ui_of = viewport.viewport_ui_cb;
            let raw = input(viewport.ids.this, at, FLOAT, events);
            let mut out = ctx.run_ui(raw, |ui| ui_of(ui));
            window.borrow_mut().cursor = out.platform_output.cursor_icon;
            let name = labels::move_unit(labels::WAVEFORM);
            let nodes = out.platform_output.accesskit_update.iter();
            let found = nodes.flat_map(|u| &u.nodes).find_map(|(_, n)| {
                let r = n.bounds().filter(|_| n.label() == Some(name.as_str()))?;
                Some(pos2((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0))
            });
            if found.is_some() {
                window.borrow_mut().grip = found;
            }
            out.textures_delta.clear();
        });
        let mut shell = Shell::default();
        let rect = Rect::from_min_size(at, FLOAT);
        let place = Place::Floating(Some(rect));
        assert!(shell.view.workspace.send_away(unit, place));
        let mut rig = Self {
            ctx,
            shell,
            vm: testing::normal_file(),
            child,
            last: None,
            cursor: CursorIcon::Default,
            focused_main: false,
        };
        rig.step();
        rig.step();
        rig
    }

    fn step(&mut self) {
        let raw = input(ViewportId::ROOT, MAIN_AT, MAIN, Vec::new());
        let mut out = self.ctx.run_ui(raw, |ui| {
            self.last = Some(self.shell.show(ui, &self.vm));
        });
        self.cursor = out.platform_output.cursor_icon;
        self.focused_main |= out
            .viewport_output
            .get(&ViewportId::ROOT)
            .is_some_and(|v| v.commands.contains(&ViewportCommand::Focus));
        out.textures_delta.clear();
    }

    fn send(&mut self, event: Event) {
        self.child.borrow_mut().events.push(event);
        self.step();
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.send(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }

    /// Presses the grip and moves to `to`, a point of the floating window.
    fn hold(&mut self, to: Pos2) {
        let from = grip_rect(METERS, Rect::from_min_size(Pos2::ZERO, FLOAT)).center();
        self.send(Event::PointerMoved(from));
        self.button(from, true);
        for i in 1..=4 {
            self.send(Event::PointerMoved(from + (to - from) * (i as f32 / 4.0)));
        }
    }

    fn drop_at(&mut self, to: Pos2) {
        self.hold(to);
        self.button(to, false);
        self.step();
        self.step();
    }

    /// A point of the main window, as the floating window sees it.
    fn over_main(&self, p: Pos2) -> Pos2 {
        MAIN_AT + p.to_vec2() - self.child.borrow().at.to_vec2()
    }

    fn floating(&self) -> bool {
        self.shell.view.workspace.is_floating(METERS)
    }

    fn picture(&self) -> Rect {
        self.last.as_ref().unwrap().regions.picture
    }
}

#[test]
fn a_grip_drag_from_a_floating_window_docks_the_unit() {
    let mut rig = Rig::new(FLOAT_AT);
    assert!(rig.floating());
    let left = rig.picture().left_center() + vec2(40.0, 0.0);
    let to = rig.over_main(left);
    rig.drop_at(to);
    assert!(!rig.floating());
    let (side, ..) = rig.shell.view.workspace.find(METERS).unwrap();
    assert_eq!(side, DockSide::Left);
    assert_eq!(rig.shell.view.dock_drag, None);
    assert!(rig.focused_main);
}

#[test]
fn a_floating_unit_joins_the_tabs() {
    let mut rig = Rig::new(FLOAT_AT);
    let tabs = rig.last.as_ref().unwrap().regions.tabs;
    let to = rig.over_main(tabs.center());
    rig.drop_at(to);
    let w = &rig.shell.view.workspace;
    let at = w.find(METERS).unwrap();
    assert_eq!(at.0, w.find(Unit::Tab(Tab::File)).unwrap().0);
    assert!(w.is_in_front(METERS));
}

#[test]
fn a_release_with_no_place_leaves_the_window() {
    // Over its own window, over the middle of the picture, and outside both.
    let mut rig = Rig::new(FLOAT_AT);
    let middle = rig.over_main(rig.picture().center());
    for to in [pos2(200.0, 200.0), middle, pos2(900.0, 900.0)] {
        rig.drop_at(to);
        assert!(rig.floating(), "{to:?}");
        assert_eq!(rig.shell.view.dock_drag, None, "{to:?}");
    }
}

/// The floating window covers a part of the main one. Under the pointer it shows, not the main
/// window, so nothing docks.
#[test]
fn a_release_inside_the_floating_window_does_not_dock() {
    let mut rig = Rig::new(pos2(300.0, 200.0));
    rig.drop_at(pos2(30.0, 200.0));
    assert!(rig.floating());
}

#[test]
fn escape_in_a_floating_window_stops_its_drag() {
    let mut rig = Rig::new(FLOAT_AT);
    rig.shell.view.shortcuts_open = true;
    let to = rig.over_main(rig.picture().left_center() + vec2(40.0, 0.0));
    rig.hold(to);
    rig.send(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    rig.button(to, false);
    rig.step();
    rig.step();
    assert!(rig.floating());
    assert_eq!(rig.shell.view.dock_drag, None);
    // The key stopped the drag only.
    assert!(rig.shell.view.shortcuts_open);
}

#[test]
fn a_floating_drag_shows_the_closed_hand_only_in_its_window() {
    let mut rig = Rig::new(FLOAT_AT);
    rig.hold(pos2(300.0, 300.0));
    assert_eq!(rig.child.borrow().cursor, CursorIcon::Grabbing);
    let to = rig.over_main(rig.picture().left_center() + vec2(40.0, 0.0));
    rig.send(Event::PointerMoved(to));
    assert_eq!(rig.child.borrow().cursor, CursorIcon::Default);
    assert_ne!(rig.cursor, CursorIcon::Grabbing);
    rig.button(to, false);
    assert_eq!(rig.child.borrow().cursor, CursorIcon::Default);
    // Still a window in the frame of the release.
    assert!(rig.floating());
    let frames = rig.child.borrow().frames;
    rig.step();
    assert!(!rig.floating());
    assert_eq!(rig.child.borrow().frames, frames);
}

#[test]
fn a_scope_drags_from_the_floating_scopes_window_to_the_main_one() {
    let mut rig = Rig::of(Unit::Tab(Tab::Scopes), FLOAT_AT);
    let from = rig.child.borrow().grip.expect("a grip");
    let to = rig.over_main(rig.picture().left_center() + vec2(40.0, 0.0));
    rig.send(Event::PointerMoved(from));
    rig.button(from, true);
    for i in 1..=4 {
        rig.send(Event::PointerMoved(from + (to - from) * (i as f32 / 4.0)));
    }
    rig.button(to, false);
    rig.step();
    rig.step();
    let w = &rig.shell.view.workspace;
    let scope = Unit::Scope(ScopeKind::Waveform);
    assert_eq!(w.find(scope).map(|f| f.0), Some(DockSide::Left));
    assert!(w.is_floating(Unit::Tab(Tab::Scopes)));
}
