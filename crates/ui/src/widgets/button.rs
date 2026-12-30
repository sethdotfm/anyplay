use super::Elide;
use crate::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Pos2, Rect, Response, Role, Sense,
    Stroke, Ui, Vec2, WidgetInfo, pos2,
};

/// A drawn symbol that replaces the label. The label stays the accessible name and the hover text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Backward,
    Forward,
    StepForward,
    StepBack,
    ToStart,
    ToEnd,
    Loop,
    /// Four corner brackets that open outward: go to fullscreen.
    Fullscreen,
    /// The same brackets pointing inward: leave fullscreen.
    FullscreenLeave,
    /// An upright push pin: keep the fullscreen band on.
    Pin,
}

impl Icon {
    /// Polygons in a 24 x 24 box around the center. Right-pointing shapes are mirrored for the left.
    fn polygons(self) -> Vec<Vec<(f32, f32)>> {
        let tri_r = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x + w, 0.0)];
        let tri_l = |x: f32, w: f32| vec![(x, -7.0), (x, 7.0), (x - w, 0.0)];
        let bar = |x: f32| vec![(x, -7.0), (x + 2.0, -7.0), (x + 2.0, 7.0), (x, 7.0)];
        match self {
            Icon::Play => vec![tri_r(-5.0, 12.0)],
            Icon::Pause => vec![bar(-5.0), bar(3.0)],
            Icon::Stop => vec![vec![(-6.0, -6.0), (6.0, -6.0), (6.0, 6.0), (-6.0, 6.0)]],
            Icon::Backward => vec![tri_l(0.0, 9.0), tri_l(9.0, 9.0)],
            Icon::Forward => vec![tri_r(-9.0, 9.0), tri_r(0.0, 9.0)],
            Icon::StepForward => vec![tri_r(-8.0, 12.0), bar(6.0)],
            Icon::StepBack => vec![tri_l(8.0, 12.0), bar(-8.0)],
            Icon::ToStart => vec![bar(-9.0), tri_l(8.0, 13.0)],
            Icon::ToEnd => vec![bar(7.0), tri_r(-8.0, 13.0)],
            Icon::Loop => loop_polygons(),
            Icon::Fullscreen => bracket_polygons(8.0),
            Icon::FullscreenLeave => bracket_polygons(3.0),
            // Head, collar and needle: three convex pieces for `convex_polygon`.
            Icon::Pin => vec![
                vec![(-3.0, -8.0), (3.0, -8.0), (3.0, -2.0), (-3.0, -2.0)],
                vec![(-3.0, -2.0), (3.0, -2.0), (7.0, 2.0), (-7.0, 2.0)],
                vec![(-1.0, 2.0), (1.0, 2.0), (0.0, 9.0)],
            ],
        }
    }
}

/// Four L-shaped brackets with their corners at (+-`corner`, +-`corner`) and their arms running
/// away from the center, so a small `corner` reads as pointing inward.
fn bracket_polygons(corner: f32) -> Vec<Vec<(f32, f32)>> {
    const ARM: f32 = 5.0;
    const THICK: f32 = 2.0;
    let mut out = Vec::new();
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (cx, cy) = (sx * corner, sy * corner);
        // Arms point to the outside for the leave glyph and to the inside for the enter glyph.
        let dir = if corner > 5.0 { -1.0 } else { 1.0 };
        let (ax, ay) = (dir * sx, dir * sy);
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
            vec![
                (x0.min(x1), y0.min(y1)),
                (x0.max(x1), y0.min(y1)),
                (x0.max(x1), y0.max(y1)),
                (x0.min(x1), y0.max(y1)),
            ]
        };
        // Horizontal arm and vertical arm, each THICK wide on the inner side of the corner.
        out.push(rect(cx, cy, cx + ax * ARM, cy + ay * THICK));
        out.push(rect(cx, cy, cx + ax * THICK, cy + ay * ARM));
    }
    out
}

