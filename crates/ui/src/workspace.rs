//! The workspace: where each unit is (docs/design/workspace-panels.md). Pure data and geometry,
//! with no egui state, so the tests can reach every layout.

use crate::labels;
use crate::model::Tab;
use crate::panels::{meters, scopes_tab};
use crate::shell::{self, Regions, clamp_right_width};
use crate::theme;
use anyplay_scopes::ScopeKind;
use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// A part of the window that the operator can move. The picture, the top bar and the fact strip are
/// not units: they keep their place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Alarms,
    /// The timeline (the input bar in live mode) and the transport band, as one.
    Playback,
    Meters,
    Loudness,
    Tab(Tab),
    /// A scope that left the SCOPES tab. A scope with no place here is in the tab.
    Scope(ScopeKind),
}

impl Unit {
    pub const ALL: [Unit; 15] = [
        Unit::Alarms,
        Unit::Playback,
        Unit::Meters,
        Unit::Loudness,
        Unit::Tab(Tab::File),
        Unit::Tab(Tab::Video),
        Unit::Tab(Tab::Audio),
        Unit::Tab(Tab::Color),
        Unit::Tab(Tab::Metadata),
        Unit::Tab(Tab::Scopes),
        Unit::Scope(ScopeKind::Waveform),
        Unit::Scope(ScopeKind::Parade),
        Unit::Scope(ScopeKind::Vectorscope),
        Unit::Scope(ScopeKind::Histogram),
        Unit::Tab(Tab::Captions),
    ];

    /// The operator must always see the alarms and a playhead, so these stay docked in the main
    /// window, alone in their group.
    pub fn always_shown(self) -> bool {
        matches!(self, Unit::Alarms | Unit::Playback)
    }

    pub fn label(self) -> &'static str {
        match self {
            Unit::Alarms => labels::UNIT_ALARMS,
            Unit::Playback => labels::UNIT_PLAYBACK,
            Unit::Meters => labels::METER_OVERLAY,
            Unit::Loudness => labels::LOUDNESS,
            Unit::Tab(t) => t.label(),
            Unit::Scope(k) => scopes_tab::kind_label(k),
        }
    }

    /// The smallest size at which the unit still reads, without a tab strip.
    pub fn min_size(self) -> Vec2 {
        match self {
            Unit::Alarms => vec2(theme::ALARM_SIDEBAR_WIDTH, 120.0),
            // As wide as the transport needs for one row.
            Unit::Playback => vec2(theme::LEFT_COLUMN_MIN_WIDTH, PLAYBACK_HEIGHT),
            Unit::Meters => vec2(
                NARROW_MIN,
                meters::section_height(theme::METER_BAR_MIN_HEIGHT),
            ),
            Unit::Loudness => vec2(NARROW_MIN, theme::LOUDNESS_SECTION_HEIGHT),
            Unit::Tab(_) => vec2(
                theme::RIGHT_COLUMN_MIN_WIDTH,
                theme::TABS_CONTENT_DRAG_MIN_HEIGHT + 2.0 * theme::SPACE_2,
            ),
            Unit::Scope(_) => vec2(
                NARROW_MIN,
                scopes_tab::CELL_MIN_HEIGHT + 2.0 * theme::SPACE_4,
            ),
        }
    }
}

/// The least width of METERS and LOUDNESS. The loudness cells need it.
pub const NARROW_MIN: f32 = 360.0;
pub const PLAYBACK_HEIGHT: f32 = theme::TIMELINE_BAND_HEIGHT + theme::TRANSPORT_BAND_HEIGHT;
/// The picture never gets smaller than this for a unit.
pub const PICTURE_MIN: Vec2 = vec2(320.0, 180.0);

/// The side of the picture that a unit is docked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DockSide {
    Left,
    Top,
    Right,
    Bottom,
}

impl DockSide {
    pub const ALL: [DockSide; 4] = [
        DockSide::Left,
        DockSide::Top,
        DockSide::Right,
        DockSide::Bottom,
    ];

    /// Left and right stack their groups from top to bottom. Top and bottom put them side by side.
    pub fn is_column(self) -> bool {
        matches!(self, DockSide::Left | DockSide::Right)
    }
}

/// Units that share one place. With two or more, or with a readout tab, it has a tab strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub units: Vec<Unit>,
    /// Index into `units`. Not saved: a window starts on the first, as it always did.
    pub active: usize,
    /// Pixels along the stack, as the operator dragged it. `None` shares the spare room.
    pub size: Option<f32>,
}

