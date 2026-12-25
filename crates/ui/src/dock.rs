//! The workspace on the screen: the docked groups, their drag edges and grips, the drag of a unit
//! with its preview, and the units in windows of their own.

use crate::action::Action;
use crate::focus::Focus;
use crate::labels;
use crate::model::{Session, Tab};
use crate::panels::{alarm_sidebar, loudness, meters, scopes_tab, tabs};
use crate::shell::{Cx, child_ui};
use crate::theme;
use crate::widgets::font;
use crate::workspace::{
    Arranged, DockSide, Place, Placed, Target, Unit, Workspace, arrange, target_at,
};
use egui::{
    Align2, CornerRadius, CursorIcon, Event, IconData, Key, LayerId, Modifiers, Order,
    PointerButton, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    ViewportBuilder, ViewportClass, ViewportCommand, ViewportId, WidgetInfo, pos2, vec2,
};
use std::sync::Arc;

/// The window that got the press. Only its input says where the pointer is and when it lets go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Main,
    /// The window of this unit. It can be a scope that left the SCOPES tab in that window.
    Floating(Unit),
}

/// A unit that the pointer holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub unit: Unit,
    /// In the points of the main window. Kept, because the pointer has no position while it is
    /// outside the window on some systems.
    pub pointer: Pos2,
    pub source: Source,
    /// The pointer let go. The drop waits one frame, so the main window gets its arrow cursor
    /// back before a new window opens under the pointer and takes the pointer away from it.
    pub released: bool,
}

impl Drag {
    pub fn new(unit: Unit, pointer: Pos2) -> Self {
        Self {
            unit,
            pointer,
            source: Source::Main,
            released: false,
        }
    }
}

/// A place in no window, so the drop changes nothing.
const NOWHERE: Pos2 = pos2(-1.0e9, -1.0e9);

/// Where a window is on the desktop, as egui gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowAt {
    /// The corner of its content, in its own points.
    pub origin: Pos2,
    pub pixels_per_point: f32,
}

/// A point of one window in the points of another. macOS has one desktop in points for all its
/// monitors. Windows and X11 have one in pixels, and each window divides it by its own scale.
pub fn translate(p: Pos2, from: WindowAt, to: WindowAt, pixel_desktop: bool) -> Pos2 {
    let desktop = from.origin + p.to_vec2();
    let scale = if pixel_desktop {
        from.pixels_per_point / to.pixels_per_point
    } else {
        1.0
    };
    (desktop.to_vec2() * scale - to.origin.to_vec2()).to_pos2()
}

#[cfg(target_os = "macos")]
const PIXEL_DESKTOP: bool = false;
#[cfg(not(target_os = "macos"))]
const PIXEL_DESKTOP: bool = true;

fn window_at(ui: &Ui) -> Option<WindowAt> {
    let origin = ui.input(|i| i.viewport().inner_rect)?.min;
    Some(WindowAt {
        origin,
        pixels_per_point: ui.ctx().pixels_per_point(),
    })
}

/// The grip of a group with no strip. It is over the empty margin of the unit, clear of the drag
/// edge above it: 4 px down, where that edge ends.
const GRIP: Vec2 = vec2(48.0, 9.0);
/// The margin of the timeline band that the PLAYBACK grip takes, from its left edge.
pub const PLAYBACK_GRIP_END: f32 = theme::SPACE_2 + GRIP.y;
/// The size of a new window for a unit, at most.
const FLOAT_MAX: Vec2 = vec2(900.0, 700.0);
const FLOAT_DEFAULT: Vec2 = vec2(560.0, 420.0);
/// Where the pointer holds a new window, from its corner: on the title bar.
const FLOAT_HOLD: Vec2 = vec2(60.0, 14.0);

