//! The keyboard map of SPEC 4.3, 7.3 and 7.5. One table, so a test can check that each key
//! has one meaning.

use crate::transport::Cmd;
use anyplay_ui::action::Action;
use anyplay_ui::focus::Focus;
use anyplay_ui::model::ShortcutRow;
use eframe::egui::{self, Key, Modifiers};

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    Action(Action),
    Transport(Cmd),
    /// Alt+1 to Alt+9 and Alt+0 act on channels 1 to 10. The meters panel reads them itself,
    /// because the action depends on the selected mode, which is view state.
    Channel(usize),
    /// 1 to 9 go to 10% to 90% of the file, and 0 to the first frame. The value is the tenth.
    Jump(usize),
    /// Shift+0: the picture goes back to fit. The picture control reads it, because the zoom
    /// is view state.
    ResetZoom,
    /// A: the next alpha view. The picture control reads it, because it shows only for a track
    /// with alpha and knows the current view.
    AlphaView,
    /// F, F11 and Cmd+Ctrl+F toggle fullscreen, and Escape leaves it. The shell reads them,
    /// because it knows if the window is fullscreen and if a field has the keyboard.
    Fullscreen,
    /// M hides or shows the meter overlay of fullscreen. The shell reads it.
    MeterOverlay,
    /// G shows or hides the safe frames. The guides panel reads it, because the picture state
    /// decides if they can show.
    Guides,
    /// S shows or hides the scope overlay. The overlay reads it, for the same reason.
    ScopeOverlay,
    /// E and P turn false color and peaking on and off. The view aid panel reads them.
    FalseColor,
    Peaking,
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
    use Binding::{Action as A, Channel, Jump, Transport as T};
    let mut t = vec![
        (Key::Space, NONE, T(Cmd::Toggle)),
        (Key::L, NONE, T(Cmd::ShuttleForward)),
        (Key::K, NONE, T(Cmd::Pause)),
        (Key::J, NONE, T(Cmd::PlayBackward)),
        (Key::ArrowRight, NONE, T(Cmd::StepForward)),
        (Key::ArrowLeft, NONE, T(Cmd::StepBack)),
        (Key::Home, NONE, T(Cmd::GoToStart)),
        (Key::End, NONE, T(Cmd::GoToEnd)),
        (Key::Enter, NONE, T(Cmd::Restart)),
        (Key::O, CMD, A(Action::OpenFileDialog)),
        (Key::O, CMD_SHIFT, A(Action::OpenCamera)),
        // Cmd+W closes the window. CLOSE on the top bar closes only the file.
        (Key::W, CMD, A(Action::Exit)),
        (Key::N, CMD, A(Action::NewWindow)),
        (Key::Q, CMD, A(Action::QuitAll)),
        (Key::Comma, CMD, A(Action::OpenSettings)),
        (Key::Slash, CMD, A(Action::ToggleShortcuts)),
        (Key::F1, NONE, A(Action::OpenHelp)),
        (Key::A, NONE, Binding::AlphaView),
        (Key::F, NONE, Binding::Fullscreen),
        (Key::F11, NONE, Binding::Fullscreen),
        (Key::M, NONE, Binding::MeterOverlay),
        (Key::G, NONE, Binding::Guides),
        (Key::S, NONE, Binding::ScopeOverlay),
        (Key::E, NONE, Binding::FalseColor),
        (Key::P, NONE, Binding::Peaking),
        (Key::I, NONE, A(Action::MarkIn)),
        (Key::O, NONE, A(Action::MarkOut)),
        (Key::I, ALT, A(Action::ClearIn)),
        (Key::O, ALT, A(Action::ClearOut)),
        (Key::X, NONE, A(Action::ClearRange)),
        (Key::L, SHIFT, A(Action::ToggleLoop)),
        // Captions: file mode only; the session does nothing with them in live mode.
        (Key::C, NONE, A(Action::ToggleCaptions)),
        (Key::C, SHIFT, A(Action::NextCaptionTrack)),
        // The next audio track: file mode with two or more tracks; the session refuses the rest.
        (Key::T, NONE, A(Action::NextAudioTrack)),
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
    for (i, k) in numbers.into_iter().enumerate() {
        // Key 0 is the tenth 0 (the first frame) and channel 10, as it sits after 9 on the row.
        t.push((k, NONE, Jump((i + 1) % 10)));
        t.push((k, ALT, Channel(i + 1)));
    }
    t.push((Key::Num0, SHIFT, Binding::ResetZoom));
    // Cmd+Ctrl+F is the macOS fullscreen key; on Windows it would read Ctrl+F, which does nothing.
    if cfg!(target_os = "macos") {
        t.push((Key::F, CMD_CTRL, Binding::Fullscreen));
    }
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
        Key::Enter => l::KEY_RETURN,
        Key::O => l::KEY_O,
        Key::W => l::KEY_W,
        Key::A => l::KEY_A,
        Key::I => l::KEY_I,
        Key::X => l::KEY_X,
        Key::N => l::KEY_N,
        Key::Q => l::KEY_Q,
        Key::Comma => l::KEY_COMMA,
        Key::Slash => l::KEY_SLASH,
        Key::F => l::KEY_F,
        Key::F1 => l::KEY_F1,
        Key::F11 => l::KEY_F11,
        Key::M => l::KEY_M,
        Key::G => l::KEY_G,
        Key::C => l::KEY_C,
        Key::T => l::KEY_T,
        Key::S => l::KEY_S,
        Key::E => l::KEY_E,
        Key::P => l::KEY_P,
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
    // On Windows `command` is Ctrl, so Ctrl shows once.
    if mods.ctrl && cfg!(target_os = "macos") {
        parts.push(l::KEY_CTRL.to_owned());
    }
    if mods.alt {
        let alt = if cfg!(target_os = "macos") {
            l::KEY_OPTION
        } else {
            l::KEY_ALT
        };
        parts.push(alt.to_owned());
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
            Cmd::Toggle => l::PAUSE_OR_PLAY,
            Cmd::ShuttleForward => l::PLAY_FORWARD,
            Cmd::Pause => l::PAUSE,
            Cmd::PlayBackward => l::PLAY_BACKWARD,
            Cmd::StepForward => l::STEP_FORWARD,
            Cmd::StepBack => l::STEP_BACK,
            Cmd::GoToStart => l::GO_TO_START,
            Cmd::GoToEnd => l::GO_TO_END,
            Cmd::Restart => l::GO_TO_FIRST_FRAME,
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
            Action::OpenHelp => l::HELP,
            Action::MarkIn => l::SET_IN,
            Action::MarkOut => l::SET_OUT,
            Action::ClearIn => l::RESET_IN,
            Action::ClearOut => l::RESET_OUT,
            Action::ClearRange => l::RESET_RANGE,
            Action::ToggleLoop => l::LOOP,
            Action::ToggleCaptions => l::SHOW_OR_HIDE_CAPTIONS,
            Action::NextCaptionTrack => l::NEXT_CAPTION_TRACK,
            Action::NextAudioTrack => l::NEXT_AUDIO_TRACK,
            _ => "",
        },
        Binding::Channel(n) => return l::channel_key(*n),
        Binding::Jump(0) => l::GO_TO_FIRST_FRAME,
        Binding::Jump(n) => return l::jump_key(*n * 10),
        Binding::ResetZoom => l::RESET_ZOOM,
        Binding::AlphaView => l::ALPHA_VIEW,
        Binding::Fullscreen => l::FULLSCREEN,
        Binding::MeterOverlay => l::METER_OVERLAY,
        Binding::Guides => l::SAFE_FRAMES,
        Binding::ScopeOverlay => l::SCOPES_OVERLAY,
        Binding::FalseColor => l::FALSE_COLOR,
        Binding::Peaking => l::PEAKING,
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

/// The command for a number key: the tenth `n` of the file, or the first frame for 0. Live
/// input and a file with no duration have no place to go.
pub fn jump_cmd(n: usize, duration: f64, live: bool) -> Option<Cmd> {
    if live || !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    Some(match n {
        0 => Cmd::Restart,
        n => Cmd::SeekTo(duration * n as f64 / 10.0),
    })
}

/// The bindings pressed in this frame, in order. Keys that the app handles are consumed. While
/// the operator types in a text field (the FIND field), plain keys do nothing and only the
/// Cmd/Ctrl shortcuts work. Another control that has the focus takes only the keys of
/// `Focus::keeps`.
pub fn poll(ctx: &egui::Context) -> Vec<Binding> {
    let focus = Focus::of(ctx);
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
                    | Binding::ResetZoom
                    | Binding::AlphaView
                    | Binding::Fullscreen
                    | Binding::MeterOverlay
                    | Binding::Guides
                    | Binding::ScopeOverlay
                    | Binding::FalseColor
                    | Binding::Peaking
            ) {
                continue;
            }
            if focus.keeps(key, *m) {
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
