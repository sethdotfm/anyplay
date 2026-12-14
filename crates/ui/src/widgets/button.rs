use crate::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Default,
    Compact,
    Transport,
    TransportPlay,
    /// 64 px high with the label deciding the width, for the Empty state.
    Large,
}

/// Fixed width for the transport sizes, `None` when the label decides.
fn fixed_width(size: Size) -> Option<f32> {
    match size {
        Size::Transport => Some(theme::BUTTON_TRANSPORT_WIDTH),
        Size::TransportPlay => Some(theme::BUTTON_TRANSPORT_PLAY_WIDTH),
        Size::Default | Size::Compact | Size::Large => None,
    }
}

impl Size {
    pub fn height(self) -> f32 {
        match self {
            Size::Default => theme::BUTTON_HEIGHT,
            Size::Compact => theme::BUTTON_COMPACT_HEIGHT,
            Size::Transport | Size::TransportPlay | Size::Large => theme::BUTTON_TRANSPORT_HEIGHT,
        }
    }

    fn pad_x(self) -> f32 {
        match self {
            Size::Compact => theme::BUTTON_COMPACT_PAD_X,
            Size::Large => theme::S5,
            _ => theme::BUTTON_PAD_X,
        }
    }
}

/// Colors for one interaction state, from the DESIGN.md button states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub fill: Color32,
    pub border: Color32,
    pub text: Color32,
}

pub fn look(selected: bool, enabled: bool, hovered: bool, pressed: bool) -> Look {
    let base = Look {
        fill: theme::CONTROL,
        border: theme::DIVIDER,
        text: theme::TEXT_PRIMARY,
    };
    if !enabled {
        return Look {
            text: theme::TEXT_DISABLED,
            ..base
        };
    }
    let mut look = base;
    if selected {
        look.text = theme::SELECT_CYAN;
        look.border = theme::SELECT_CYAN;
    }
    if hovered || pressed {
        look.fill = theme::CONTROL_HOVER;
    }
    if pressed {
        look.border = theme::TEXT_PRIMARY;
    }
    look
}

pub struct Button<'a> {
    label: &'a str,
    size: Size,
    selected: bool,
    enabled: bool,
    key_hint: Option<&'a str>,
}

pub struct Outcome {
    pub response: Response,
    /// True on the frame the pointer goes down on the button, or Enter or Space goes down on a
    /// focused one. The operator sees the action in the same frame, not after release.
    pub pressed: bool,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            size: Size::Default,
            selected: false,
            enabled: true,
            key_hint: None,
        }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Key names for the hover text, for example from `labels::KEY_HOME`.
    pub fn key_hint(mut self, key_hint: &'a str) -> Self {
        self.key_hint = Some(key_hint);
        self
    }

    pub fn show(mut self, ui: &mut Ui) -> Outcome {
        // A disabled region disables every button in it.
        self.enabled &= ui.is_enabled();
        let token = theme::BUTTON;
        let font = super::font(&token);
        let probe = look(self.selected, self.enabled, false, false);
        let galley = ui
            .painter()
            .layout_no_wrap(self.label.to_owned(), font.clone(), probe.text);

        let width = fixed_width(self.size).unwrap_or(galley.size().x + 2.0 * self.size.pad_x());
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, self.size.height()), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.label));

        let hovered = self.enabled && response.hovered();
        let pointer_pressed =
            hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let key_pressed = self.enabled
            && response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        let held = self.enabled && response.is_pointer_button_down_on();

        let look = look(self.selected, self.enabled, hovered, held);
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::RADIUS_MD as u8);
        painter.rect_filled(rect, radius, look.fill);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, look.border),
            StrokeKind::Inside,
        );
        let galley = painter.layout_no_wrap(self.label.to_owned(), font, look.text);
        let pos = rect.center() - galley.size() / 2.0;
        painter.galley(pos, galley, look.text);

        if self.enabled && response.has_focus() {
            // Outside the button, so a 2 px offset needs a 2 px stroke centered 3 px out.
            let ring = rect.expand(3.0);
            ui.painter().with_clip_rect(ring.expand(2.0)).rect_stroke(
                ring,
                CornerRadius::same((theme::RADIUS_MD + 3.0) as u8),
                Stroke::new(2.0, theme::SELECT_CYAN),
                StrokeKind::Middle,
            );
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let response = match self.key_hint {
            Some(hint) => response.on_hover_text(hint),
            None => response,
        };
        Outcome {
            response,
            pressed: pointer_pressed || key_pressed,
        }
    }
}