impl Group {
    pub fn of(units: &[Unit]) -> Self {
        Self {
            units: units.to_vec(),
            active: 0,
            size: None,
        }
    }

    pub fn active_unit(&self) -> Option<Unit> {
        self.units.get(self.active).copied()
    }

    pub fn has_strip(&self) -> bool {
        has_strip(&self.units)
    }

    fn always_shown(&self) -> bool {
        self.units.iter().any(|u| u.always_shown())
    }
}

pub fn has_strip(units: &[Unit]) -> bool {
    units.len() > 1 || matches!(units, [Unit::Tab(_)])
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub groups: Vec<Group>,
    /// The width of a column or the height of a row, as the operator dragged it. The right column
    /// keeps its own in `ViewState::right_width`, which is older than the workspace.
    pub size: Option<f32>,
}

/// Where a unit that is not docked goes when it comes back.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub side: DockSide,
    pub index: usize,
    /// The units that shared its group, also those that left before it. It joins the group that
    /// has the most of them.
    pub mates: Vec<Unit>,
    /// Its place in the strip with all of them.
    pub at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Hidden,
    /// In its own OS window. The rect is in screen points: the outer corner and the inner size.
    /// `None` lets the OS choose.
    Floating(Option<Rect>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Away {
    pub unit: Unit,
    pub place: Place,
    pub home: Home,
}

/// Where a dragged unit would go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Into the strip of a group, before the tab `at`.
    Into {
        side: DockSide,
        group: usize,
        at: usize,
    },
    /// A group of its own, before group `index`.
    Beside {
        side: DockSide,
        index: usize,
    },
    /// A group of its own at the end of a side.
    Side(DockSide),
    /// A scope goes back into the SCOPES tab.
    Scopes,
    Float,
}

/// Where every unit is. Each unit is in exactly one place; `normalize` keeps that true for a
/// layout from a file. A later version with two timelines gives `Unit` a number, and only
/// `normalize` counts them.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    /// In the order of `DockSide::ALL`.
    sides: [Side; 4],
    pub away: Vec<Away>,
}

impl Default for Workspace {
    fn default() -> Self {
        let side = |groups: &[&[Unit]]| Side {
            groups: groups.iter().map(|g| Group::of(g)).collect(),
            size: None,
        };
        Self {
            sides: [
                side(&[&[Unit::Alarms]]),
                side(&[]),
                side(&[&[Unit::Meters], &[Unit::Loudness], &Tab::ALL.map(Unit::Tab)]),
                side(&[&[Unit::Playback]]),
            ],
            away: Vec::new(),
        }
    }
}

impl Workspace {
    pub fn empty() -> Self {
        Self {
            sides: Default::default(),
            away: Vec::new(),
        }
    }

    pub fn side(&self, side: DockSide) -> &Side {
        &self.sides[side as usize]
    }

    pub fn side_mut(&mut self, side: DockSide) -> &mut Side {
        &mut self.sides[side as usize]
    }

    /// The side, the group and the place in the strip of a docked unit.
    pub fn find(&self, unit: Unit) -> Option<(DockSide, usize, usize)> {
        DockSide::ALL.into_iter().find_map(|s| {
            self.side(s)
                .groups
                .iter()
                .enumerate()
                .find_map(|(g, group)| {
                    let at = group.units.iter().position(|u| *u == unit)?;
                    Some((s, g, at))
                })
        })
    }

    pub fn place(&self, unit: Unit) -> Option<Place> {
        self.away.iter().find(|a| a.unit == unit).map(|a| a.place)
    }

    pub fn is_floating(&self, unit: Unit) -> bool {
        matches!(self.place(unit), Some(Place::Floating(_)))
    }

    /// The unit shows now in a windowed main window: in its own window, or docked and in front.
    pub fn is_visible(&self, unit: Unit) -> bool {
        self.is_floating(unit) || self.is_in_front(unit)
    }

    pub fn is_in_front(&self, unit: Unit) -> bool {
        self.find(unit)
            .is_some_and(|(s, g, at)| self.side(s).groups[g].active == at)
    }

    /// The operator moved, sized or hid something.
    pub fn is_default(&self) -> bool {
        let d = Workspace::default();
        self.away.is_empty()
            && self.sides.iter().zip(&d.sides).all(|(a, b)| {
                a.size == b.size
                    && a.groups.len() == b.groups.len()
                    && a.groups
                        .iter()
                        .zip(&b.groups)
                        .all(|(a, b)| a.units == b.units && a.size == b.size)
            })
    }

