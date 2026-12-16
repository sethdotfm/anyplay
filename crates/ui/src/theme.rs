//! Design tokens. Mirrors the front matter of DESIGN.md; `tests/theme.rs` fails if they differ.
//! A token change edits both files in one commit, and only when the design owner asks.

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle,
    Theme, ThemePreference, Vec2,
};

// Colors. Chrome is chroma-free grey; only the three state colors (and their `on-*` text) have a hue.
pub const WINDOW: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1a);
pub const CONTROL: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
pub const DIVIDER: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x2e);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
pub const TEXT_DISABLED: Color32 = Color32::from_rgb(0x6b, 0x6b, 0x6b);
pub const VIDEO_SURROUND: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const SELECT_CYAN: Color32 = Color32::from_rgb(0x4c, 0xc2, 0xd9);
pub const CAUTION_AMBER: Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3a);
pub const WARNING_RED: Color32 = Color32::from_rgb(0xef, 0x53, 0x50);
pub const ON_CAUTION: Color32 = Color32::from_rgb(0x1a, 0x12, 0x05);
pub const ON_WARNING: Color32 = Color32::from_rgb(0x1c, 0x05, 0x05);
pub const ON_SELECT: Color32 = Color32::from_rgb(0x06, 0x18, 0x1c);
pub const METER_TRACK: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
pub const METER_PEAK: Color32 = Color32::from_rgb(0x6e, 0x6e, 0x6e);
pub const METER_RMS: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
pub const METER_HOLD: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
// Backdrops behind the transparent pixels of a picture with alpha. Picture, not chrome: white is
// pure white so the operator can check an edge against it.
pub const ALPHA_BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const ALPHA_WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const ALPHA_GRAY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
pub const ALPHA_TILE_LIGHT: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
pub const ALPHA_TILE_DARK: Color32 = Color32::from_rgb(0x59, 0x59, 0x59);

/// Token name (as in DESIGN.md) and value.
pub const COLORS: &[(&str, Color32)] = &[
    ("window", WINDOW),
    ("panel", PANEL),
    ("control", CONTROL),
    ("control-hover", CONTROL_HOVER),
    ("divider", DIVIDER),
    ("text-primary", TEXT_PRIMARY),
    ("text-secondary", TEXT_SECONDARY),
    ("text-disabled", TEXT_DISABLED),
    ("video-surround", VIDEO_SURROUND),
    ("select-cyan", SELECT_CYAN),
    ("caution-amber", CAUTION_AMBER),
    ("warning-red", WARNING_RED),
    ("on-caution", ON_CAUTION),
    ("on-warning", ON_WARNING),
    ("on-select", ON_SELECT),
    ("meter-track", METER_TRACK),
    ("meter-peak", METER_PEAK),
    ("meter-rms", METER_RMS),
    ("meter-hold", METER_HOLD),
    ("alpha-black", ALPHA_BLACK),
    ("alpha-white", ALPHA_WHITE),
    ("alpha-gray", ALPHA_GRAY),
    ("alpha-tile-light", ALPHA_TILE_LIGHT),
    ("alpha-tile-dark", ALPHA_TILE_DARK),
];

/// Colors allowed to have chroma: the three states and the text that sits on each.
pub const CHROMA_COLORS: &[&str] = &[
    "select-cyan",
    "caution-amber",
    "warning-red",
    "on-select",
    "on-caution",
    "on-warning",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Atkinson Hyperlegible Next.
    Next,
    /// Atkinson Hyperlegible Mono.
    Mono,
}