fn divider(ui: &Ui, from: Pos2, to: Pos2) {
    ui.painter().line_segment(
        [from, to],
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

/// The Ui of one unit. Its ids do not depend on where the unit is, so a list keeps its scroll
/// when the unit moves.
fn unit_ui(ui: &mut Ui, unit: Unit, floats: bool, rect: Rect, enabled: bool) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .scope_id(egui::Id::unique(("unit", unit, floats)))
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(rect);
    if !enabled {
        child.disable();
    }
    child
}

/// Fills `sides` and draws their groups with the lines between them.
pub fn show(ui: &mut Ui, cx: &mut Cx, arranged: &Arranged, sides: &[DockSide]) {
    let enabled = cx.vm.session != Session::Empty;
    for side in sides.iter().copied() {
        let area = arranged.side(side);
        if !area.is_positive() {
            continue;
        }
        ui.painter()
            .rect_filled(area, 0.0, theme::now().surface_raised);
        let groups: Vec<&Placed> = arranged.groups.iter().filter(|g| g.side == side).collect();
        for (i, g) in groups.iter().enumerate() {
            group(ui, cx, g, enabled);
            if i + 1 < groups.len() {
                let from = if side.is_column() {
                    g.rect.left_bottom()
                } else {
                    g.rect.right_top()
                };
                divider(ui, from, g.rect.right_bottom());
            }
        }
        let (from, to) = inner_edge(side, area);
        divider(ui, from, to);
    }
}

/// The edge of a side that is next to the picture.
fn inner_edge(side: DockSide, area: Rect) -> (Pos2, Pos2) {
    match side {
        DockSide::Left => (area.right_top(), area.right_bottom()),
        DockSide::Top => (area.left_bottom(), area.right_bottom()),
        DockSide::Right => (area.left_top(), area.left_bottom()),
        DockSide::Bottom => (area.left_top(), area.right_top()),
    }
}

fn group(ui: &mut Ui, cx: &mut Cx, g: &Placed, enabled: bool) {
    let Some(first) = g.units.first().copied() else {
        return;
    };
    if crate::workspace::has_strip(&g.units) {
        // The first unit names the group: a tab that comes or goes keeps the others' state.
        let mut child = unit_ui(ui, first, false, g.rect, enabled);
        tabs::show_group(&mut child, cx, g.rect, &g.units, g.active);
        if !enabled {
            // The strip is off with no file open, but the layout can still change.
            for (unit, cell) in g
                .units
                .iter()
                .zip(tabs::cells(ui, tabs::bar(g.rect), &g.units))
            {
                let id = ui.scope_id().with(("move_tab", *unit));
                let response = ui.interact(cell, id, Sense::drag());
                if response.drag_started() {
                    cx.view.dock_drag = Some(Drag::new(*unit, cell.center()));
                }
            }
        }
        return;
    }
    let mut child = unit_ui(ui, first, false, g.rect, enabled);
    match first {
        Unit::Alarms => alarm_sidebar::show(&mut child, cx, g.rect),
        Unit::Meters => meters::show(&mut child, cx, g.rect),
        Unit::Loudness => loudness::show(&mut child, cx, g.rect),
        Unit::Scope(kind) => scopes_tab::show_unit(&mut child, cx, kind, g.rect),
        Unit::Playback | Unit::Tab(_) => {}
    }
    grip(ui, cx, first, g.rect, Source::Main);
}

/// Where the grip of a unit with no strip is.
pub fn grip_rect(unit: Unit, rect: Rect) -> Rect {
    if unit == Unit::Playback {
        // The top of the band has the caps of IN and OUT, so the grip is in the left margin.
        return Rect::from_center_size(
            pos2(rect.left() + theme::SPACE_2 + GRIP.y / 2.0, rect.center().y),
            vec2(GRIP.y, GRIP.x.min(rect.height())),
        );
    }
    Rect::from_min_size(
        pos2(
            rect.center().x - GRIP.x / 2.0,
            rect.top() + theme::METER_HANDLE_HEIGHT / 2.0,
        ),
        GRIP,
    )
}

/// Dots that move a unit. In the main window they show only while the pointer is over the unit, so
/// the normal screen has nothing extra. A floating window always shows them: its title bar cannot
/// dock it, so the way back must be in sight.
pub fn grip(ui: &mut Ui, cx: &mut Cx, unit: Unit, rect: Rect, source: Source) {
    grip_near(ui, cx, unit, rect, rect, source);
}

/// As `grip`, with the area that shows the dots apart from the one that places them.
fn grip_near(ui: &mut Ui, cx: &mut Cx, unit: Unit, rect: Rect, over: Rect, source: Source) {
    let at = grip_rect(unit, rect);
    let id = ui.scope_id().with(("grip", unit));
    let response = ui.interact(at, id, Sense::drag());
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, labels::move_unit(unit.label())));
    if response.drag_started_by(PointerButton::Primary) {
        // Only a press on a tab has a tab to give back.
        cx.view.front_before = None;
        cx.view.dock_drag = Some(Drag {
            source,
            ..Drag::new(unit, at.center())
        });
    }
    let floating = matches!(source, Source::Floating(_));
    let near = ui.rect_contains_pointer(over) && !ui.input(|i| i.pointer.any_down());
    let held = cx.view.dock_drag.is_some_and(|d| d.unit == unit);
    if !(floating || near || held || response.hovered()) {
        return;
    }
    // Not `hovered`: egui keeps that on the dragged widget wherever the pointer goes.
    let ink = if response.contains_pointer() || held {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
        theme::now().text
    } else {
        theme::now().text_muted
    };
    // A scope has its captions under the grip.
    if matches!(unit, Unit::Scope(_)) {
        ui.painter().rect_filled(
            at,
            CornerRadius::same(theme::RADIUS_CONTROL as u8),
            theme::now().surface_overlay,
        );
    }
    let gap = 5.0;
    let c = at.center();
    for i in -2..=3 {
        for j in [-0.5f32, 0.5] {
            let (along, across) = ((i as f32 - 0.5) * gap, j * gap);
            let d = if unit == Unit::Playback {
                vec2(across, along)
            } else {
                vec2(along, across)
            };
            ui.painter().circle_filled(c + d, 1.0, ink);
        }
    }
}