    pub fn in_scopes_tab(&self, kind: ScopeKind) -> bool {
        let unit = Unit::Scope(kind);
        self.find(unit).is_none() && self.place(unit).is_none()
    }

    /// Brings a docked unit to the front of its group.
    pub fn activate(&mut self, unit: Unit) {
        if let Some((s, g, at)) = self.find(unit) {
            self.side_mut(s).groups[g].active = at;
        }
    }

    /// Makes the unit visible wherever it is: a hidden unit docks again, a docked one comes to
    /// the front, and a floating one stays. Returns whether the unit moved.
    pub fn reveal(&mut self, unit: Unit) -> bool {
        let moved = self.place(unit) == Some(Place::Hidden);
        if moved {
            self.dock(unit);
        }
        self.activate(unit);
        moved
    }

    /// The units of a group with those that left it, in the order of the full strip.
    fn roster(&self, group: &Group) -> Vec<Unit> {
        let mut left: Vec<&Away> = self
            .away
            .iter()
            .filter(|a| !matches!(a.unit, Unit::Scope(_)))
            .filter(|a| a.home.mates.iter().any(|m| group.units.contains(m)))
            .collect();
        // `at` counts in the full strip, so from the front each lands on its own place.
        left.sort_by_key(|a| a.home.at);
        let mut all = group.units.clone();
        for a in left {
            all.insert(a.home.at.min(all.len()), a.unit);
        }
        all
    }

    /// Takes a unit out of its group. The group goes when it is empty.
    fn take(&mut self, unit: Unit) -> Option<Home> {
        let (side, index, at) = self.find(unit)?;
        let mut mates = self.roster(&self.side(side).groups[index]);
        let home_at = mates.iter().position(|u| *u == unit).unwrap_or(at);
        mates.retain(|u| *u != unit);
        let groups = &mut self.side_mut(side).groups;
        let group = &mut groups[index];
        group.units.remove(at);
        if at < group.active || group.active == group.units.len() {
            group.active = group.active.saturating_sub(1);
        }
        if group.units.is_empty() {
            groups.remove(index);
        }
        Some(Home {
            side,
            index,
            mates,
            at: home_at,
        })
    }

    /// Hides a unit or gives it its own window. PLAYBACK and the alarms refuse.
    pub fn send_away(&mut self, unit: Unit, place: Place) -> bool {
        // The names in the SCOPES tab turn a scope off.
        let hidden_scope = matches!(unit, Unit::Scope(_)) && place == Place::Hidden;
        if unit.always_shown() || hidden_scope {
            return false;
        }
        if let Some(a) = self.away.iter_mut().find(|a| a.unit == unit) {
            let changed = a.place != place;
            a.place = place;
            return changed;
        }
        let home = match (self.take(unit), unit) {
            (Some(home), _) => home,
            // Out of the SCOPES tab, which it goes back to.
            (None, Unit::Scope(_)) => Home {
                side: DockSide::Right,
                index: 0,
                mates: Vec::new(),
                at: 0,
            },
            (None, _) => return false,
        };
        self.away.push(Away { unit, place, home });
        true
    }

    /// Puts a hidden or floating unit back where it was. A scope goes back into the SCOPES tab,
    /// also from a place beside the picture.
    pub fn dock(&mut self, unit: Unit) -> bool {
        if let Unit::Scope(_) = unit {
            let out = self.find(unit).is_some() || self.place(unit).is_some();
            self.leave(unit);
            self.drop_empty_sizes();
            return out;
        }
        let Some(i) = self.away.iter().position(|a| a.unit == unit) else {
            return false;
        };
        let home = self.away.remove(i).home;
        let with = |s: DockSide, g: usize| {
            let units = &self.side(s).groups[g].units;
            units.iter().filter(|u| home.mates.contains(u)).count()
        };
        let mate = home
            .mates
            .iter()
            .filter_map(|m| self.find(*m))
            .map(|(s, g, _)| (s, g))
            .max_by_key(|(s, g)| with(*s, *g));
        match mate {
            Some((s, g)) => {
                // Behind the mates that were before it and are still there.
                let units = &self.side(s).groups[g].units;
                let before = &home.mates[..home.at.min(home.mates.len())];
                let at = units
                    .iter()
                    .rposition(|u| before.contains(u))
                    .map_or(0, |i| i + 1);
                self.insert_into(s, g, at, unit);
            }
            None => {
                let groups = &mut self.side_mut(home.side).groups;
                groups.insert(home.index.min(groups.len()), Group::of(&[unit]));
            }
        }
        true
    }

