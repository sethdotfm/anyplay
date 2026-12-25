use anyplay_app::settings::{FILE_NAME, Persist, Store};
use anyplay_app::workspace::{LostWindows, from_json, to_json};
use anyplay_scopes::ScopeKind;
use anyplay_ui::model::Tab;
use anyplay_ui::shell::ViewState;
use anyplay_ui::workspace::{DockSide, Place, Target, Unit, Workspace};
use eframe::egui::{Rect, pos2, vec2};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const SCOPES: Unit = Unit::Tab(Tab::Scopes);
const FILE: Unit = Unit::Tab(Tab::File);

/// One unit in each kind of place, with sizes.
fn moved() -> Workspace {
    let mut w = Workspace::default();
    assert!(w.move_to(Unit::Playback, Target::Side(DockSide::Top)));
    assert!(w.move_to(Unit::Meters, Target::Side(DockSide::Bottom)));
    assert!(w.move_to(Unit::Loudness, Target::Side(DockSide::Left)));
    w.side_mut(DockSide::Bottom).size = Some(300.0);
    w.side_mut(DockSide::Left).groups[0].size = Some(410.0);
    let rect = Rect::from_min_size(pos2(-1200.0, 40.0), vec2(500.0, 400.0));
    assert!(w.send_away(SCOPES, Place::Floating(Some(rect))));
    assert!(w.send_away(FILE, Place::Hidden));
    w
}

#[test]
fn workspace_round_trips_through_json() {
    assert_eq!(to_json(&Workspace::default()), None);
    assert!(from_json(None).is_default());
    let w = moved();
    let v = to_json(&w).unwrap();
    let mut back = from_json(Some(&v));
    // The tab in front is not saved.
    for s in DockSide::ALL {
        for (g, old) in back.side_mut(s).groups.iter_mut().zip(&w.side(s).groups) {
            g.active = old.active;
        }
    }
    assert_eq!(back, w);
    // And back home, as if it was never closed.
    assert!(back.dock(SCOPES) && back.dock(FILE));
    let (side, _, at) = back.find(FILE).unwrap();
    assert_eq!((side, at), (DockSide::Right, 0));
}

#[test]
fn damaged_workspace_loses_no_unit() {
    let docked = |w: &Workspace| {
        for u in Unit::ALL {
            let places = usize::from(w.find(u).is_some()) + usize::from(w.place(u).is_some());
            // A scope with no place is in the SCOPES tab.
            let scope = matches!(u, Unit::Scope(_));
            assert!(places == 1 || scope && places == 0, "{u:?}");
        }
        assert!(w.find(Unit::Alarms).is_some() && w.find(Unit::Playback).is_some());
    };
    for v in [
        json!({}),
        json!({"left": 3, "away": "x"}),
        json!({"left": {"size": -4, "groups": [{"units": ["alarms", "alarms", "new_unit", 7]}]}}),
        json!({"away": [
            {"unit": "alarms", "state": "hidden"},
            {"unit": "timeline", "state": "floating", "rect": [0, 0, 10, 10]},
            {"unit": "meters", "state": "floating", "rect": [0, 0, 0, 1e99]},
            {"unit": "meters", "state": "hidden", "home": {"side": "up", "group": -1}},
        ]}),
        json!({"right": {"groups": [{"units": ["timeline", "scopes"], "size": 1e300}]}}),
    ] {
        docked(&from_json(Some(&v)));
    }
    // A word cut at any place in a real file.
    let text = to_json(&moved()).unwrap().to_string();
    for (i, _) in text.match_indices('"') {
        let broken = format!("{}\"?{}", &text[..i], &text[i + 1..]);
        if let Ok(v) = serde_json::from_str::<Value>(&broken) {
            docked(&from_json(Some(&v)));
        }
    }
}

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("anyplay-workspace-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A file as v0.2.0-rc.3 writes it.
const RC3: &str = r#"{
  "settings_version": 2, "play_on_open": true, "theme": "light", "scrub": "quality",
  "computers": {
    "mac": {"right_width": 620, "meter_height": 333, "audio_output": "out",
            "recent_files": ["/a.mov"], "live": {"last_camera": "cam", "cameras": {}}},
    "pc": {"right_width": 500}
  }
}"#;