impl Face {
    pub const fn name(self) -> &'static str {
        match self {
            Face::Next => "Atkinson Hyperlegible Next",
            Face::Mono => "Atkinson Hyperlegible Mono",
        }
    }

    /// egui has no weight axis in `FontId`, so the font tickets map `weight` onto bundled files.
    pub fn family(self) -> FontFamily {
        match self {
            Face::Next => FontFamily::Proportional,
            Face::Mono => FontFamily::Monospace,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextToken {
    pub face: Face,
    /// Pixels, which equal egui points at scale 1.
    pub size: f32,
    pub weight: u16,
    /// In em. egui cannot track letters, so the widgets that draw caps text read this.
    pub letter_spacing: f32,
    /// Multiple of `size`.
    pub line_height: Option<f32>,
}

impl TextToken {
    pub fn font_id(&self) -> FontId {
        FontId::new(self.size, self.face.family())
    }
}

pub const TIMECODE: TextToken = TextToken {
    face: Face::Mono,
    size: 28.0,
    weight: 600,
    letter_spacing: 0.02,
    line_height: None,
};
pub const READOUT: TextToken = TextToken {
    face: Face::Mono,
    size: 20.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};
pub const BUTTON: TextToken = TextToken {
    face: Face::Next,
    size: 16.0,
    weight: 600,
    letter_spacing: 0.02,
    line_height: None,
};
pub const BODY: TextToken = TextToken {
    face: Face::Next,
    size: 14.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: Some(1.4),
};
pub const DATA: TextToken = TextToken {
    face: Face::Mono,
    size: 14.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};
pub const LABEL: TextToken = TextToken {
    face: Face::Next,
    size: 12.0,
    weight: 600,
    letter_spacing: 0.06,
    line_height: None,
};
pub const METER_SCALE: TextToken = TextToken {
    face: Face::Mono,
    size: 11.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};

pub const TYPOGRAPHY: &[(&str, TextToken)] = &[
    ("timecode", TIMECODE),
    ("readout", READOUT),
    ("button", BUTTON),
    ("body", BODY),
    ("data", DATA),
    ("label", LABEL),
    ("meter-scale", METER_SCALE),
];

// Radii, in pixels.
pub const RADIUS_SM: f32 = 2.0;
pub const RADIUS_MD: f32 = 4.0;
pub const RADIUS_ZONE: f32 = 8.0;
pub const RADII: &[(&str, f32)] = &[("sm", RADIUS_SM), ("md", RADIUS_MD), ("zone", RADIUS_ZONE)];

// Spacing, a 4 px grid.
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;
pub const SPACING: &[(&str, f32)] = &[("s1", S1), ("s2", S2), ("s3", S3), ("s4", S4), ("s5", S5)];

// Component sizes, in pixels.
pub const BUTTON_HEIGHT: f32 = 48.0;
pub const BUTTON_PAD_X: f32 = 16.0;
pub const BUTTON_TRANSPORT_HEIGHT: f32 = 64.0;
pub const BUTTON_TRANSPORT_WIDTH: f32 = 72.0;
pub const BUTTON_TRANSPORT_PLAY_WIDTH: f32 = 112.0;
pub const BUTTON_COMPACT_HEIGHT: f32 = 40.0;
pub const BUTTON_COMPACT_PAD_X: f32 = 12.0;
pub const BUTTON_SPEED_WIDTH: f32 = 64.0;
/// Minimum height of an annunciator row. A long label wraps and makes its row taller.
pub const ANNUNCIATOR_HEIGHT: f32 = 40.0;
pub const ALARM_SIDEBAR_WIDTH: f32 = 168.0;
pub const ALARM_SIDEBAR_PAD: f32 = 8.0;
pub const ALARM_LEVEL_BAR_WIDTH: f32 = 4.0;
pub const TIMELINE_HEIGHT: f32 = 40.0;
pub const TIMELINE_PLAYHEAD_WIDTH: f32 = 2.0;
pub const TIMELINE_TAG_HEIGHT: f32 = 16.0;
pub const TIMELINE_TAG_PAD_X: f32 = 4.0;
pub const TIMELINE_HOVER_WIDTH: f32 = 1.0;
pub const TIMELINE_TICK_WIDTH: f32 = 1.0;
pub const TIMELINE_TICK_HEIGHT: f32 = 6.0;
pub const TIMELINE_TICK_MINOR_HEIGHT: f32 = 3.0;
pub const READOUT_CELL_PAD: f32 = 8.0;
/// The AUDIO OUTPUT button in the top bar. The device name is cut to fit.
pub const BUTTON_AUDIO_OUTPUT_WIDTH: f32 = 200.0;
/// A menu is never wider than this, however long its items are.
pub const MENU_MAX_WIDTH: f32 = 480.0;
/// Inner padding of a menu, around its items.
pub const MENU_PAD: f32 = S2;
/// Smallest gap between a menu and the window edge.
pub const MENU_EDGE_MARGIN: f32 = S2;
pub const SCROLL_BAR_WIDTH: f32 = 8.0;
/// The default; the operator drags it from the minimum to half the window.
pub const RIGHT_COLUMN_WIDTH: f32 = 560.0;
pub const RIGHT_COLUMN_MIN_WIDTH: f32 = 400.0;
/// The transport buttons, the timecode readout and the speed button in one row.
pub const LEFT_COLUMN_MIN_WIDTH: f32 = 800.0;
/// The hit area of the handle, centered on the column's left divider.
pub const COLUMN_HANDLE_WIDTH: f32 = 8.0;
pub const COLUMN_HANDLE_HOVER: Color32 = TEXT_SECONDARY;
pub const METER_BAR_MIN_HEIGHT: f32 = 120.0;
/// Fits the widest alpha view, FILL + KEY, so the control keeps its size on each press.
pub const ALPHA_VIEW_WIDTH: f32 = 152.0;
/// One square of the checkerboard, in points.
pub const ALPHA_TILE_SIZE: f32 = 16.0;

/// One entry of the DESIGN.md `components` map. `None` means the component does not set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Component {
    pub background: Option<Color32>,
    pub text: Option<Color32>,
    pub typography: Option<&'static str>,
    pub rounded: Option<f32>,
    pub height: Option<f32>,
    pub width: Option<f32>,
    /// (vertical, horizontal)
    pub padding: Option<(f32, f32)>,
    pub max_width: Option<f32>,
    /// Smallest gap to the window edge.
    pub margin: Option<f32>,
}

const NONE: Component = Component {
    background: None,
    text: None,
    typography: None,
    rounded: None,
    height: None,
    width: None,
    padding: None,
    max_width: None,
    margin: None,
};

pub const COMPONENTS: &[(&str, Component)] = &[
    (
        "button",
        Component {
            background: Some(CONTROL),
            text: Some(TEXT_PRIMARY),
            typography: Some("button"),
            rounded: Some(RADIUS_MD),
            height: Some(BUTTON_HEIGHT),
            padding: Some((0.0, BUTTON_PAD_X)),
            ..NONE
        },
    ),
    (
        "button-hover",
        Component {
            background: Some(CONTROL_HOVER),
            ..NONE
        },
    ),
    (
        "button-selected",
        Component {
            background: Some(CONTROL),
            text: Some(SELECT_CYAN),
            ..NONE
        },
    ),
    (
        "button-transport",
        Component {
            background: Some(CONTROL),
            text: Some(TEXT_PRIMARY),
            rounded: Some(RADIUS_MD),
            height: Some(BUTTON_TRANSPORT_HEIGHT),
            width: Some(BUTTON_TRANSPORT_WIDTH),
            ..NONE
        },
    ),
    (
        "button-transport-play",
        Component {
            height: Some(BUTTON_TRANSPORT_HEIGHT),
            width: Some(BUTTON_TRANSPORT_PLAY_WIDTH),
            ..NONE
        },
    ),
    (
        "button-speed",
        Component {
            background: Some(CONTROL),
            text: Some(TEXT_PRIMARY),
            typography: Some("readout"),
            rounded: Some(RADIUS_MD),
            height: Some(BUTTON_TRANSPORT_HEIGHT),
            width: Some(BUTTON_SPEED_WIDTH),
            ..NONE
        },
    ),
    (
        "button-compact",
        Component {
            height: Some(BUTTON_COMPACT_HEIGHT),
            padding: Some((0.0, BUTTON_COMPACT_PAD_X)),
            ..NONE
        },
    ),
    (
        "button-audio-output",
        Component {
            height: Some(BUTTON_COMPACT_HEIGHT),
            width: Some(BUTTON_AUDIO_OUTPUT_WIDTH),
            ..NONE
        },
    ),
    (
        "annunciator-off",
        Component {
            background: Some(WINDOW),
            text: Some(TEXT_DISABLED),
            rounded: Some(RADIUS_MD),
            height: Some(ANNUNCIATOR_HEIGHT),
            ..NONE
        },
    ),
    (
        "annunciator",
        Component {
            background: Some(CONTROL),
            text: Some(TEXT_PRIMARY),
            rounded: Some(RADIUS_MD),
            height: Some(ANNUNCIATOR_HEIGHT),
            ..NONE
        },
    ),
    (
        "alarm-bar-caution",
        Component {
            background: Some(CAUTION_AMBER),
            width: Some(ALARM_LEVEL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "alarm-bar-warning",
        Component {
            background: Some(WARNING_RED),
            width: Some(ALARM_LEVEL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "alarm-sidebar",
        Component {
            background: Some(PANEL),
            width: Some(ALARM_SIDEBAR_WIDTH),
            padding: Some((ALARM_SIDEBAR_PAD, ALARM_SIDEBAR_PAD)),
            ..NONE
        },
    ),
    (
        "timeline",
        Component {
            background: Some(CONTROL),
            rounded: Some(RADIUS_MD),
            height: Some(TIMELINE_HEIGHT),
            ..NONE
        },
    ),
    (
        "timeline-playhead",
        Component {
            background: Some(TEXT_PRIMARY),
            width: Some(TIMELINE_PLAYHEAD_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-tag",
        Component {
            background: Some(TEXT_PRIMARY),
            text: Some(WINDOW),
            typography: Some("meter-scale"),
            rounded: Some(RADIUS_SM),
            height: Some(TIMELINE_TAG_HEIGHT),
            padding: Some((0.0, TIMELINE_TAG_PAD_X)),
            ..NONE
        },
    ),
    (
        "timeline-hover",
        Component {
            background: Some(TEXT_SECONDARY),
            width: Some(TIMELINE_HOVER_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-hover-tag",
        Component {
            background: Some(WINDOW),
            text: Some(TEXT_PRIMARY),
            typography: Some("meter-scale"),
            rounded: Some(RADIUS_SM),
            height: Some(TIMELINE_TAG_HEIGHT),
            padding: Some((0.0, TIMELINE_TAG_PAD_X)),
            ..NONE
        },
    ),
    (
        "timeline-tick",
        Component {
            background: Some(TEXT_SECONDARY),
            height: Some(TIMELINE_TICK_HEIGHT),
            width: Some(TIMELINE_TICK_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-tick-minor",
        Component {
            background: Some(TEXT_DISABLED),
            height: Some(TIMELINE_TICK_MINOR_HEIGHT),
            width: Some(TIMELINE_TICK_WIDTH),
            ..NONE
        },
    ),
    (
        "readout-cell",
        Component {
            background: Some(WINDOW),
            rounded: Some(RADIUS_MD),
            padding: Some((READOUT_CELL_PAD, READOUT_CELL_PAD)),
            ..NONE
        },
    ),
    (
        "menu",
        Component {
            background: Some(PANEL),
            rounded: Some(RADIUS_MD),
            padding: Some((MENU_PAD, MENU_PAD)),
            max_width: Some(MENU_MAX_WIDTH),
            margin: Some(MENU_EDGE_MARGIN),
            ..NONE
        },
    ),
    (
        "scroll-bar",
        Component {
            background: Some(WINDOW),
            rounded: Some(RADIUS_SM),
            width: Some(SCROLL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "scroll-bar-handle",
        Component {
            background: Some(TEXT_SECONDARY),
            rounded: Some(RADIUS_SM),
            ..NONE
        },
    ),
    (
        "scroll-bar-handle-hover",
        Component {
            background: Some(TEXT_PRIMARY),
            ..NONE
        },
    ),
    (
        "right-column",
        Component {
            width: Some(RIGHT_COLUMN_WIDTH),
            ..NONE
        },
    ),
    (
        "right-column-min",
        Component {
            width: Some(RIGHT_COLUMN_MIN_WIDTH),
            ..NONE
        },
    ),
    (
        "left-column-min",
        Component {
            width: Some(LEFT_COLUMN_MIN_WIDTH),
            ..NONE
        },
    ),
    (
        "column-handle",
        Component {
            width: Some(COLUMN_HANDLE_WIDTH),
            ..NONE
        },
    ),
    (
        "column-handle-hover",
        Component {
            background: Some(COLUMN_HANDLE_HOVER),
            ..NONE
        },
    ),
    (
        "meter-bar-min",
        Component {
            height: Some(METER_BAR_MIN_HEIGHT),
            ..NONE
        },
    ),
    (
        "channel-label-solo",
        Component {
            background: Some(SELECT_CYAN),
            text: Some(ON_SELECT),
            rounded: Some(RADIUS_SM),
            ..NONE
        },
    ),
    (
        "button-alpha-view",
        Component {
            height: Some(BUTTON_COMPACT_HEIGHT),
            width: Some(ALPHA_VIEW_WIDTH),
            ..NONE
        },
    ),
    (
        "alpha-tile",
        Component {
            background: Some(ALPHA_TILE_LIGHT),
            height: Some(ALPHA_TILE_SIZE),
            width: Some(ALPHA_TILE_SIZE),
            ..NONE
        },
    ),
];

fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px as u8)
}

fn stroke(color: Color32) -> Stroke {
    Stroke::new(1.0, color)
}

/// Install the tokens on `ctx`. Dark only: the operator judges color on the video, so no light theme.
pub fn apply(ctx: &Context) {
    ctx.set_theme(ThemePreference::Dark);
    // Both slots, so an OS light preference cannot show egui's own light style.
    ctx.set_style_of(Theme::Dark, style());
    ctx.set_style_of(Theme::Light, style());
}

pub fn style() -> Style {
    let text_styles = [
        (TextStyle::Small, METER_SCALE),
        (TextStyle::Body, BODY),
        (TextStyle::Monospace, DATA),
        (TextStyle::Button, BUTTON),
        (TextStyle::Heading, TIMECODE),
        (TextStyle::Name("readout".into()), READOUT),
        (TextStyle::Name("label".into()), LABEL),
    ]
    .into_iter()
    .map(|(text_style, token)| (text_style, token.font_id()))
    .collect();

    // State changes may be instant; DESIGN.md allows no other animation.
    let mut style = Style {
        text_styles,
        animation_time: 0.0,
        ..Style::default()
    };

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::splat(S2);
    spacing.window_margin = Margin::same(S2 as i8);
    spacing.menu_margin = Margin::same(S1 as i8);
    spacing.button_padding = Vec2::new(BUTTON_PAD_X, S2);
    spacing.interact_size = Vec2::new(BUTTON_COMPACT_HEIGHT, BUTTON_COMPACT_HEIGHT);
    spacing.indent = S4;

    let v = &mut style.visuals;
    v.dark_mode = true;
    v.override_text_color = None;
    v.weak_text_color = Some(TEXT_SECONDARY);
    v.hyperlink_color = TEXT_PRIMARY;
    v.faint_bg_color = PANEL;
    v.extreme_bg_color = WINDOW;
    v.text_edit_bg_color = Some(WINDOW);
    v.warn_fg_color = CAUTION_AMBER;
    v.error_fg_color = WARNING_RED;
    v.window_fill = PANEL;
    v.window_stroke = stroke(DIVIDER);
    v.window_corner_radius = radius(RADIUS_MD);
    v.menu_corner_radius = radius(RADIUS_MD);
    v.panel_fill = PANEL;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.image_loading_spinners = false;
    v.slider_trailing_fill = false;
    v.text_cursor.stroke = Stroke::new(2.0, SELECT_CYAN);

    // Text on a selection uses `fg_stroke`, so it must be the dark on-select color.
    v.selection.bg_fill = SELECT_CYAN;
    v.selection.stroke = stroke(ON_SELECT);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = stroke(DIVIDER);
    w.noninteractive.fg_stroke = stroke(TEXT_PRIMARY);
    w.inactive.bg_fill = CONTROL;
    w.inactive.weak_bg_fill = CONTROL;
    w.inactive.bg_stroke = stroke(DIVIDER);
    w.inactive.fg_stroke = stroke(TEXT_PRIMARY);
    w.hovered.bg_fill = CONTROL_HOVER;
    w.hovered.weak_bg_fill = CONTROL_HOVER;
    w.hovered.bg_stroke = stroke(DIVIDER);
    w.hovered.fg_stroke = stroke(TEXT_PRIMARY);
    // Pressed: hover fill plus a 1 px text-primary border.
    w.active.bg_fill = CONTROL_HOVER;
    w.active.weak_bg_fill = CONTROL_HOVER;
    w.active.bg_stroke = stroke(TEXT_PRIMARY);
    w.active.fg_stroke = stroke(TEXT_PRIMARY);
    w.open = w.hovered;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = radius(RADIUS_MD);
        state.expansion = 0.0;
    }

    style
}
