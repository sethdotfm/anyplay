//! The keyboard map of SPEC 4.3, 7.3 and 7.5. One table, so a test can check that each key
//! has one meaning.

use crate::transport::Cmd;
use anyplay_ui::action::Action;
use anyplay_ui::model::ShortcutRow;
use eframe::egui::{self, Key, Modifiers};

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    Action(Action),
    Transport(Cmd),
    /// Keys 1 to 9 and 0 act on channels 1 to 10. The meters panel reads them itself, because
    /// the action depends on the selected mode, which is view state.
    Channel(usize),
    /// A: the next alpha view. The picture control reads it, because it shows only for a track
    /// with alpha and knows the current view.
    AlphaView,
}

pub const NONE: Modifiers = Modifiers::NONE;
pub const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};
pub const CMD: Modifiers = Modifiers::COMMAND;
pub const CMD_SHIFT: Modifiers = Modifiers {
    command: true,
    shift: true,
    ..Modifiers::NONE
};

/// Every key of the spec.
pub fn table() -> Vec<(Key, Modifiers, Binding)> {
    use Binding::{Action as A, Channel, Transport as T};
    let mut t = vec![
        (Key::Space, NONE, T(Cmd::Toggle)),
        (Key::L, NONE, T(Cmd::ShuttleForward)),
        (Key::K, NONE, T(Cmd::Stop)),
        (Key::J, NONE, T(Cmd::PlayBackward)),
        (Key::ArrowRight, NONE, T(Cmd::StepForward)),
        (Key::ArrowLeft, NONE, T(Cmd::StepBack)),
        (Key::Home, NONE, T(Cmd::GoToStart)),
        (Key::End, NONE, T(Cmd::GoToEnd)),
        (Key::O, CMD, A(Action::OpenFileDialog)),
        (Key::O, CMD_SHIFT, A(Action::OpenCamera)),
        // Cmd+W closes the window. CLOSE on the top bar closes only the file.
        (Key::W, CMD, A(Action::Exit)),
        (Key::N, CMD, A(Action::NewWindow)),
        (Key::Q, CMD, A(Action::QuitAll)),
        (Key::Comma, CMD, A(Action::OpenSettings)),
        (Key::Slash, CMD, A(Action::ToggleShortcuts)),
        (Key::A, NONE, Binding::AlphaView),
        (Key::I, NONE, A(Action::MarkIn)),
        (Key::O, NONE, A(Action::MarkOut)),
        (Key::X, NONE, A(Action::ClearRange)),
        (Key::L, SHIFT, A(Action::ToggleLoop)),
    ];
    let numbers = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
        Key::Num0,
    ];
    t.extend(
        numbers
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, NONE, Channel(i + 1))),
    );
    t
}

/// The name of a key for the shortcuts panel.
fn key_name(key: Key) -> String {
    use anyplay_ui::labels as l;
    let name = match key {
        Key::Space => l::KEY_SPACE,
        Key::L => l::KEY_L,
        Key::K => l::KEY_K,
        Key::J => l::KEY_J,
        Key::ArrowRight => l::KEY_RIGHT,
        Key::ArrowLeft => l::KEY_LEFT,
        Key::Home => l::KEY_HOME,
        Key::End => l::KEY_END,
        Key::O => l::KEY_O,
        Key::W => l::KEY_W,
        Key::A => l::KEY_A,
        Key::I => l::KEY_I,
        Key::X => l::KEY_X,
        Key::N => l::KEY_N,
        Key::Q => l::KEY_Q,
        Key::Comma => l::KEY_COMMA,
        Key::Slash => l::KEY_SLASH,
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::Num0 => "0",
        // A key with no name here shows the egui name, and the table test fails on it.
        other => return format!("{other:?}"),
    };
    name.to_owned()
}

/// A key with its modifiers, for example "Cmd+W" ("Ctrl+W" on Windows).
pub fn key_text(key: Key, mods: Modifiers) -> String {
    use anyplay_ui::labels as l;
    let mut parts = Vec::new();
    if mods.command {
        parts.push(l::modifier().to_owned());
    }
    if mods.shift {
        parts.push(l::KEY_SHIFT.to_owned());
    }
    parts.push(key_name(key));
    parts.join("+")
}

/// What a binding does, as a label. An empty text means that the entry has no description, and
/// the test of the shortcuts panel fails on it.
fn what(binding: &Binding) -> String {
    use anyplay_ui::labels as l;
    let label = match binding {
        Binding::Transport(cmd) => match cmd {
            Cmd::Toggle => l::PLAY_OR_STOP,
            Cmd::ShuttleForward => l::PLAY_FORWARD,
            Cmd::Stop => l::STOP,
            Cmd::PlayBackward => l::PLAY_BACKWARD,
            Cmd::StepForward => l::STEP_FORWARD,
            Cmd::StepBack => l::STEP_BACK,
            Cmd::GoToStart => l::GO_TO_START,
            Cmd::GoToEnd => l::GO_TO_END,
            _ => "",
        },
        Binding::Action(action) => match action {
            Action::OpenFileDialog => l::OPEN_FILE,
            Action::OpenCamera => l::OPEN_CAMERA,
            Action::Exit => l::CLOSE_WINDOW,
            Action::NewWindow => l::NEW_WINDOW,
            Action::QuitAll => l::CLOSE_ALL_WINDOWS,
            Action::OpenSettings => l::SETTINGS,
            Action::ToggleShortcuts => l::SHORTCUTS,
            Action::MarkIn => l::SET_IN,
            Action::MarkOut => l::SET_OUT,
            Action::ClearRange => l::RESET_RANGE,
            Action::ToggleLoop => l::LOOP,
            _ => "",
        },
        Binding::Channel(n) => return l::channel_key(*n),
        Binding::AlphaView => l::ALPHA_VIEW,
    };
    label.to_owned()
}

/// The rows of the shortcuts panel: one for each entry of `table`, in its order.
pub fn shortcut_rows() -> Vec<ShortcutRow> {
    table()
        .into_iter()
        .map(|(key, mods, binding)| ShortcutRow {
            what: what(&binding),
            keys: key_text(key, mods),
        })
        .collect()
}

/// Keys that repeat while held: frame steps. The others act once per press.
fn repeats(b: &Binding) -> bool {
    matches!(b, Binding::Transport(Cmd::StepForward | Cmd::StepBack))
}

/// The bindings pressed in this frame, in order. Keys that the app handles are consumed, so a
/// focused button does not also act on Space. While the operator types in a text field
/// (the FIND field), plain keys do nothing and only the Cmd/Ctrl shortcuts work.
pub fn poll(ctx: &egui::Context) -> Vec<Binding> {
    let typing = ctx.egui_wants_keyboard_input();
    let table = table();
    let mut out = Vec::new();
    ctx.input_mut(|input| {
        let events: Vec<_> = input.events.clone();
        for ev in events {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = ev
            else {
                continue;
            };
            // Cmd+Shift+O also matches Cmd+O logically, so the entry with most modifiers wins.
            let Some((_, m, b)) = table
                .iter()
                .filter(|(k, m, _)| *k == key && modifiers.matches_logically(*m))
                .max_by_key(|(_, m, _)| u8::from(m.command) + u8::from(m.shift) + u8::from(m.alt))
            else {
                continue;
            };
            if matches!(b, Binding::Channel(_) | Binding::AlphaView) {
                continue;
            }
            if typing && !m.command {
                continue;
            }
            input.consume_key(*m, key);
            if repeat && !repeats(b) {
                continue;
            }
            out.push(b.clone());
        }
    });
    out
}