/// The two ways that a divider moves.
#[derive(Clone, Copy, PartialEq)]
enum Moves {
    Across,
    Down,
}

/// What a drag of a divider did this frame.
enum Edge {
    /// The new place of the divider.
    To(f32),
    Reset,
    Done,
}

/// A divider that the operator drags: 8 px to hit, and a strong line under the pointer.
fn drag_edge(ui: &Ui, id: egui::Id, from: Pos2, to: Pos2, moves: Moves) -> Option<Edge> {
    let half = theme::COLUMN_HANDLE_WIDTH / 2.0;
    let response = ui.interact(
        Rect::from_two_pos(from, to).expand2(match moves {
            Moves::Across => vec2(half, 0.0),
            Moves::Down => vec2(0.0, half),
        }),
        id,
        Sense::click_and_drag(),
    );
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(match moves {
            Moves::Across => CursorIcon::ResizeHorizontal,
            Moves::Down => CursorIcon::ResizeVertical,
        });
        ui.painter().line_segment(
            [from, to],
            Stroke::new(theme::STROKE_THICK, theme::now().text_muted),
        );
    }
    if response.double_clicked() {
        Some(Edge::Reset)
    } else if response.drag_stopped() {
        Some(Edge::Done)
    } else if response.dragged() {
        let p = response.interact_pointer_pos()?;
        ui.ctx().request_repaint();
        Some(Edge::To(match moves {
            Moves::Across => p.x,
            Moves::Down => p.y,
        }))
    } else {
        None
    }
}

/// The drag edges that the default layout does not have. The shell keeps the two that it does:
/// the right column and the meters.
pub fn edges(ui: &Ui, cx: &mut Cx, arranged: &Arranged, meters_done: bool) {
    for side in [DockSide::Left, DockSide::Top, DockSide::Bottom] {
        let area = arranged.side(side);
        let alarms_only = arranged
            .groups
            .iter()
            .filter(|g| g.side == side)
            .all(|g| g.units == [Unit::Alarms]);
        // The alarm column has one width: its text and the minimap are made for it.
        if !area.is_positive() || (alarms_only && side.is_column()) {
            continue;
        }
        let (from, to) = inner_edge(side, area);
        let moves = if side.is_column() {
            Moves::Across
        } else {
            Moves::Down
        };
        let id = ui.scope_id().with(("side_edge", side));
        let (now, size) = match drag_edge(ui, id, from, to, moves) {
            None => continue,
            Some(Edge::Reset) => (true, None),
            // The size on the screen, not a drag past the limit.
            Some(Edge::Done) => {
                let v = if side.is_column() {
                    area.width()
                } else {
                    area.height()
                };
                (true, Some(v))
            }
            Some(Edge::To(p)) => {
                let v = match side {
                    DockSide::Left => p - area.left(),
                    DockSide::Top => p - area.top(),
                    DockSide::Right | DockSide::Bottom => area.bottom() - p,
                };
                (false, Some(v.max(1.0)))
            }
        };
        cx.view.workspace.side_mut(side).size = size;
        if now {
            cx.actions.push(Action::WorkspaceChanged);
        }
    }
    for g in arranged.groups.iter().filter(|g| g.resizable) {
        let column = g.side.is_column();
        let is_meters = column && g.units.contains(&Unit::Meters);
        if is_meters && meters_done {
            continue;
        }
        let (from, moves) = if column {
            (g.rect.left_bottom(), Moves::Down)
        } else {
            (g.rect.right_top(), Moves::Across)
        };
        let id = ui.scope_id().with(("group_edge", g.side, g.index));
        let (now, size) = match drag_edge(ui, id, from, g.rect.right_bottom(), moves) {
            None => continue,
            Some(Edge::Reset) => (true, None),
            Some(Edge::Done) if column => (true, Some(g.rect.height())),
            Some(Edge::Done) => (true, Some(g.rect.width())),
            Some(Edge::To(p)) if column => (false, Some((p - g.rect.top()).max(1.0))),
            Some(Edge::To(p)) => (false, Some((p - g.rect.left()).max(1.0))),
        };
        if is_meters {
            cx.view.meter_height = size;
            if now {
                cx.actions.push(Action::SetMeterHeight(size));
            }
        } else if let Some(group) = cx.view.workspace.side_mut(g.side).groups.get_mut(g.index) {
            group.size = size;
            if now {
                cx.actions.push(Action::WorkspaceChanged);
            }
        }
    }
}

