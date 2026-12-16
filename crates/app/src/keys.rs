//! The keyboard map of SPEC 4.3, 7.3 and 7.5. One table, so a test can check that each key
//! has one meaning.

use crate::transport::Cmd;
use anyplay_ui::action::Action;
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
    /// F, F11 and Cmd+Ctrl+F toggle fullscreen, and Escape leaves it. The shell reads them,
    /// because it knows if the window is fullscreen and if a field has the keyboard.
    Fullscreen,
    /// M hides or shows the meter overlay of fullscreen. The shell reads it.
    MeterOverlay,
}

pub const NONE: Modifiers = Modifiers::NONE;
pub const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};
pub const ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::NONE
};
/// Cmd+Ctrl+F, the macOS fullscreen key.
pub const CMD_CTRL: Modifiers = Modifiers {
    command: true,
    ctrl: true,
    mac_cmd: true,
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
        (Key::W, CMD, A(Action::Close)),
        (Key::A, NONE, Binding::AlphaView),
        (Key::F, NONE, Binding::Fullscreen),
        (Key::F11, NONE, Binding::Fullscreen),
        (Key::F, CMD_CTRL, Binding::Fullscreen),
        (Key::M, NONE, Binding::MeterOverlay),
        (Key::I, NONE, A(Action::MarkIn)),
        (Key::O, NONE, A(Action::MarkOut)),
        (Key::I, ALT, A(Action::ClearIn)),
        (Key::O, ALT, A(Action::ClearOut)),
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
            if matches!(
                b,
                Binding::Channel(_)
                    | Binding::AlphaView
                    | Binding::Fullscreen
                    | Binding::MeterOverlay
            ) {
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
