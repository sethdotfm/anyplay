use super::Elide;
use crate::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2,
};

/// A drawn symbol that replaces the label. The label stays the accessible name and the hover text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Backward,
    Forward,
    StepForward,
    StepBack,
    ToStart,
}

impl Icon {
    /// Polygons in a 24 x 24 box around the center. Right-pointing shapes are mirrored for the left.
    fn polygons(self) -> Vec<Vec<(f32, f32)>> {
        let tri_r = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x + w, 0.0)];
        let tri_l = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x - w, 0.0)];
        let bar = |x: f32| vec![(x, -7.0), (x + 2.0, -7.0), (x + 2.0, 7.0), (x, 7.0)];
        match self {
            Icon::Play => vec![tri_r(-5.0, 13.0)],
            Icon::Pause => vec![bar(-6.0), bar(4.0)],
            Icon::Backward => vec![tri_l(0.0, 9.0), tri_l(9.0, 9.0)],
            Icon::Forward => vec![tri_r(-9.0, 9.0), tri_r(0.0, 9.0)],
            Icon::StepForward => vec![tri_r(-8.0, 12.0), bar(6.0)],
            Icon::StepBack => vec![tri_l(8.0, 12.0), bar(-8.0)],
            Icon::ToStart => vec![bar(-9.0), tri_l(8.0, 13.0)],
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
            Size::Compact => theme::CONTROL_H,
            Size::Transport | Size::TransportPlay | Size::Large => theme::AP_TRANSPORT_H,
        }
    }

    pub fn pad_x(self) -> f32 {
        match self {
            Size::Compact => theme::BUTTON_COMPACT_PAD_X,
            Size::Large => theme::SPACE_8,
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
        fill: theme::SURFACE_CONTROL,
        border: theme::EDGE,
        text: theme::TEXT,
    };
    if !enabled {
        return Look {
            text: theme::TEXT_DISABLED,
            ..base
        };
    }
    let mut look = base;
    // A latched control shows a value, not a choice to act on, so it is neutral and never the accent.
    if selected {
        look = Look {
            fill: theme::LATCH,
            border: theme::LATCH,
            text: theme::TEXT_ON_LATCH,
        };
    }
    if (hovered || pressed) && !selected {
        look.fill = theme::SURFACE_HOVER;
    }
    if pressed {
        look.border = theme::TEXT;
    }
    look
}

pub struct Button<'a> {
    label: &'a str,
    size: Size,
    selected: bool,
    current: bool,
    enabled: bool,
    key_hint: Option<&'a str>,
    icon: Option<Icon>,
    width: Option<f32>,
    elide: Elide,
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
            current: false,
            enabled: true,
            key_hint: None,
            icon: None,
            width: None,
            elide: Elide::End,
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

    /// The selected tab: white text and a 2 px white line, no fill change.
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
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

    /// Where the label is cut when it does not fit a fixed width. File and device names use `Middle`.
    pub fn elide(mut self, elide: Elide) -> Self {
        self.elide = elide;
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

    fn look(&self, hovered: bool, pressed: bool) -> Look {
        let mut look = look(self.selected, self.enabled, hovered, pressed);
        if self.current && self.enabled {
            look.text = theme::CURRENT;
        }
        look
    }

    pub fn show(mut self, ui: &mut Ui) -> Outcome {
        // A disabled region disables every button in it.
        self.enabled &= ui.is_enabled();
        let token = theme::BUTTON;
        let probe = self.look(false, false);
        let galley =
            ui.painter()
                .layout_no_wrap(self.label.to_owned(), super::font(&token), probe.text);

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

        let look = self.look(hovered, held);
        let text_area = width - 2.0 * self.size.pad_x();
        let cut = self.icon.is_none() && galley.size().x > text_area;
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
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
            let galley = super::elide(ui, self.label, &token, look.text, text_area, self.elide);
            let pos = rect.center() - galley.size() / 2.0;
            painter.galley(pos, galley, look.text);
        }

        if self.current && self.enabled {
            // Inset by the radius so the line stays inside the rounded corners.
            let inset = theme::RADIUS_CONTROL;
            let line = Rect::from_min_max(
                pos2(rect.left() + inset, rect.bottom() - theme::TAB_LINE_HEIGHT),
                pos2(rect.right() - inset, rect.bottom()),
            );
            painter.rect_filled(line, CornerRadius::ZERO, theme::CURRENT);
        }
        if self.enabled && response.has_focus() {
            super::focus_ring(ui, rect);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        // An icon or a cut label does not show the whole label, so the hover text has it.
        let hidden = self.icon.is_some() || cut;
        let response = match (self.key_hint, hidden) {
            (Some(hint), true) => response.on_hover_text(format!("{} ({hint})", self.label)),
            (Some(hint), false) => response.on_hover_text(hint),
            (None, true) => response.on_hover_text(self.label),
            (None, false) => response,
        };
        Outcome {
            response,
            pressed: pointer_pressed || key_pressed,
        }
    }
}
