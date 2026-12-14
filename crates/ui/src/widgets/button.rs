use crate::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

/// A drawn symbol that replaces the label. The label stays the accessible name and the hover text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Stop,
    Backward,
    StepForward,
    StepBack,
    ToStart,
    ToEnd,
}

impl Icon {
    /// Polygons in a 24 x 24 box around the center. Right-pointing shapes are mirrored for the left.
    fn polygons(self) -> Vec<Vec<(f32, f32)>> {
        let tri_r = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x + w, 0.0)];
        let tri_l = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x - w, 0.0)];
        let bar = |x: f32| vec![(x, -7.0), (x + 2.0, -7.0), (x + 2.0, 7.0), (x, 7.0)];
        match self {
            Icon::Play => vec![tri_r(-5.0, 13.0)],
            Icon::Stop => vec![vec![(-6.0, -6.0), (6.0, -6.0), (6.0, 6.0), (-6.0, 6.0)]],
            Icon::Backward => vec![tri_l(0.0, 9.0), tri_l(9.0, 9.0)],
            Icon::StepForward => vec![tri_r(-8.0, 12.0), bar(6.0)],
            Icon::StepBack => vec![tri_l(8.0, 12.0), bar(-8.0)],
            Icon::ToStart => vec![bar(-9.0), tri_l(8.0, 13.0)],
            Icon::ToEnd => vec![bar(7.0), tri_r(-8.0, 13.0)],
        }
    }
}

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
    icon: Option<Icon>,
    width: Option<f32>,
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
            icon: None,
            width: None,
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

    /// Overrides the width, for buttons that share a row equally.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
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

        let width = self
            .width
            .or(fixed_width(self.size))
            .unwrap_or(galley.size().x + 2.0 * self.size.pad_x());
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
        if let Some(icon) = self.icon {
            for points in icon.polygons() {
                let points = points
                    .into_iter()
                    .map(|(x, y)| rect.center() + egui::vec2(x, y))
                    .collect();
                painter.add(egui::Shape::convex_polygon(points, look.text, Stroke::NONE));
            }
        } else {
            let galley = painter.layout_no_wrap(self.label.to_owned(), font, look.text);
            let pos = rect.center() - galley.size() / 2.0;
            painter.galley(pos, galley, look.text);
        }

        if self.enabled && response.has_focus() {
            super::focus_ring(ui, rect);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let response = match (self.key_hint, self.icon) {
            // An icon has no text, so the hover text names it too.
            (Some(hint), Some(_)) => response.on_hover_text(format!("{} ({hint})", self.label)),
            (Some(hint), None) => response.on_hover_text(hint),
            (None, Some(_)) => response.on_hover_text(self.label),
            (None, None) => response,
        };
        Outcome {
            response,
            pressed: pointer_pressed || key_pressed,
        }
    }
}
