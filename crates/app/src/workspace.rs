//! The workspace in the settings file, and the check for a floating window whose monitor is gone.

use anyplay_scopes::ScopeKind;
use anyplay_ui::model::Tab;
use anyplay_ui::shell::ViewState;
use anyplay_ui::workspace::{Away, DockSide, Group, Home, Place, Unit, Workspace};
use eframe::egui::{Rect, ViewportInfo, pos2, vec2};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

/// The words of the file. They must not change when a label does.
fn unit_word(unit: Unit) -> &'static str {
    match unit {
        Unit::Alarms => "alarms",
        // The word from before the transport was part of the unit.
        Unit::Playback => "timeline",
        Unit::Meters => "meters",
        Unit::Loudness => "loudness",
        Unit::Tab(Tab::File) => "file",
        Unit::Tab(Tab::Video) => "video",
        Unit::Tab(Tab::Audio) => "audio",
        Unit::Tab(Tab::Color) => "color",
        Unit::Tab(Tab::Metadata) => "metadata",
        Unit::Tab(Tab::Scopes) => "scopes",
        Unit::Tab(Tab::Captions) => "captions",
        Unit::Scope(ScopeKind::Waveform) => "waveform",
        Unit::Scope(ScopeKind::Parade) => "parade",
        Unit::Scope(ScopeKind::Vectorscope) => "vector",
        Unit::Scope(ScopeKind::Histogram) => "histogram",
    }
}

fn side_word(side: DockSide) -> &'static str {
    match side {
        DockSide::Left => "left",
        DockSide::Top => "top",
        DockSide::Right => "right",
        DockSide::Bottom => "bottom",
    }
}

fn unit_from(v: &Value) -> Option<Unit> {
    let word = v.as_str()?;
    Unit::ALL.into_iter().find(|u| unit_word(*u) == word)
}

fn units_from(v: Option<&Value>) -> Vec<Unit> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(unit_from).collect())
        .unwrap_or_default()
}

fn words(units: &[Unit]) -> Vec<&'static str> {
    units.iter().map(|u| unit_word(*u)).collect()
}

/// Larger than any desktop of monitors: a larger number in the file is damage, not a place.
const LIMIT: i64 = 65_536;

/// The largest side of a floating window, in points. The window system or the GPU driver can stop
/// the app at a larger one: many GPUs draw 16384 pixels at most, and a point can be 2 pixels.
const WINDOW_LIMIT: i64 = 8_192;

fn number(v: Option<&Value>, min: i64) -> Option<f32> {
    number_to(v, min, LIMIT)
}

fn number_to(v: Option<&Value>, min: i64, max: i64) -> Option<f32> {
    let n = v?.as_i64()?;
    (min..=max).contains(&n).then_some(n as f32)
}

fn pixels(size: Option<f32>) -> Option<i64> {
    size.filter(|s| s.is_finite() && *s >= 1.0)
        .map(|s| s.round() as i64)
}

/// `None` is the default layout, so a file from an operator who moved nothing stays as it was.
pub fn to_json(workspace: &Workspace) -> Option<Value> {
    if workspace.is_default() {
        return None;
    }
    let mut out = Map::new();
    for side in DockSide::ALL {
        let s = workspace.side(side);
        let groups: Vec<Value> = s
            .groups
            .iter()
            .map(|g| json!({"units": words(&g.units), "size": pixels(g.size)}))
            .collect();
        out.insert(
            side_word(side).into(),
            json!({"size": pixels(s.size), "groups": groups}),
        );
    }
    let away: Vec<Value> = workspace
        .away
        .iter()
        .map(|a| {
            let (state, rect) = match a.place {
                Place::Hidden => ("hidden", None),
                Place::Floating(r) => ("floating", r),
            };
            let rect = rect
                .filter(|r| r.is_finite())
                .map(|r| [r.left(), r.top(), r.width(), r.height()].map(|v| v.round() as i64));
            json!({
                "unit": unit_word(a.unit),
                "state": state,
                "rect": rect,
                "home": {
                    "side": side_word(a.home.side),
                    "group": a.home.index,
                    "with": words(&a.home.mates),
                    "at": a.home.at,
                },
            })
        })
        .collect();
    out.insert("away".into(), away.into());
    Some(out.into())
}

fn rect_from(v: Option<&Value>) -> Option<Rect> {
    let v = v?;
    let at = |i: usize| number(v.get(i), -LIMIT);
    let side = |i: usize| number_to(v.get(i), 1, WINDOW_LIMIT);
    let min = pos2(at(0)?, at(1)?);
    Some(Rect::from_min_size(min, vec2(side(2)?, side(3)?)))
}