/// A closed circular arrow: a ring of quads open at the top left, with a head at its end.
fn loop_polygons() -> Vec<Vec<(f32, f32)>> {
    const SEGMENTS: usize = 14;
    const OUTER: f32 = 8.0;
    const INNER: f32 = 5.5;
    // Radians, y down, so a larger angle runs clockwise on the screen.
    let start = 30f32.to_radians();
    let end = 300f32.to_radians();
    let at = |r: f32, a: f32| (r * a.cos(), r * a.sin());
    let mut out: Vec<Vec<(f32, f32)>> = (0..SEGMENTS)
        .map(|i| {
            let a0 = start + (end - start) * i as f32 / SEGMENTS as f32;
            let a1 = start + (end - start) * (i + 1) as f32 / SEGMENTS as f32;
            vec![at(OUTER, a0), at(OUTER, a1), at(INNER, a1), at(INNER, a0)]
        })
        .collect();
    let mid = (OUTER + INNER) / 2.0;
    let (tx, ty) = (-end.sin(), end.cos());
    let (px, py) = at(mid, end);
    let (rx, ry) = (end.cos(), end.sin());
    out.push(vec![
        (px + rx * 4.5, py + ry * 4.5),
        (px - rx * 4.5, py - ry * 4.5),
        (px + tx * 6.0, py + ty * 6.0),
    ]);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Default,
    Compact,
    /// 30 px high with label type, for the controls of the SETTINGS rows.
    Small,
    /// One row of the channel strip high, with caption type, for RESET under the strip.
    Strip,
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
        Size::Default | Size::Compact | Size::Small | Size::Strip | Size::Large => None,
    }
}

impl Size {
    pub fn height(self) -> f32 {
        match self {
            Size::Default => theme::BUTTON_HEIGHT,
            Size::Compact => theme::CONTROL_H,
            Size::Small => theme::CONTROL_H_SM,
            Size::Strip => theme::METER_STRIP_ROW,
            Size::Transport | Size::TransportPlay | Size::Large => theme::AP_TRANSPORT_H,
        }
    }

    pub fn token(self) -> theme::TextToken {
        match self {
            Size::Small => theme::LABEL,
            Size::Strip => theme::CAP,
            _ => theme::BUTTON,
        }
    }

    pub fn pad_x(self) -> f32 {
        match self {
            Size::Compact | Size::Small => theme::BUTTON_COMPACT_PAD_X,
            Size::Strip => theme::SPACE_2,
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
        fill: theme::now().surface_control,
        border: theme::now().edge,
        text: theme::now().text,
    };
    if !enabled {
        return Look {
            text: theme::now().text_disabled,
            ..base
        };
    }
    let mut look = base;
    // A latched control shows a value, not a choice to act on, so it is neutral and never the accent.
    if selected {
        look = Look {
            fill: theme::now().latch,
            border: theme::now().latch,
            text: theme::now().text_on_latch,
        };
    }
    if (hovered || pressed) && !selected {
        look.fill = theme::now().surface_hover;
    }
    if pressed {
        look.border = theme::now().text;
    }
    look
}

/// Where to put `galley` so that its glyphs, not its layout box, are centered in `zone`. The box
/// has side bearings and room for descenders, so the text looks off-center in it.
pub fn centered_by_ink(galley: &egui::Galley, zone: Rect) -> Pos2 {
    let ink = galley.mesh_bounds;
    // An empty text has no ink, so the box decides.
    let ink = if ink.is_positive() { ink } else { galley.rect };
    zone.center() - ink.center().to_vec2()
}

/// Width of a compact button whose label decides it.
pub fn compact_width(ui: &Ui, label: &str) -> f32 {
    let g = ui.painter().layout_no_wrap(
        label.to_owned(),
        super::font(&theme::BUTTON),
        theme::now().text,
    );
    g.size().x + 2.0 * theme::BUTTON_COMPACT_PAD_X
}

/// Width of a compact button with a caret zone at the right end.
pub fn caret_width(ui: &Ui, label: &str) -> f32 {
    compact_width(ui, label) + theme::CARET_ZONE
}

/// A compact button with a caret at the right end, for a control that opens a menu. The label
/// centers in the part left of the caret. `hover` is the text color under the pointer.
pub fn caret_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    open: bool,
    hover: Option<Color32>,
) -> bool {
    let mut button = Button::new(label)
        .size(Size::Compact)
        .width(rect.width())
        .trailing(theme::CARET_ZONE)
        .selected(open);
    if let Some(color) = hover {
        button = button.hover_color(color);
    }
    let out = super::at(ui, rect, |ui| button.show(ui));
    let color = if open {
        theme::now().text_on_latch
    } else if out.response.hovered() {
        hover.unwrap_or(theme::now().text)
    } else {
        theme::now().text
    };
    let c = pos2(
        rect.right() - theme::SPACE_4 - theme::CARET_WIDTH / 2.0,
        rect.center().y,
    );
    super::caret(ui.painter(), c, color);
    out.pressed
}