/// The layout if the unit goes to `target`, and the place that it gets.
fn after(cx: &Cx, window: Rect, unit: Unit, target: Target) -> Option<(Workspace, Arranged)> {
    let mut next = cx.view.workspace.clone();
    next.move_to(unit, target).then(|| {
        let a = arrange(window, &next, cx.view.right_width, cx.view.meter_height);
        (next, a)
    })
}

/// Follows the drag of a unit: shows where it goes, and moves it after the pointer let go. A
/// floating window fills in the pointer of its own drag (`follow_drag`).
pub fn drag(ui: &mut Ui, cx: &mut Cx, arranged: &Arranged, window: Rect) {
    let Some(mut drag) = cx.view.dock_drag else {
        return;
    };
    let drop = drag.released;
    if !drop && drag.source == Source::Main {
        let (down, latest) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        drag.pointer = latest.unwrap_or(drag.pointer);
        drag.released = !down;
    }
    cx.view.dock_drag = (!drop).then_some(drag);
    let Drag { unit, pointer, .. } = drag;
    if drag.source == Source::Main {
        // The closed hand only inside this window: macOS leaves it there when the drag ends
        // outside, and egui cannot set a cursor without the pointer.
        let held = !drag.released && window.contains(pointer);
        ui.ctx().set_cursor_icon(if held {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Default
        });
    }
    let plan = target_at(&cx.view.workspace, arranged, window, unit, pointer)
        // Outside the window floats a unit that is docked, but not from another window.
        .filter(|_| pointer != NOWHERE)
        .and_then(|t| after(cx, window, unit, t).map(|(w, a)| (t, w, a)));
    if !drop {
        if let Some((target, _, next)) = &plan {
            preview(ui, arranged, next, window, &drag, *target);
        }
        if drag.released {
            ui.ctx().request_repaint();
        }
        return;
    }
    // One more frame, so the unit shows in its new place.
    ui.ctx().request_repaint();
    let Some((target, next, placed)) = plan else {
        return;
    };
    // A window that is already too small for its layout does not block a move that may help.
    if !placed.fits && arranged.fits {
        return;
    }
    cx.view.workspace = next;
    if target == Target::Scopes {
        turn_on(cx, unit);
    }
    if let Some(front) = cx
        .view
        .front_before
        .take()
        .filter(|_| target != Target::Scopes)
    {
        let w = &mut cx.view.workspace;
        let group = |u| w.find(u).map(|(side, index, _)| (side, index));
        if group(front) != group(unit) {
            w.activate(front);
        }
    }
    if target == Target::Float {
        let origin = ui.input(|i| i.viewport().inner_rect).map(|r| r.min);
        let rect = origin.map(|o| {
            let corner = o + pointer.to_vec2() - FLOAT_HOLD;
            Rect::from_min_size(corner, float_size(arranged, unit))
        });
        cx.view.workspace.send_away(unit, Place::Floating(rect));
    } else if let Unit::Tab(tab) = unit {
        cx.view.tab = tab;
        cx.view.tab_shown = tab;
    }
    if drag.source != Source::Main {
        ui.ctx()
            .send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
    }
    cx.actions.push(Action::WorkspaceChanged);
}

/// Puts a unit back where it was.
pub(crate) fn put_back(cx: &mut Cx, unit: Unit) -> bool {
    let moved = cx.view.workspace.dock(unit);
    if moved {
        turn_on(cx, unit);
    }
    moved
}

/// A scope that goes back into the tab must show there.
fn turn_on(cx: &mut Cx, unit: Unit) {
    if let Unit::Scope(kind) = unit
        && !cx.vm.scopes.is_on(kind)
    {
        cx.actions.push(Action::ToggleScopeKind(kind));
    }
}

/// The window of a unit starts as large as the unit is now.
fn float_size(arranged: &Arranged, unit: Unit) -> Vec2 {
    let now = arranged
        .group_of(unit)
        .map_or(FLOAT_DEFAULT, |g| g.rect.size());
    now.min(FLOAT_MAX).max(float_min(unit))
}

/// Tab rows have a margin in their own window.
fn float_min(unit: Unit) -> Vec2 {
    unit.min_size()
}