#[test]
fn an_older_settings_file_opens_with_the_default_workspace() {
    let d = dir("rc3");
    let path = d.join(FILE_NAME);
    std::fs::write(&path, RC3).unwrap();
    let store = || Store::for_computer(path.clone(), "mac".into());
    let (mut p, memory) = Persist::new(Some(store()));
    assert!(from_json(p.settings.workspace.as_ref()).is_default());
    // The default layout is no change, so nothing is written.
    p.set_workspace(&Workspace::default(), &memory);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), RC3);

    p.set_workspace(&moved(), &memory);
    let (s, m) = store().load();
    assert_eq!(s.workspace, to_json(&moved()));
    assert!(s.play_on_open);
    assert_eq!((s.right_width, s.meter_height), (Some(620), Some(333)));
    assert_eq!(s.audio_output.as_deref(), Some("out"));
    assert_eq!(s.recent_files, ["/a.mov"]);
    assert_eq!(m.last_camera(), Some("cam"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn each_computer_keeps_its_own_workspace() {
    let d = dir("two");
    let path = d.join(FILE_NAME);
    std::fs::write(&path, RC3).unwrap();
    let store = |c: &str| Store::for_computer(path.clone(), c.into());
    let (mut mac, memory) = Persist::new(Some(store("mac")));
    mac.set_workspace(&moved(), &memory);
    assert_eq!(store("pc").load().0.workspace, None);
    let (mut pc, memory) = Persist::new(Some(store("pc")));
    let mut w = Workspace::default();
    w.send_away(Unit::Meters, Place::Hidden);
    pc.set_workspace(&w, &memory);
    assert_eq!(store("mac").load().0.workspace, to_json(&moved()));
    assert_eq!(store("pc").load().0.workspace, to_json(&w));
    // RESTORE DEFAULTS clears it.
    pc.set_workspace(&Workspace::default(), &memory);
    assert_eq!(store("pc").load().0.workspace, None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_window_on_no_monitor_docks_after_two_seconds() {
    let mut view = ViewState::default();
    view.workspace.send_away(SCOPES, Place::Floating(None));
    view.workspace
        .send_away(Unit::Meters, Place::Floating(None));
    let mut lost = LostWindows::default();
    let t = Instant::now();
    let after = |ms| t + Duration::from_millis(ms);
    let gone = |u: Unit| Some(u != SCOPES);
    assert_eq!(lost.check(&mut view, t, gone), (false, true));
    // A moment without a monitor is not a lost one, and it starts the wait again.
    assert_eq!(
        lost.check(&mut view, after(1900), |_| Some(true)),
        (false, false)
    );
    assert_eq!(lost.check(&mut view, after(2100), gone), (false, true));
    assert!(view.workspace.is_floating(SCOPES));
    assert!(lost.check(&mut view, after(4200), gone).0);
    assert!(!view.workspace.is_floating(SCOPES));
    assert!(view.workspace.is_floating(Unit::Meters));
    // A system that does not say keeps the window.
    let quiet = lost.check(&mut view, after(9000), |_| None);
    assert_eq!(quiet, (false, false));
}

#[test]
fn a_damaged_window_size_opens_at_the_default() {
    let place = |rect: Value| {
        let v = json!({"away": [{"unit": "scopes", "state": "floating", "rect": rect}]});
        from_json(Some(&v)).place(SCOPES)
    };
    // A window of 65535 pixels stopped the app at each start.
    for rect in [
        json!([0, 0, 65535, 400]),
        json!([0, 0, 500, 65535]),
        json!([0, 0, 8193, 400]),
    ] {
        assert_eq!(place(rect.clone()), Some(Place::Floating(None)), "{rect}");
    }
    let rect = Rect::from_min_size(pos2(-9000.0, 0.0), vec2(8192.0, 400.0));
    let largest = place(json!([-9000, 0, 8192, 400]));
    assert_eq!(largest, Some(Place::Floating(Some(rect))));
}

#[test]
fn a_scope_that_left_the_tab_is_saved() {
    let mut w = Workspace::default();
    let parade = Unit::Scope(ScopeKind::Parade);
    let vector = Unit::Scope(ScopeKind::Vectorscope);
    assert!(w.move_to(parade, Target::Side(DockSide::Left)));
    let rect = Rect::from_min_size(pos2(40.0, 40.0), vec2(560.0, 420.0));
    assert!(w.send_away(vector, Place::Floating(Some(rect))));
    let v = to_json(&w).unwrap();
    assert_eq!(v["away"][0]["unit"], "vector");
    let back = from_json(Some(&v));
    assert_eq!(back.find(parade).unwrap().0, DockSide::Left);
    assert_eq!(back.place(vector), Some(Place::Floating(Some(rect))));
    assert!(back.in_scopes_tab(ScopeKind::Waveform));
    // A file that hides a scope: it is in the tab.
    let hidden = json!({"away": [{"unit": "parade", "state": "hidden"}]});
    assert!(from_json(Some(&hidden)).in_scopes_tab(ScopeKind::Parade));
}

/// The unit was the TIMELINE alone when this word went into settings files.
#[test]
fn a_layout_with_the_timeline_word_keeps_its_place() {
    for (saved, side) in [
        ("top", DockSide::Top),
        ("bottom", DockSide::Bottom),
        ("left", DockSide::Bottom),
    ] {
        let v = json!({saved: {"groups": [{"units": ["timeline"], "size": null}]}});
        let w = from_json(Some(&v));
        assert_eq!(w.find(Unit::Playback).unwrap().0, side, "{saved}");
    }
    let mut w = Workspace::default();
    assert!(w.move_to(Unit::Playback, Target::Side(DockSide::Top)));
    let v = to_json(&w).unwrap();
    assert_eq!(v["top"]["groups"][0]["units"], json!(["timeline"]));
}