    /// The unit in front stays in front.
    fn insert_into(&mut self, side: DockSide, group: usize, at: usize, unit: Unit) {
        let g = &mut self.side_mut(side).groups[group];
        let at = at.min(g.units.len());
        g.units.insert(at, unit);
        if at <= g.active && g.units.len() > 1 {
            g.active += 1;
        }
    }

    /// Whether the unit may go there at all. `Arranged::fits` says if there is room.
    pub fn allows(&self, unit: Unit, target: Target) -> bool {
        let side_ok = |side: DockSide| unit != Unit::Playback || !side.is_column();
        match target {
            Target::Float => !unit.always_shown(),
            Target::Scopes => matches!(unit, Unit::Scope(_)),
            Target::Side(side) => side_ok(side),
            Target::Beside { side, index } => {
                side_ok(side) && index <= self.side(side).groups.len()
            }
            Target::Into { side, group, .. } => {
                !unit.always_shown()
                    && self
                        .side(side)
                        .groups
                        .get(group)
                        .is_some_and(|g| !g.always_shown())
            }
        }
    }

    /// Moves a unit to `target`, in front. Returns whether anything changed. The indexes of the
    /// target are those before the move.
    pub fn move_to(&mut self, unit: Unit, target: Target) -> bool {
        if !self.allows(unit, target) {
            return false;
        }
        let before = self.clone();
        let from = self.find(unit);
        match target {
            Target::Float => {
                return !self.is_floating(unit) && self.send_away(unit, Place::Floating(None));
            }
            Target::Scopes => return self.dock(unit),
            Target::Into { side, group, at } => {
                let mut at = at;
                // A group of one that goes into itself stays as it is.
                if from.is_some_and(|(s, g, _)| (s, g) == (side, group)) {
                    if from.is_some_and(|(_, _, old)| old < at) {
                        at -= 1;
                    }
                    let units = &mut self.side_mut(side).groups[group].units;
                    units.retain(|u| *u != unit);
                    let at = at.min(units.len());
                    units.insert(at, unit);
                } else {
                    let mate = self.side(side).groups[group].units[0];
                    self.leave(unit);
                    // The group may have a new index now.
                    if let Some((s, g, _)) = self.find(mate) {
                        self.insert_into(s, g, at, unit);
                    }
                }
            }
            Target::Side(side) => {
                self.leave(unit);
                self.side_mut(side).groups.push(Group::of(&[unit]));
            }
            Target::Beside { side, index } => {
                let alone = from.is_some_and(|(s, g, _)| {
                    s == side && g < index && self.side(s).groups[g].units.len() == 1
                });
                self.leave(unit);
                let groups = &mut self.side_mut(side).groups;
                let index = (index - usize::from(alone)).min(groups.len());
                groups.insert(index, Group::of(&[unit]));
            }
        }
        self.activate(unit);
        self.drop_empty_sizes();
        *self != before
    }

    fn leave(&mut self, unit: Unit) {
        self.take(unit);
        self.away.retain(|a| a.unit != unit);
    }

    /// A side with no unit forgets its size, so the next unit there starts at the default.
    fn drop_empty_sizes(&mut self) {
        for s in &mut self.sides {
            if s.groups.is_empty() {
                s.size = None;
            }
        }
    }

    /// Repairs a layout from a file: each unit is in one place, PLAYBACK and the alarms are
    /// docked and alone, and a unit that the file does not name goes to its default place.
    pub fn normalize(mut self) -> Self {
        let mut seen: Vec<Unit> = Vec::new();
        let mut first = |u: &Unit| {
            let new = !seen.contains(u);
            if new {
                seen.push(*u);
            }
            new
        };
        let old = DockSide::ALL.map(|s| std::mem::take(&mut self.side_mut(s).groups));
        for (side, groups) in DockSide::ALL.into_iter().zip(old) {
            for mut g in groups {
                g.units.retain(&mut first);
                // Taken out here, they get a group of their own.
                let shown: Vec<Unit> = g
                    .units
                    .iter()
                    .copied()
                    .filter(|u| u.always_shown())
                    .collect();
                g.units.retain(|u| !u.always_shown());
                for u in shown {
                    let to = if u == Unit::Playback && side.is_column() {
                        DockSide::Bottom
                    } else {
                        side
                    };
                    self.side_mut(to).groups.push(Group {
                        size: g.size.filter(|_| g.units.is_empty()),
                        ..Group::of(&[u])
                    });
                }
                if !g.units.is_empty() {
                    g.active = 0;
                    self.side_mut(side).groups.push(g);
                }
            }
        }
        self.away.retain(|a| {
            // A hidden scope is one that is in the SCOPES tab and off.
            let hidden_scope = matches!(a.unit, Unit::Scope(_)) && a.place == Place::Hidden;
            !a.unit.always_shown() && !hidden_scope && first(&a.unit)
        });
        for unit in Unit::ALL {
            if !seen.contains(&unit) && !matches!(unit, Unit::Scope(_)) {
                self.add_missing(unit);
            }
        }
        self.drop_empty_sizes();
        self
    }