/// The place that the unit gets, as a flat outline with its name. Grey with NO ROOM when a unit
/// would go under its minimum.
fn preview(
    ui: &Ui,
    arranged: &Arranged,
    next: &Arranged,
    window: Rect,
    drag: &Drag,
    target: Target,
) {
    // Over the picture, which `app` paints above the shell.
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(
            Order::Foreground,
            egui::Id::NULL.with("dock_preview"),
        ))
        .with_clip_rect(window);
    let room = next.fits || !arranged.fits;
    let rect = match target {
        Target::Float => {
            let size = float_size(arranged, drag.unit);
            // Small enough to see the window behind it.
            Rect::from_min_size(drag.pointer - FLOAT_HOLD, size.min(vec2(360.0, 240.0)))
        }
        _ if drag.unit == Unit::Playback => next.regions.playback(),
        Target::Scopes => match arranged.group_of(Unit::Tab(Tab::Scopes)) {
            Some(g) => g.rect,
            None => return,
        },
        // With no room the new layout is squeezed, so the outline is around what is there now.
        _ if !room => arranged
            .groups
            .iter()
            .find(|g| g.rect.contains(drag.pointer))
            .map_or(arranged.regions.picture, |g| g.rect),
        _ => match next.group_of(drag.unit) {
            Some(g) => g.rect,
            None => return,
        },
    };
    let color = if room {
        theme::now().accent
    } else {
        theme::now().text_muted
    };
    let radius = CornerRadius::ZERO;
    painter.rect(
        rect,
        radius,
        theme::now().surface_overlay.gamma_multiply(0.82),
        Stroke::new(theme::STROKE_THICK, color),
        StrokeKind::Inside,
    );
    // Into a strip: a line where the tab goes.
    if let (Target::Into { .. }, Some(g), true) = (target, next.group_of(drag.unit), room) {
        let cells = tabs::cells(ui, tabs::bar(g.rect), &g.units);
        if let Some(cell) = cells.get(g.active) {
            painter.rect_filled(
                cell.with_min_y(cell.bottom() - theme::SPACE_2),
                CornerRadius::ZERO,
                color,
            );
            painter.text(
                cell.center(),
                Align2::CENTER_CENTER,
                drag.unit.label(),
                font(&theme::TAB),
                theme::now().text,
            );
        }
        return;
    }
    let ink = if room {
        theme::now().text
    } else {
        theme::now().text_muted
    };
    let visible = rect.intersect(window);
    let mut center = visible.center();
    let name = painter.text(
        center,
        Align2::CENTER_CENTER,
        drag.unit.label(),
        font(&theme::BUTTON),
        ink,
    );
    let note = match (room, target) {
        (false, _) => labels::NO_ROOM,
        (true, Target::Float) => labels::FLOAT,
        _ => return,
    };
    center.y = name.bottom() + theme::SPACE_2;
    painter.text(
        center,
        Align2::CENTER_TOP,
        note,
        font(&theme::LABEL),
        theme::now().text_muted,
    );
}

/// The OS window of a floating unit.
pub fn viewport_id(unit: Unit) -> ViewportId {
    ViewportId::from_hash_of(unit)
}

/// What the windows of the floating units keep between frames.
#[derive(Clone, Debug, Default)]
pub struct Floats {
    /// The app icon, for each window.
    pub icon: Option<Arc<IconData>>,
    /// The rect that each window opened with. The builder must stay the same: egui moves the
    /// window when it changes, and the operator moves it too.
    opened: Vec<(Unit, Option<Rect>)>,
    /// Keys pressed in a floating window, for the main one. `app` puts them into its next input.
    keys: Vec<Event>,
    /// The main window has the modifiers of such a key. It has no focus, so no release comes.
    modifiers_held: bool,
    /// Egui time of the last move of a window that is not saved yet.
    moved_at: Option<f64>,
    main: Option<WindowAt>,
}

impl Floats {
    pub fn take_keys(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        // One frame later than the key: the panels read the modifiers of the whole frame.
        if std::mem::take(&mut self.modifiers_held) {
            out.push(Event::ModifiersChanged(Modifiers::NONE));
        }
        self.modifiers_held = self
            .keys
            .iter()
            .any(|e| matches!(e, Event::ModifiersChanged(m) if m.any()));
        out.append(&mut self.keys);
        out
    }

    /// A window moved, and the settings do not have it yet.
    pub fn unsaved(&self) -> bool {
        self.moved_at.is_some()
    }
}

/// A window that stays this long in one place is saved, so a drag writes the file once.
const SAVE_AFTER_S: f64 = 1.0;

