//! The number keys jump through the file (SPEC 4.3). Alt keeps the channel keys of the meters.

use anyplay_app::keys::{self, ALT, Binding, NONE, SHIFT};
use anyplay_app::transport::{self, Cmd};
use anyplay_player::{Backend, Error as CoreError, Transport};
use eframe::egui::{self, Key, Modifiers};
use std::cell::RefCell;

const NUMBERS: [Key; 10] = [
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

fn key_event(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, typing: bool) -> Vec<Binding> {
    let mut out = Vec::new();
    let mut text = String::new();
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut o = ctx.run_ui(input, |ui| {
        out = keys::poll(ui.ctx());
        if typing {
            ui.text_edit_singleline(&mut text).request_focus();
        }
    });
    o.textures_delta.clear();
    out
}

#[derive(Default)]
struct FakeCore(RefCell<Vec<String>>);

impl Backend for FakeCore {
    fn command(&self, args: &[&str]) -> Result<(), CoreError> {
        self.0.borrow_mut().push(args.join(" "));
        Ok(())
    }
    fn set_property(&self, name: &str, value: &str) -> Result<(), CoreError> {
        self.0.borrow_mut().push(format!("set {name} {value}"));
        Ok(())
    }
    fn property_f64(&self, name: &str) -> Option<f64> {
        (name == "container-fps").then_some(25.0)
    }
}

#[test]
fn number_key_jumps_to_its_tenth_of_the_file() {
    for (n, key) in NUMBERS.into_iter().enumerate().skip(1) {
        // A fresh context for each key, because egui sees a held key as a repeat.
        let ctx = egui::Context::default();
        assert_eq!(
            frame(&ctx, vec![key_event(key, NONE)], false),
            vec![Binding::Jump(n)]
        );
        let Some(Cmd::SeekTo(s)) = keys::jump_cmd(n, 120.0, false) else {
            panic!("key {n} gives no seek");
        };
        assert!((s - 12.0 * n as f64).abs() < 1e-9, "{n}: {s}");
    }
    // The seek goes out as one exact seek to that time.
    let core = FakeCore::default();
    let mut t = Transport::new();
    t.file_loaded(&core);
    let cmd = keys::jump_cmd(5, 100.0, false).unwrap();
    transport::apply(&mut t, &core, cmd, 0.0).unwrap();
    assert!(
        core.0.borrow().iter().any(|l| l.starts_with("seek 49.9")),
        "{:?}",
        core.0.borrow()
    );
}

#[test]
fn zero_key_jumps_to_the_first_frame() {
    let ctx = egui::Context::default();
    assert_eq!(
        frame(&ctx, vec![key_event(Key::Num0, NONE)], false),
        vec![Binding::Jump(0)]
    );
    assert_eq!(keys::jump_cmd(0, 120.0, false), Some(Cmd::Restart));
    let core = FakeCore::default();
    let mut t = Transport::new();
    t.file_loaded(&core);
    transport::apply(&mut t, &core, Cmd::Restart, 0.0).unwrap();
    assert!(core.0.borrow().iter().any(|l| l == "seek 0 absolute+exact"));
}

#[test]
fn number_jump_keeps_the_play_state() {
    let core = FakeCore::default();
    let mut t = Transport::new();
    t.file_loaded(&core);
    // A forward play at 2x goes on after the jump.
    transport::apply(&mut t, &core, Cmd::Play, 0.0).unwrap();
    transport::apply(&mut t, &core, Cmd::SetSpeed(2.0), 0.1).unwrap();
    for n in [3, 0] {
        let cmd = keys::jump_cmd(n, 60.0, false).unwrap();
        transport::apply(&mut t, &core, cmd, 1.0).unwrap();
        let st = transport::state_of(&t, 0.0, 60.0);
        assert_eq!((st.playing, st.speed), (true, 2.0), "key {n}");
    }
    // A pause stays paused.
    transport::apply(&mut t, &core, Cmd::Pause, 2.0).unwrap();
    transport::apply(&mut t, &core, keys::jump_cmd(7, 60.0, false).unwrap(), 3.0).unwrap();
    assert!(!transport::state_of(&t, 0.0, 60.0).playing);
    assert_eq!(core.last_set("pause").as_deref(), Some("yes"));
}

impl FakeCore {
    fn last_set(&self, name: &str) -> Option<String> {
        let p = format!("set {name} ");
        self.0
            .borrow()
            .iter()
            .rev()
            .find_map(|l| l.strip_prefix(&p).map(str::to_string))
    }
}

#[test]
fn alt_number_solos_the_channel() {
    // The app leaves Alt+number to the meters, which read it. The table names each one.
    for (i, k) in NUMBERS.into_iter().enumerate() {
        let ctx = egui::Context::default();
        assert!(
            frame(&ctx, vec![key_event(k, ALT)], false).is_empty(),
            "{k:?}"
        );
        let channel = if i == 0 { 10 } else { i };
        assert!(
            keys::table()
                .iter()
                .any(|(tk, m, b)| *tk == k && *m == ALT && *b == Binding::Channel(channel)),
            "{k:?}"
        );
    }
}

#[test]
fn shift_zero_resets_the_zoom() {
    // The picture reads Shift+0, so the app takes no jump from it.
    let ctx = egui::Context::default();
    assert!(frame(&ctx, vec![key_event(Key::Num0, SHIFT)], false).is_empty());
    assert!(
        keys::table()
            .iter()
            .any(|(k, m, b)| *k == Key::Num0 && *m == SHIFT && *b == Binding::ResetZoom)
    );
}

#[test]
fn number_keys_do_nothing_on_live_input() {
    for n in 0..=9 {
        assert_eq!(keys::jump_cmd(n, 120.0, true), None, "{n}");
        // A file that reports no duration has nowhere to go either.
        assert_eq!(keys::jump_cmd(n, 0.0, false), None, "{n}");
        assert_eq!(keys::jump_cmd(n, f64::NAN, false), None, "{n}");
    }
}

#[test]
fn number_keys_do_nothing_while_typing() {
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, vec![], true);
    }
    assert!(ctx.egui_wants_keyboard_input());
    for k in NUMBERS {
        assert!(
            frame(&ctx, vec![key_event(k, NONE)], true).is_empty(),
            "{k:?}"
        );
    }
}