    /// The default place of a unit that the layout does not have, such as a tab of a newer version.
    fn add_missing(&mut self, unit: Unit) {
        let tabs = |g: &Group| g.units.iter().filter(|u| matches!(u, Unit::Tab(_))).count();
        if let Unit::Tab(_) = unit {
            let most = DockSide::ALL
                .into_iter()
                .flat_map(|s| {
                    let groups = self.side(s).groups.iter().enumerate();
                    groups.map(move |(i, g)| (tabs(g), s, i))
                })
                .filter(|(n, ..)| *n > 0)
                .max_by_key(|(n, ..)| *n);
            if let Some((_, s, g)) = most {
                self.side_mut(s).groups[g].units.push(unit);
                return;
            }
        }
        let (side, index) = match unit {
            Unit::Alarms => (DockSide::Left, 0),
            Unit::Playback => (DockSide::Bottom, 0),
            Unit::Meters => (DockSide::Right, 0),
            Unit::Loudness => (DockSide::Right, 1),
            Unit::Tab(_) | Unit::Scope(_) => (DockSide::Right, usize::MAX),
        };
        let groups = &mut self.side_mut(side).groups;
        groups.insert(index.min(groups.len()), Group::of(&[unit]));
    }
}

/// A docked group on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub side: DockSide,
    /// Index in its side.
    pub index: usize,
    pub rect: Rect,
    pub units: Vec<Unit>,
    pub active: usize,
    /// The operator can drag its far edge.
    pub resizable: bool,
}

/// The workspace laid out in one window.
#[derive(Clone, Debug, PartialEq)]
pub struct Arranged {
    pub regions: Regions,
    pub groups: Vec<Placed>,
    /// The area of each side, in the order of `DockSide::ALL`, without PLAYBACK. Empty sides
    /// have no area.
    pub sides: [Rect; 4],
    /// Every unit and the picture have their minimum size.
    pub fits: bool,
}

impl Arranged {
    pub fn side(&self, side: DockSide) -> Rect {
        self.sides[side as usize]
    }

    pub fn group_of(&self, unit: Unit) -> Option<&Placed> {
        self.groups.iter().find(|g| g.units.contains(&unit))
    }
}

/// What one group needs along its stack.
#[derive(Clone, Copy, Debug)]
struct Need {
    /// The least that the operator can drag it to.
    min: f32,
    /// The least before spare room is shared. Not below `min`.
    share_min: f32,
    /// It takes no spare room and has no drag edge.
    fixed: bool,
    /// It takes spare room only when no other group does.
    shy: bool,
    set: Option<f32>,
}

fn need(group: &Group, column: bool, meter_height: Option<f32>) -> Need {
    let along = |v: Vec2| if column { v.y } else { v.x };
    let strip = if group.has_strip() && column {
        theme::TAB_H
    } else {
        0.0
    };
    let min = group
        .units
        .iter()
        .map(|u| along(u.min_size()))
        .fold(0.0, f32::max)
        + strip;
    let has_tab = group.units.iter().any(|u| matches!(u, Unit::Tab(_)));
    let share_min = if column && has_tab {
        min.max(shell::TABS_MIN_HEIGHT)
    } else {
        min
    };
    let meters = column && group.units.contains(&Unit::Meters);
    Need {
        min,
        share_min,
        fixed: column && matches!(group.units[..], [Unit::Loudness]),
        shy: !column && matches!(group.units[..], [Unit::Alarms]),
        set: if meters { meter_height } else { group.size },
    }
}

/// What the last group keeps in a window that is too small, before the others shrink too.
const LAST_FLOOR: f32 = 2.0 * theme::TAB_H;