/// Draws each floating unit in its own OS window. They are part of this frame ("immediate"
/// viewports), so they show the same view model and close with the main window.
pub fn floats(ui: &mut Ui, cx: &mut Cx) {
    let floating: Vec<(Unit, Option<Rect>)> = cx
        .view
        .workspace
        .away
        .iter()
        .filter_map(|a| match a.place {
            Place::Floating(rect) => Some((a.unit, rect)),
            Place::Hidden => None,
        })
        .collect();
    cx.view
        .floats
        .opened
        .retain(|(u, _)| floating.iter().any(|(f, _)| f == u));
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    cx.view.floats.main = window_at(ui);
    // Its window closed under the pointer.
    if cx.view.dock_drag.is_some_and(
        |d| matches!(d.source, Source::Floating(w) if !floating.iter().any(|(u, _)| *u == w)),
    ) {
        cx.view.dock_drag = None;
    }
    for (unit, rect) in floating {
        let opened = &mut cx.view.floats.opened;
        let first = match opened.iter().find(|(u, _)| *u == unit) {
            Some((_, r)) => *r,
            None => {
                opened.push((unit, rect));
                rect
            }
        };
        let name = &cx.vm.top_bar.name;
        let title = if name.is_empty() {
            unit.label().to_owned()
        } else {
            [unit.label(), name].join(labels::SEPARATOR)
        };
        let mut builder = ViewportBuilder::default()
            .with_title(title)
            .with_min_inner_size(float_min(unit))
            .with_inner_size(
                first
                    .map_or(FLOAT_DEFAULT, |r| r.size())
                    .max(float_min(unit)),
            );
        if let Some(r) = first {
            builder = builder.with_position(r.min);
        }
        if let Some(icon) = &cx.view.floats.icon {
            builder = builder.with_icon(icon.clone());
        }
        let (close, at) = ctx.show_viewport_immediate(viewport_id(unit), builder, |ui, class| {
            float_window(ui, cx, unit, class)
        });
        if close {
            put_back(cx, unit);
            cx.actions.push(Action::WorkspaceChanged);
            ctx.request_repaint();
        } else if at.is_some() && at != rect {
            cx.view.workspace.send_away(unit, Place::Floating(at));
            cx.view.floats.moved_at = Some(now);
        }
    }
    if cx.view.floats.modifiers_held {
        ctx.request_repaint();
    }
    if let Some(t) = cx.view.floats.moved_at {
        let left = SAVE_AFTER_S - (now - t);
        if left <= 0.0 {
            cx.view.floats.moved_at = None;
            cx.actions.push(Action::WorkspaceChanged);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }
}

/// One frame of a floating window. Returns whether it asks to close, and where it is.
fn float_window(
    ui: &mut Ui,
    cx: &mut Cx,
    unit: Unit,
    class: ViewportClass,
) -> (bool, Option<Rect>) {
    theme::begin_frame(ui);
    // A backend with one window (the tests) draws the unit in an egui window instead.
    let rect = if class == ViewportClass::EmbeddedWindow {
        let size = float_min(unit).max(ui.available_size().min(FLOAT_DEFAULT));
        ui.allocate_exact_size(size, Sense::hover()).0
    } else {
        ui.ctx().content_rect()
    };
    ui.painter()
        .rect_filled(rect, 0.0, theme::now().surface_raised);
    let held = |d: Drag| d.source == Source::Floating(unit);
    // Before the keys go to the main window, so this Escape closes nothing there.
    if cx.view.dock_drag.is_some_and(held)
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        cx.view.dock_drag = None;
        ui.ctx().request_repaint_of(ViewportId::ROOT);
    }
    let close_key = class != ViewportClass::EmbeddedWindow && take_keys(ui, &mut cx.view.floats);
    let enabled = cx.vm.session != Session::Empty;
    let mut child = unit_ui(ui, unit, true, rect, enabled);
    match unit {
        Unit::Meters => meters::show(&mut child, cx, rect),
        Unit::Loudness => loudness::show(&mut child, cx, rect),
        Unit::Scope(kind) => scopes_tab::show_unit(&mut child, cx, kind, rect),
        Unit::Tab(tab) => {
            let mut inner = rect.shrink2(vec2(theme::SPACE_5, theme::SPACE_4));
            // Clear of the grip.
            inner.min.y += theme::SPACE_2;
            tabs::show_tab(&mut child, cx, tab, inner);
        }
        Unit::Alarms | Unit::Playback => {}
    }
    // Fullscreen has no docked units, so there is nowhere to drop.
    if !(unit.always_shown() || cx.vm.fullscreen && enabled) {
        grip(ui, cx, unit, rect, Source::Floating(unit));
    }
    follow_drag(ui, cx, unit, rect, class);
    ui.input(|i| {
        let v = i.viewport();
        let normal = [v.minimized, v.maximized, v.fullscreen]
            .iter()
            .all(|s| *s != Some(true));
        let at = v
            .outer_rect
            .zip(v.inner_rect)
            .filter(|(_, inner)| normal && inner.is_positive())
            // Whole points: a fraction of a point is not a move.
            .map(|(outer, inner)| Rect::from_min_size(outer.min.round(), inner.size().round()));
        (v.close_requested() || close_key, at)
    })
}

