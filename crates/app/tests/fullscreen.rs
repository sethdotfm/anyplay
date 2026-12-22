use anyplay_app::app::{fullscreen_commands, release_keys_on_fullscreen_change};
use anyplay_app::keys::{self, Binding, CMD_CTRL, NONE};
use eframe::egui::{self, Event, Key, RawInput, ViewportCommand, ViewportInfo, vec2};

#[test]
fn fullscreen_key_toggles_the_viewport() {
    // F, F11 and Cmd+Ctrl+F (macOS) mean fullscreen, and M is the meter overlay. The shell reads
    // them. On Windows Cmd+Ctrl+F would read Ctrl+F, so the table has it on macOS only.
    let t = keys::table();
    let hits = |key: Key, m| -> Vec<Binding> {
        t.iter()
            .filter(|(k, km, _)| *k == key && *km == m)
            .map(|(_, _, b)| b.clone())
            .collect()
    };
    let meaning = |key: Key, m| {
        let h = hits(key, m);
        assert_eq!(h.len(), 1, "{key:?}");
        h[0].clone()
    };
    assert_eq!(meaning(Key::F, NONE), Binding::Fullscreen);
    assert_eq!(meaning(Key::F11, NONE), Binding::Fullscreen);
    if cfg!(target_os = "macos") {
        assert_eq!(meaning(Key::F, CMD_CTRL), Binding::Fullscreen);
    } else {
        assert!(hits(Key::F, CMD_CTRL).is_empty());
    }
    assert_eq!(meaning(Key::M, NONE), Binding::MeterOverlay);

    // Entering drops the 1280x720 minimum first. Leaving restores it last.
    assert_eq!(
        fullscreen_commands(true),
        [
            ViewportCommand::MinInnerSize(vec2(0.0, 0.0)),
            ViewportCommand::Fullscreen(true)
        ]
    );
    assert_eq!(
        fullscreen_commands(false),
        [
            ViewportCommand::Fullscreen(false),
            ViewportCommand::MinInnerSize(vec2(1280.0, 720.0))
        ]
    );
}

fn pass(fullscreen: Option<bool>, events: Vec<Event>) -> RawInput {
    let mut raw = RawInput::default();
    raw.viewports.insert(
        raw.viewport_id,
        ViewportInfo {
            fullscreen,
            ..Default::default()
        },
    );
    raw.events = events;
    raw
}

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn released(raw: &RawInput) -> Vec<Key> {
    raw.events
        .iter()
        .filter_map(|e| match e {
            Event::Key {
                key,
                pressed: false,
                ..
            } => Some(*key),
            _ => None,
        })
        .collect()
}

#[test]
fn held_keys_release_when_fullscreen_changes() {
    let mut was = None;
    let mut raw = pass(Some(false), vec![]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, [Key::F]);
    assert!(
        released(&raw).is_empty(),
        "the first pass has nothing to compare"
    );

    // F entered fullscreen and macOS lost its key-up: the change releases it before new events.
    let mut raw = pass(Some(true), vec![press(Key::Space)]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, [Key::F]);
    assert_eq!(released(&raw), [Key::F]);
    assert_eq!(raw.events[1], press(Key::Space));

    let mut raw = pass(Some(true), vec![]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, [Key::F]);
    assert!(released(&raw).is_empty(), "no change, no release");

    // A pass without viewport info keeps the last state, so leaving still counts.
    let mut raw = pass(None, vec![]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, [Key::Escape]);
    assert!(released(&raw).is_empty());
    let mut raw = pass(Some(false), vec![]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, [Key::Escape]);
    assert_eq!(released(&raw), [Key::Escape]);

    // Through egui: with F still marked down, the next F press is a first press again.
    let ctx = egui::Context::default();
    let run = |raw: RawInput| {
        let mut first = false;
        let mut out = ctx.run_ui(raw, |ui| first = ui.input(|i| i.key_pressed(Key::F)));
        out.textures_delta.clear();
        first
    };
    assert!(run(pass(Some(false), vec![press(Key::F)])));
    let mut was = Some(false);
    let mut raw = pass(Some(true), vec![press(Key::F)]);
    release_keys_on_fullscreen_change(&mut was, &mut raw, ctx.input(|i| i.keys_down.clone()));
    assert!(run(raw), "the press after entering fullscreen toggles");
}