fn away_from(v: &Value) -> Option<Away> {
    let place = match v.get("state")?.as_str()? {
        "hidden" => Place::Hidden,
        "floating" => Place::Floating(rect_from(v.get("rect"))),
        _ => return None,
    };
    let home = v.get("home");
    let index = |k: &str| {
        let n = home.and_then(|h| h.get(k)).and_then(Value::as_u64);
        n.and_then(|n| usize::try_from(n).ok()).unwrap_or(0)
    };
    let side = home
        .and_then(|h| h.get("side"))
        .and_then(Value::as_str)
        .and_then(|w| DockSide::ALL.into_iter().find(|s| side_word(*s) == w));
    Some(Away {
        unit: unit_from(v.get("unit")?)?,
        place,
        home: Home {
            side: side.unwrap_or(DockSide::Right),
            index: index("group"),
            mates: units_from(home.and_then(|h| h.get("with"))),
            at: index("at"),
        },
    })
}

/// The layout from the file. Anything damaged or missing goes to its default place.
pub fn from_json(v: Option<&Value>) -> Workspace {
    let Some(v) = v.filter(|v| v.is_object()) else {
        return Workspace::default();
    };
    let mut w = Workspace::empty();
    for side in DockSide::ALL {
        let Some(s) = v.get(side_word(side)) else {
            continue;
        };
        let to = w.side_mut(side);
        to.size = number(s.get("size"), 1);
        let groups = s.get("groups").and_then(Value::as_array);
        to.groups = groups
            .into_iter()
            .flatten()
            .map(|g| Group {
                size: number(g.get("size"), 1),
                ..Group::of(&units_from(g.get("units")))
            })
            .collect();
    }
    let away = v.get("away").and_then(Value::as_array);
    w.away = away.into_iter().flatten().filter_map(away_from).collect();
    w.normalize()
}

/// A monitor that restarts, or a display change, is off for a moment.
const LOST_AFTER: Duration = Duration::from_secs(2);

/// Finds the floating windows that are on no monitor.
#[derive(Default)]
pub struct LostWindows {
    since: Vec<(Unit, Instant)>,
}

impl LostWindows {
    /// Docks each unit whose window has been on no monitor for `LOST_AFTER`. `on_monitor` is
    /// `None` when the system does not say. Returns whether one docked, and if one is waiting.
    pub fn check(
        &mut self,
        view: &mut ViewState,
        now: Instant,
        on_monitor: impl Fn(Unit) -> Option<bool>,
    ) -> (bool, bool) {
        let floating = |u: Unit| view.workspace.is_floating(u);
        let lost: Vec<Unit> = Unit::ALL
            .into_iter()
            .filter(|u| floating(*u) && on_monitor(*u) == Some(false))
            .collect();
        self.since.retain(|(u, _)| lost.contains(u));
        let mut docked = false;
        for u in lost {
            match self.since.iter().find(|(s, _)| *s == u) {
                None => self.since.push((u, now)),
                Some((_, t)) if now.duration_since(*t) >= LOST_AFTER => {
                    docked |= view.workspace.dock(u);
                }
                Some(_) => {}
            }
        }
        (docked, !self.since.is_empty() && !docked)
    }
}

/// Whether a window is on a monitor now. A minimized window is on none and is not lost.
#[cfg(target_os = "macos")]
pub fn on_monitor(info: &ViewportInfo) -> Option<bool> {
    // winit reads `NSWindow.screen`, which is nil while the window is off every screen.
    (info.minimized == Some(false)).then_some(info.monitor_size.is_some())
}

#[cfg(windows)]
pub fn on_monitor(info: &ViewportInfo) -> Option<bool> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
    // winit gives the nearest monitor, also for a window on none, so ask the system.
    if info.minimized != Some(false) {
        return None;
    }
    let scale = info.native_pixels_per_point?;
    let r = info.outer_rect?;
    let r = RECT {
        left: (r.left() * scale) as i32,
        top: (r.top() * scale) as i32,
        right: (r.right() * scale) as i32,
        bottom: (r.bottom() * scale) as i32,
    };
    // SAFETY: `r` lives through the call, which only reads it.
    Some(!unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) }.is_null())
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn on_monitor(_info: &ViewportInfo) -> Option<bool> {
    None
}