/// The pointer of a drag that started in this window, for the main one. A drop needs the pointer
/// outside this window: under it the operator does not see what is in the main window.
fn follow_drag(ui: &Ui, cx: &mut Cx, unit: Unit, rect: Rect, class: ViewportClass) {
    let Some(mut drag) = cx.view.dock_drag else {
        return;
    };
    if drag.source != Source::Floating(unit) || drag.released {
        return;
    }
    let (down, latest) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    let inside = latest.is_some_and(|p| rect.contains(p));
    if let Some(p) = latest {
        let there = if class == ViewportClass::EmbeddedWindow {
            Some(p)
        } else {
            window_at(ui)
                .zip(cx.view.floats.main)
                .map(|(from, to)| translate(p, from, to, PIXEL_DESKTOP))
        };
        drag.pointer = there.filter(|_| !inside).unwrap_or(NOWHERE);
    }
    drag.released = !down;
    cx.view.dock_drag = Some(drag);
    ui.ctx().set_cursor_icon(if down && inside {
        CursorIcon::Grabbing
    } else {
        CursorIcon::Default
    });
    ui.ctx().request_repaint_of(ViewportId::ROOT);
}

/// Moves the key presses of a floating window to the main one, so every key works in both. A
/// control that has the focus keeps its keys. Returns whether the operator pressed Cmd+W, which closes this window only.
fn take_keys(ui: &Ui, floats: &mut Floats) -> bool {
    let focus = Focus::of(ui.ctx());
    let mut close = false;
    ui.input_mut(|i| {
        i.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if *key == Key::W && modifiers.matches_logically(Modifiers::COMMAND) {
                close = true;
                return false;
            }
            // Tab moves the focus inside this window. The other two only edit text, and the main
            // window can have a text field with the focus.
            if matches!(key, Key::Tab | Key::Backspace | Key::Delete) {
                return true;
            }
            if focus.keeps(*key, *modifiers) {
                return true;
            }
            // The main window sees each press as a new one, so a held key repeats only where a
            // repeat is meant: the frame steps.
            if !*repeat || matches!(key, Key::ArrowLeft | Key::ArrowRight) {
                floats.keys.extend(press(*key, *modifiers));
            }
            focus.typing()
        });
    });
    if !floats.keys.is_empty() {
        ui.ctx().request_repaint_of(ViewportId::ROOT);
    }
    close
}

/// A press and its release at once: the release can go to another window, and the main one would
/// then think that the key is still down.
fn press(key: Key, modifiers: Modifiers) -> [Event; 3] {
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    [
        Event::ModifiersChanged(modifiers),
        event(true),
        event(false),
    ]
}

/// After the panels: a press on a fact or an alarm finds its unit wherever it is. A window that
/// holds the unit comes to the front.
pub fn follow(ui: &Ui, cx: &mut Cx) {
    let asked: Vec<Tab> = cx
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::ShowTab(t) => Some(*t),
            _ => None,
        })
        .collect();
    for tab in asked {
        if reveal(ui.ctx(), cx.view, tab) {
            cx.actions.push(Action::WorkspaceChanged);
        }
    }
}

/// Shows a tab wherever it is. Returns whether a hidden unit came back.
pub fn reveal(ctx: &egui::Context, view: &mut crate::shell::ViewState, tab: Tab) -> bool {
    let unit = Unit::Tab(tab);
    let moved = view.bring_to_front(unit);
    if view.workspace.is_floating(unit) {
        ctx.send_viewport_cmd_to(viewport_id(unit), ViewportCommand::Focus);
    }
    if moved {
        ctx.request_repaint();
    }
    moved
}

