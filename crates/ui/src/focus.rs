//! Who gets a key: the player, or the control that has the keyboard focus (SPEC 4.3).

use egui::{Context, Key, Modifiers};

/// A text field has the focus, so plain keys are text. A button that has it after the Tab key
/// does not count.
pub fn typing(ctx: &Context) -> bool {
    has_keyboard(ctx) && ctx.text_edit_focused()
}

/// The main window keeps its focused control while a floating window has the keyboard. The keys
/// that it gets then come from the floating window (`dock::take_keys`).
fn has_keyboard(ctx: &Context) -> bool {
    ctx.input(|i| i.focused)
}

/// The focus of one frame, for a loop over the input, where the context is locked.
#[derive(Clone, Copy)]
pub struct Focus {
    typing: bool,
    widget: bool,
}

impl Focus {
    pub fn of(ctx: &Context) -> Self {
        Self {
            typing: typing(ctx),
            widget: has_keyboard(ctx) && ctx.memory(|m| m.focused()).is_some(),
        }
    }

    /// The key is for the control, not for the player. Space and Enter press a button, and the
    /// arrows move a fader.
    pub fn keeps(self, key: Key, modifiers: Modifiers) -> bool {
        let own = matches!(
            key,
            Key::Space | Key::Enter | Key::ArrowLeft | Key::ArrowRight
        );
        !modifiers.command && (self.typing || self.widget && own)
    }

    pub fn typing(self) -> bool {
        self.typing
    }
}
