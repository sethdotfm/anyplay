use anyplay_app::app::fullscreen_commands;
use anyplay_app::keys::{self, Binding, CMD_CTRL, NONE};
use eframe::egui::{Key, ViewportCommand, vec2};

#[test]
fn fullscreen_key_toggles_the_viewport() {
    // F, F11 and Cmd+Ctrl+F all mean fullscreen, and M is the meter overlay. The shell reads them.
    let t = keys::table();
    let meaning = |key: Key, m| {
        let hits: Vec<_> = t
            .iter()
            .filter(|(k, km, _)| *k == key && *km == m)
            .map(|(_, _, b)| b.clone())
            .collect();
        assert_eq!(hits.len(), 1, "{key:?}");
        hits[0].clone()
    };
    assert_eq!(meaning(Key::F, NONE), Binding::Fullscreen);
    assert_eq!(meaning(Key::F11, NONE), Binding::Fullscreen);
    assert_eq!(meaning(Key::F, CMD_CTRL), Binding::Fullscreen);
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