/// PLAYBACK: the timeline and the transport band, with one grip and the line next to the picture.
pub fn playback(ui: &mut Ui, cx: &mut Cx, arranged: &Arranged, enabled: bool) {
    let (line, band) = (arranged.regions.timeline, arranged.regions.transport);
    let raised = theme::now().surface_raised;
    let on_top = cx
        .view
        .workspace
        .find(Unit::Playback)
        .is_some_and(|(s, ..)| s == DockSide::Top);
    ui.painter().rect_filled(line, 0.0, raised);
    let mut child = child_ui(ui, line, enabled);
    crate::panels::timeline::show(&mut child, cx, line);
    if !on_top {
        divider(ui, line.left_top(), line.right_top());
    }
    ui.painter().rect_filled(band, 0.0, raised);
    let mut child = child_ui(ui, band, enabled);
    crate::panels::transport::show(&mut child, cx, band);
    // After both fills, which would cover half of a line at a fractional scale.
    if on_top {
        divider(ui, band.left_bottom(), band.right_bottom());
        divider(ui, line.left_bottom(), line.right_bottom());
    } else {
        divider(ui, band.left_top(), band.right_top());
    }
    // In the timeline's margin, but in sight while the pointer is on either row.
    let unit = arranged.regions.playback();
    grip_near(ui, cx, Unit::Playback, line, unit, Source::Main);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALT: Modifiers = Modifiers::ALT;

    fn key(key: Key, repeat: bool, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    /// The keys that a floating window gets, the ones it passes on, and if it closes.
    fn forward(events: Vec<Event>, typing: bool) -> (Floats, bool) {
        let ctx = egui::Context::default();
        let mut floats = Floats::default();
        let mut close = false;
        let mut text = String::new();
        for events in [Vec::new(), Vec::new(), events] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                close = take_keys(ui, &mut floats);
                let field = ui.text_edit_singleline(&mut text);
                if typing {
                    field.request_focus();
                }
            });
            out.textures_delta.clear();
        }
        (floats, close)
    }

    fn pressed(events: &[Event]) -> Vec<Key> {
        let press = |e: &Event| match e {
            Event::Key {
                key, pressed: true, ..
            } => Some(*key),
            _ => None,
        };
        events.iter().filter_map(press).collect()
    }

    #[test]
    fn keys_of_a_floating_window_go_to_the_main_one() {
        let none = Modifiers::NONE;
        let (mut f, close) = forward(
            vec![
                key(Key::Space, false, none),
                key(Key::Space, true, none),
                key(Key::ArrowRight, true, none),
                key(Key::Num1, false, ALT),
                key(Key::Tab, false, none),
            ],
            false,
        );
        assert!(!close);
        let sent = f.take_keys();
        assert_eq!(pressed(&sent), [Key::Space, Key::ArrowRight, Key::Num1]);
        // Each press has its release, so the main window never holds a key.
        let releases = sent
            .iter()
            .filter(|e| matches!(e, Event::Key { pressed: false, .. }))
            .count();
        assert_eq!(releases, 3);
        // The modifiers go away one frame later.
        assert_eq!(f.take_keys(), [Event::ModifiersChanged(none)]);
        assert!(f.take_keys().is_empty());
    }

    #[test]
    fn a_text_field_in_a_floating_window_keeps_its_keys() {
        let command = Modifiers::COMMAND;
        let (mut f, _) = forward(
            vec![
                key(Key::S, false, Modifiers::NONE),
                key(Key::O, false, command),
            ],
            true,
        );
        assert_eq!(pressed(&f.take_keys()), [Key::O]);
    }

    /// They edit text and do nothing in the player. A text field of the main window can still have
    /// its focus, and it would lose a letter.
    #[test]
    fn delete_keys_of_a_floating_window_stay_there() {
        let none = Modifiers::NONE;
        let events = vec![
            key(Key::Backspace, false, none),
            key(Key::Delete, false, none),
        ];
        assert!(forward(events, false).0.take_keys().is_empty());
    }

    #[test]
    fn a_point_of_one_window_is_found_in_another() {
        let at = |x, y, pixels_per_point| WindowAt {
            origin: pos2(x, y),
            pixels_per_point,
        };
        // macOS: one space in points, whatever the scale of each monitor.
        let there = translate(
            pos2(10.0, 20.0),
            at(500.0, 100.0, 1.0),
            at(100.0, 50.0, 2.0),
            false,
        );
        assert_eq!(there, pos2(410.0, 70.0));
        // Windows: the window at 150 % has its corner at pixel (3000, 300), the main window at
        // 100 % at pixel (100, 50).
        let there = translate(
            pos2(10.0, 20.0),
            at(2000.0, 200.0, 1.5),
            at(100.0, 50.0, 1.0),
            true,
        );
        assert_eq!(there, pos2(2915.0, 280.0));
    }

    #[test]
    fn command_w_closes_only_the_floating_window() {
        let (mut f, close) = forward(vec![key(Key::W, false, Modifiers::COMMAND)], false);
        assert!(close);
        assert!(f.take_keys().is_empty());
    }
}