/// Splits `room` between the groups. The last group that can stretch takes what is left, so the
/// stack always fills its side. `fits` is false when a group is under its minimum.
fn split(room: f32, needs: &[Need]) -> (Vec<f32>, bool) {
    let room = room.max(0.0);
    let Some(last) = needs
        .iter()
        .rposition(|n| !n.fixed && !n.shy)
        .or_else(|| needs.iter().rposition(|n| !n.fixed))
        .or(needs.len().checked_sub(1))
    else {
        return (Vec::new(), true);
    };
    let mins: f32 = needs.iter().map(|n| n.min).sum();
    if mins > room + 0.5 {
        // Too small for the layout. The last group gives first, down to its strip and a row, then
        // all shrink alike, so no unit goes to nothing.
        let floor = needs[last].min.min(LAST_FLOOR);
        let others = mins - needs[last].min;
        let left = (room - others).max(floor * (room / (others + floor)).min(1.0));
        let scale = if others > 0.0 {
            (room - left) / others
        } else {
            1.0
        };
        let mut sizes: Vec<f32> = needs.iter().map(|n| n.min * scale).collect();
        sizes[last] = left;
        return (sizes, false);
    }
    let shares: f32 = needs.iter().map(|n| n.share_min).sum();
    let takers = needs
        .iter()
        .enumerate()
        .filter(|(i, n)| *i == last || (!n.fixed && !n.shy))
        .count() as f32;
    let spare = (room - shares).max(0.0) / takers;
    // With no room for every `share_min` they all come down toward `min` alike.
    let ease = if shares > mins {
        ((room - mins) / (shares - mins)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut left = room;
    let mut below: f32 = mins;
    let mut sizes = vec![0.0; needs.len()];
    for (i, n) in needs.iter().enumerate() {
        below -= n.min;
        if i == last {
            continue;
        }
        let share = n.min + (n.share_min - n.min) * ease;
        // What the others still need stays free: the ones below, and the last one if it is above.
        let keep = below + if i > last { needs[last].min } else { 0.0 };
        let max = (left - keep).max(n.min);
        let size = match n.set.filter(|s| s.is_finite()) {
            Some(s) if !n.fixed => s.clamp(n.min, max),
            _ if n.fixed => n.min,
            _ if n.shy => share.min(max),
            _ => (share + spare).min(max),
        };
        sizes[i] = size;
        left -= size;
    }
    sizes[last] = left.max(0.0);
    (sizes, true)
}

/// Lays the workspace out in `window`. From the outside in: the right column, PLAYBACK, the bottom
/// row, the top row, the left column. The rest is the picture.
pub fn arrange(
    window: Rect,
    workspace: &Workspace,
    right_width: Option<f32>,
    meter_height: Option<f32>,
) -> Arranged {
    let mut fits = true;
    let mut groups = Vec::new();
    let nothing = Rect::from_min_size(window.min, Vec2::ZERO);
    let mut sides = [nothing; 4];

    let top_bar = Rect::from_min_size(window.min, vec2(window.width(), theme::TOP_BAR_HEIGHT));
    let fact_strip = Rect::from_min_size(
        top_bar.left_bottom(),
        vec2(window.width(), theme::FACT_STRIP_HEIGHT),
    );
    let mut rest = Rect::from_min_max(fact_strip.left_bottom(), window.max);

    // PLAYBACK is a band of its own across the full width, not one of the row's groups.
    let docked = |side: DockSide| -> Vec<(usize, &Group)> {
        let all = workspace.side(side).groups.iter().enumerate();
        all.filter(|(_, g)| g.units != [Unit::Playback]).collect()
    };
    let across = |side: DockSide| {
        docked(side)
            .iter()
            .flat_map(|(_, g)| {
                let strip = if g.has_strip() && !side.is_column() {
                    theme::TAB_H
                } else {
                    0.0
                };
                g.units.iter().map(move |u| {
                    let m = u.min_size();
                    if side.is_column() { m.x } else { m.y + strip }
                })
            })
            .fold(0.0, f32::max)
    };

    let right = if docked(DockSide::Right).is_empty() {
        Rect::from_min_max(rest.right_top(), rest.max)
    } else {
        // A column of alarms alone is as narrow as on the left.
        let min = across(DockSide::Right);
        let width = if min < NARROW_MIN {
            min.min(rest.width())
        } else {
            clamp_right_width(
                right_width.unwrap_or(theme::RIGHT_COLUMN_WIDTH),
                rest.width(),
            )
        };
        Rect::from_min_max(pos2(rest.right() - width, rest.top()), rest.max)
    };
    rest.max.x = right.left();

    // The timeline is the row next to the picture at both docks, so what opens from it goes over
    // the picture, and the transport keeps to the window edge.
    let on_top = workspace
        .find(Unit::Playback)
        .is_some_and(|(s, ..)| s == DockSide::Top);
    let mut cut = |height: f32| {
        if on_top {
            let y = (rest.top() + height).min(rest.bottom());
            let band = Rect::from_min_max(rest.min, pos2(rest.right(), y));
            rest.min.y = band.bottom();
            band
        } else {
            let y = (rest.bottom() - height).max(rest.top());
            let band = Rect::from_min_max(pos2(rest.left(), y), rest.max);
            rest.max.y = band.top();
            band
        }
    };
    // From the window edge inward.
    let transport = cut(theme::TRANSPORT_BAND_HEIGHT);
    let timeline = cut(theme::TIMELINE_BAND_HEIGHT);

    // The thickness of a side: the size the operator dragged, else the minimum, and never so much
    // that the picture and the side across go under theirs.
    let thickness = |side: DockSide, room: f32, across_min: f32, picture: f32| {
        let min = across(side);
        let max = (room - across_min - picture).max(min);
        let size = workspace
            .side(side)
            .size
            .filter(|s| s.is_finite())
            .unwrap_or(min);
        size.clamp(min, max).min(room.max(0.0))
    };
    let mut bottom_h = thickness(
        DockSide::Bottom,
        rest.height(),
        across(DockSide::Top),
        PICTURE_MIN.y,
    );
    let mut top_h = thickness(DockSide::Top, rest.height() - bottom_h, 0.0, PICTURE_MIN.y);
    // In a window that is too small the picture gives up half of its minimum, then the rows shrink.
    let rows = (rest.height() - PICTURE_MIN.y / 2.0).max(0.0);
    if bottom_h + top_h > rows {
        let scale = rows / (bottom_h + top_h);
        bottom_h *= scale;
        top_h *= scale;
        fits = false;
    }
    let bottom = Rect::from_min_max(pos2(rest.left(), rest.bottom() - bottom_h), rest.max);
    rest.max.y = bottom.top();
    let top = Rect::from_min_max(rest.min, pos2(rest.right(), rest.top() + top_h));
    rest.min.y = top.bottom();
    let left_w = thickness(DockSide::Left, rest.width(), 0.0, PICTURE_MIN.x)
        .min((rest.width() - PICTURE_MIN.x / 2.0).max(0.0));
    let left = Rect::from_min_max(rest.min, pos2(rest.left() + left_w, rest.bottom()));
    rest.min.x = left.right();
    let picture = rest;
    fits &= picture.width() >= PICTURE_MIN.x - 0.5 && picture.height() >= PICTURE_MIN.y - 0.5;

    for side in DockSide::ALL {
        let list = docked(side);
        if list.is_empty() {
            continue;
        }
        let area = match side {
            DockSide::Left => left,
            DockSide::Top => top,
            DockSide::Right => right,
            DockSide::Bottom => bottom,
        };
        sides[side as usize] = area;
        let column = side.is_column();
        let needs: Vec<Need> = list
            .iter()
            .map(|(_, g)| need(g, column, meter_height))
            .collect();
        let room = if column { area.height() } else { area.width() };
        let (sizes, ok) = split(room, &needs);
        fits &= ok;
        let mut from = area.min;
        for (n, ((index, g), size)) in list.iter().zip(&sizes).enumerate() {
            let to = if column {
                pos2(area.right(), from.y + size)
            } else {
                pos2(from.x + size, area.bottom())
            };
            groups.push(Placed {
                side,
                index: *index,
                rect: Rect::from_min_max(from, to),
                units: g.units.clone(),
                active: g.active,
                resizable: !needs[n].fixed && needs[n + 1..].iter().any(|n| !n.fixed),
            });
            from = if column {
                pos2(area.left(), to.y)
            } else {
                pos2(to.x, area.top())
            };
        }
    }

    let rect_of = |unit: Unit| {
        groups
            .iter()
            .find(|g: &&Placed| g.units.contains(&unit))
            .map_or(nothing, |g| g.rect)
    };
    let tabs = groups
        .iter()
        .find(|g| g.units.iter().any(|u| matches!(u, Unit::Tab(_))))
        .map_or(nothing, |g| g.rect);
    let regions = Regions {
        top_bar,
        fact_strip,
        alarms: rect_of(Unit::Alarms),
        picture,
        timeline,
        transport,
        right,
        meters: rect_of(Unit::Meters),
        loudness: rect_of(Unit::Loudness),
        tabs,
    };
    Arranged {
        regions,
        groups,
        sides,
        fits,
    }
}

/// The part of the picture along each edge that docks on that side.
const EDGE_PART: f32 = 0.25;
/// The part of a group at each end that puts a unit beside it, not into it.
const BESIDE_PART: f32 = 0.25;

/// What the pointer is over, for a drag of `unit`. `None` is no change.
pub fn target_at(
    workspace: &Workspace,
    arranged: &Arranged,
    window: Rect,
    unit: Unit,
    pointer: Pos2,
) -> Option<Target> {
    let target = pick(workspace, arranged, window, unit, pointer)?;
    workspace.allows(unit, target).then_some(target)
}

fn pick(
    workspace: &Workspace,
    arranged: &Arranged,
    window: Rect,
    unit: Unit,
    p: Pos2,
) -> Option<Target> {
    let r = &arranged.regions;
    if !window.contains(p) {
        return Some(Target::Float);
    }
    if unit == Unit::Playback {
        // Only two places, so the whole window height picks one.
        let middle = (r.fact_strip.bottom() + window.bottom()) / 2.0;
        let side = if p.y < middle {
            DockSide::Top
        } else {
            DockSide::Bottom
        };
        return workspace
            .find(unit)
            .is_none_or(|(s, ..)| s != side)
            .then_some(Target::Side(side));
    }
    if let Some(g) = arranged.groups.iter().find(|g| g.rect.contains(p)) {
        return over_group(workspace, g, unit, p);
    }
    if r.picture.contains(p) {
        let x = (p.x - r.picture.left()) / r.picture.width().max(1.0);
        let y = (p.y - r.picture.top()) / r.picture.height().max(1.0);
        let edges = [
            (x, DockSide::Left),
            (y, DockSide::Top),
            (1.0 - x, DockSide::Right),
            (1.0 - y, DockSide::Bottom),
        ];
        let (d, side) = edges.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        return Some(if d < EDGE_PART {
            Target::Side(side)
        } else {
            Target::Float
        });
    }
    if r.playback().contains(p) {
        return Some(Target::Side(workspace.find(Unit::Playback)?.0));
    }
    None
}

fn over_group(workspace: &Workspace, g: &Placed, unit: Unit, p: Pos2) -> Option<Target> {
    let into = |at: usize| Target::Into {
        side: g.side,
        group: g.index,
        at,
    };
    let own = g.units.contains(&unit);
    let can_join = workspace.allows(unit, into(0));
    if can_join && has_strip(&g.units) && p.y < g.rect.top() + theme::TAB_H + theme::SPACE_2 {
        let x = (p.x - g.rect.left()) / g.rect.width().max(1.0);
        let at = (x * g.units.len() as f32).round().max(0.0) as usize;
        return Some(into(at.min(g.units.len())));
    }
    let along = if g.side.is_column() {
        (p.y - g.rect.top()) / g.rect.height().max(1.0)
    } else {
        (p.x - g.rect.left()) / g.rect.width().max(1.0)
    };
    let edge = if can_join { BESIDE_PART } else { 0.5 };
    let scopes = g.units.get(g.active) == Some(&Unit::Tab(Tab::Scopes));
    if scopes && matches!(unit, Unit::Scope(_)) {
        // The ends still put it before or after the group. A scope that is in the tab has its grip
        // near the start, so a small slip there must not take it out.
        let out = workspace.find(unit).is_some() || workspace.place(unit).is_some();
        return Some(if along >= 1.0 - BESIDE_PART {
            Target::Beside {
                side: g.side,
                index: g.index + 1,
            }
        } else if along < BESIDE_PART && out {
            Target::Beside {
                side: g.side,
                index: g.index,
            }
        } else {
            Target::Scopes
        });
    }
    let beside = if along < edge {
        Some(g.index)
    } else if along >= 1.0 - edge {
        Some(g.index + 1)
    } else {
        None
    };
    match beside {
        // Beside itself is where it is.
        Some(_) if own && g.units.len() == 1 => None,
        Some(index) => Some(Target::Beside {
            side: g.side,
            index,
        }),
        None if own => None,
        None => Some(into(g.units.len())),
    }
}