pub struct Button<'a> {
    label: &'a str,
    size: Size,
    selected: bool,
    current: bool,
    enabled: bool,
    key_hint: Option<&'a str>,
    help: Option<&'a str>,
    icon: Option<Icon>,
    width: Option<f32>,
    elide: Elide,
    wrap: bool,
    detail: Option<&'a str>,
    caption: Option<&'a str>,
    glyph: Option<&'a str>,
    trailing: f32,
    hover_color: Option<Color32>,
    link: bool,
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
            help: None,
            icon: None,
            width: None,
            elide: Elide::None,
            wrap: false,
            detail: None,
            caption: None,
            glyph: None,
            trailing: 0.0,
            hover_color: None,
            link: false,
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

    /// Cuts the label at a fixed width. Only a file name or an address does; any other label grows the button.
    pub fn elide(mut self, elide: Elide) -> Self {
        self.elide = elide;
        self
    }

    /// Wraps the label at the width and grows the height. For names from outside AnyPlay.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// A value at the right end, in Mono secondary, such as a length. The label moves to the left.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = Some(detail);
        self
    }

    /// A short word under the glyph. The label stays the accessible name and the hover text.
    pub fn caption(mut self, caption: &'a str) -> Self {
        self.caption = Some(caption);
        self
    }

    /// Mono text in the glyph box, for a button whose symbol is a number such as -1.
    pub fn glyph_text(mut self, glyph: &'a str) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A zone at the right end that the label does not use, such as the caret of a menu button.
    /// The label centers in the rest.
    pub fn trailing(mut self, trailing: f32) -> Self {
        self.trailing = trailing;
        self
    }

    /// The text and the border take this color while the pointer is over the button. The
    /// label stays, so the color is never the only sign.
    pub fn hover_color(mut self, color: Color32) -> Self {
        self.hover_color = Some(color);
        self
    }

    /// Flat text with no fill or border, underlined under the pointer.
    pub fn link(mut self, link: bool) -> Self {
        self.link = link;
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

    /// A sentence under the name in the hover text, for a button whose name alone does not say
    /// what it does.
    pub fn help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    fn look(&self, hovered: bool, pressed: bool) -> Look {
        let mut look = look(self.selected, self.enabled, hovered, pressed);
        if self.current && self.enabled {
            look.text = theme::now().current;
        }
        if let Some(color) = self.hover_color
            && (hovered || pressed)
            && self.enabled
            && !self.selected
        {
            look.text = color;
            look.border = color;
        }
        look
    }

    pub fn show(mut self, ui: &mut Ui) -> Outcome {
        // A disabled region disables every button in it.
        self.enabled &= ui.is_enabled();
        let token = self.size.token();
        let probe = self.look(false, false);
        let natural = ui
            .painter()
            .layout_no_wrap(self.label.to_owned(), super::font(&token), probe.text)
            .size()
            .x;

        let pad = self.size.pad_x();
        let detail = self.detail.map(|d| {
            ui.painter().layout_no_wrap(
                d.to_owned(),
                super::font(&theme::DATA),
                // Muted grey does not read on the latch fill.
                if self.selected {
                    probe.text
                } else {
                    theme::now().text_muted
                },
            )
        });
        let detail_room = detail.as_ref().map_or(0.0, |d| d.size().x + theme::SPACE_5);
        let natural = natural + detail_room;
        let cutting = self.elide == Elide::Middle;
        // The fit rule: a label wider than a requested width widens the control, unless it wraps
        // or is a file name. The transport sizes keep their fixed width: their labels are icons.
        let width = match (self.width, fixed_width(self.size)) {
            (Some(w), _)
                if self.icon.is_some() || self.caption.is_some() || self.wrap || cutting =>
            {
                w
            }
            (Some(w), _) => w.max(natural + 2.0 * pad + self.trailing),
            (None, Some(w)) => w,
            (None, None) => natural + 2.0 * pad + self.trailing,
        };
        let text_area = width - 2.0 * pad - self.trailing;
        let wrapped = (self.wrap && self.icon.is_none() && natural > text_area).then(|| {
            ui.painter().layout(
                self.label.to_owned(),
                super::font(&token),
                probe.text,
                (text_area - detail_room).max(1.0),
            )
        });
        let height = wrapped.as_ref().map_or(self.size.height(), |g| {
            self.size.height().max(g.size().y + 2.0 * theme::SPACE_3)
        });
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.label));

        let hovered = self.enabled && response.hovered();
        let pointer_pressed =
            hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let key_pressed = self.enabled
            && response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        let held = self.enabled && response.is_pointer_button_down_on();

        let look = self.look(hovered, held);
        let cut = self.icon.is_none() && cutting && natural > text_area;
        let painter = ui.painter();
        let radius = match self.size {
            Size::Strip => theme::RADIUS_MARK,
            _ => theme::RADIUS_CONTROL,
        };
        let radius = CornerRadius::same(radius as u8);
        if !self.link {
            painter.rect_filled(rect, radius, look.fill);
            crate::widgets::border(painter, rect, radius, look.border);
        }
        if let Some(caption) = self.caption {
            let caption_color = if look.text == theme::now().text {
                theme::now().text_muted
            } else {
                look.text
            };
            let caption = painter.layout_no_wrap(
                caption.to_owned(),
                super::font(&theme::TRANSPORT_CAPTION),
                caption_color,
            );
            let total = theme::BUTTON_GLYPH_BOX + theme::BUTTON_GLYPH_GAP + caption.size().y;
            let top = rect.center().y - total / 2.0;
            let glyph_center = pos2(rect.center().x, top + theme::BUTTON_GLYPH_BOX / 2.0);
            if let Some(icon) = self.icon {
                for points in icon.polygons() {
                    let points = points
                        .into_iter()
                        .map(|(x, y)| glyph_center + egui::vec2(x, y));
                    painter.add(egui::Shape::convex_polygon(
                        points.collect(),
                        look.text,
                        Stroke::NONE,
                    ));
                }
            } else if let Some(glyph) = self.glyph {
                let galley = painter.layout_no_wrap(
                    glyph.to_owned(),
                    super::font(&theme::READOUT),
                    look.text,
                );
                painter.galley(glyph_center - galley.size() / 2.0, galley, look.text);
            }
            let at = pos2(
                rect.center().x - caption.size().x / 2.0,
                top + theme::BUTTON_GLYPH_BOX + theme::BUTTON_GLYPH_GAP,
            );
            painter.galley(at, caption, caption_color);
        } else if let (Some(d), None) = (&detail, self.icon) {
            let label = wrapped.unwrap_or_else(|| {
                let room = text_area - detail_room;
                super::elide(ui, self.label, &token, look.text, room, self.elide)
            });
            let y = rect.center().y;
            let at = pos2(rect.left() + pad, y - label.size().y / 2.0);
            if self.link && hovered {
                for row in &label.rows {
                    let r = row.rect().translate(at.to_vec2());
                    painter.hline(
                        r.x_range(),
                        r.bottom(),
                        Stroke::new(theme::STROKE, look.text),
                    );
                }
            }
            painter.galley(at, label, look.text);
            let color = if self.enabled {
                theme::now().text_muted
            } else {
                look.text
            };
            let at = pos2(rect.right() - pad - d.size().x, y - d.size().y / 2.0);
            painter.galley(at, d.clone(), color);
        } else if let Some(icon) = self.icon {
            for points in icon.polygons() {
                let points = points
                    .into_iter()
                    .map(|(x, y)| rect.center() + egui::vec2(x, y))
                    .collect();
                painter.add(egui::Shape::convex_polygon(points, look.text, Stroke::NONE));
            }
        } else if let Some(galley) = wrapped {
            let pos = rect.center() - galley.size() / 2.0;
            painter.galley(pos, galley, look.text);
        } else {
            let galley = super::elide(ui, self.label, &token, look.text, text_area, self.elide);
            let zone =
                Rect::from_min_max(rect.min, pos2(rect.right() - self.trailing, rect.bottom()));
            painter.galley(centered_by_ink(&galley, zone), galley, look.text);
        }

        if self.current && self.enabled {
            // Inset by the radius so the line stays inside the rounded corners.
            let inset = theme::RADIUS_CONTROL;
            let line = Rect::from_min_max(
                pos2(rect.left() + inset, rect.bottom() - theme::TAB_LINE_HEIGHT),
                pos2(rect.right() - inset, rect.bottom()),
            );
            painter.rect_filled(line, CornerRadius::ZERO, theme::now().current);
        }
        if self.enabled && response.has_focus() {
            super::focus_ring(ui, rect);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        // An icon or a cut label does not show the whole label, so the hover text has it.
        let hidden = self.icon.is_some() || self.caption.is_some() || cut;
        let hover = match (self.key_hint, hidden) {
            (Some(hint), true) => Some(format!("{} ({hint})", self.label)),
            (Some(hint), false) => Some(hint.to_owned()),
            (None, true) => Some(self.label.to_owned()),
            (None, false) => None,
        };
        let hover = match (hover, self.help) {
            (Some(mut h), Some(help)) => {
                h.push('\n');
                h.push_str(help);
                Some(h)
            }
            (None, Some(help)) => Some(help.to_owned()),
            (h, None) => h,
        };
        let response = match hover {
            Some(text) => response.on_hover_text(text),
            None => response,
        };
        Outcome {
            response,
            pressed: pointer_pressed || key_pressed,
        }
    }
}
