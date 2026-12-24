//! Design tokens. Mirrors the front matter of DESIGN.md; `tests/theme.rs` fails if they differ.
//! A token change edits both files in one commit, and only when the design owner asks.

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle,
    Theme, ThemePreference, Vec2,
};

// Colors: the dark values of Belay Lab UI (DESIGN.md, revision section H). Neutrals lean slightly
// blue, as the kit's do. Only the status set, the accent and their lamps have a hue.
pub const SURFACE_BASE: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12);
pub const SURFACE_SUNKEN: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
pub const SURFACE_OVERLAY: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
pub const SURFACE_CONTROL: Color32 = Color32::from_rgb(0x24, 0x27, 0x2c);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x30, 0x34, 0x3a);
pub const EDGE_SOFT: Color32 = Color32::from_rgb(0x30, 0x34, 0x3a);
pub const EDGE: Color32 = Color32::from_rgb(0x6b, 0x72, 0x7c);
pub const EDGE_HARD: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const SHADOW_RIM: Color32 = Color32::from_rgb(0x5a, 0x61, 0x6b);
// Black at 80%, premultiplied like `TEXT_DISABLED`. Lower alpha does not show on near-black.
pub const SHADOW_BLOCK: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 204);
pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xa9, 0xb0, 0xba);
// White at 36%. Premultiplied, because `from_rgba_unmultiplied` is not const here.
pub const TEXT_DISABLED: Color32 = Color32::from_rgba_premultiplied(92, 92, 92, 92);
pub const ACCENT: Color32 = Color32::from_rgb(0x45, 0xbd, 0xf0);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x7d, 0xd1, 0xf5);
pub const CURRENT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const LATCH: Color32 = Color32::from_rgb(0xa9, 0xb0, 0xba);
pub const TEXT_ON_LATCH: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
pub const TEXT_ON_ACCENT: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12);
pub const STATUS_WARN: Color32 = Color32::from_rgb(0xfa, 0xcc, 0x15);
pub const STATUS_WARN_FILL: Color32 = Color32::from_rgb(0xfa, 0xcc, 0x15);
pub const LAMP_WARN: Color32 = Color32::from_rgb(0xfa, 0xcc, 0x15);
pub const STATUS_ERROR: Color32 = Color32::from_rgb(0xff, 0x7b, 0x7f);
pub const LAMP_ERROR: Color32 = Color32::from_rgb(0xff, 0x52, 0x57);
// No data. Kept for later use: AnyPlay shows no-data words as warn for now.
pub const STATUS_IDLE: Color32 = Color32::from_rgb(0xc5, 0x9b, 0xff);
pub const LAMP_IDLE: Color32 = Color32::from_rgb(0xb5, 0x7b, 0xff);
pub const STATUS_INFO: Color32 = Color32::from_rgb(0x45, 0xbd, 0xf0);
pub const CONFIRM: Color32 = Color32::from_rgb(0x5c, 0xcf, 0x8f);
// App tokens: the kit has no meter or picture colors. The picture surround and the alpha backdrops
// are picture, not chrome: white is pure white so the operator can check an edge against it.
/// The track outside a range (SPEC 7.7).
pub const AP_TIMELINE_OUTSIDE: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
pub const AP_VIDEO_SURROUND: Color32 = Color32::from_rgb(0x2a, 0x2c, 0x30);
/// Fullscreen keeps a black surround: the operator chose it to see only the picture.
pub const AP_FULLSCREEN_SURROUND: Color32 = Color32::BLACK;
pub const AP_METER_TRACK: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
pub const AP_METER_PEAK: Color32 = Color32::from_rgb(0x6e, 0x6e, 0x6e);
pub const AP_METER_RMS: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
pub const AP_METER_HOLD: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
pub const AP_ALPHA_BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const AP_ALPHA_WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const AP_ALPHA_GRAY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
pub const AP_ALPHA_TILE_LIGHT: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
pub const AP_ALPHA_TILE_DARK: Color32 = Color32::from_rgb(0x59, 0x59, 0x59);
/// Caption text colors: picture content that mpv draws, not chrome, so they do not follow the
/// theme and may have a hue.
pub const AP_CAPTION_WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const AP_CAPTION_YELLOW: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
/// The operator's hex color for caption text.
pub fn caption_hex([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
/// The BOX behind plain text captions; the opacity setting gives its alpha.
pub const AP_CAPTION_BOX: Color32 = Color32::BLACK;

// The false color bands and the peaking colors. They are picture colors, not status colors.
pub const AP_FALSE_CRUSHED: Color32 = Color32::from_rgb(0x80, 0x30, 0xc0);
pub const AP_FALSE_NEAR_BLACK: Color32 = Color32::from_rgb(0x20, 0x60, 0xe0);
pub const AP_FALSE_MID_GRAY: Color32 = Color32::from_rgb(0x30, 0xb0, 0x30);
pub const AP_FALSE_SKIN: Color32 = Color32::from_rgb(0xf0, 0x90, 0xa0);
pub const AP_FALSE_NEAR_CLIP: Color32 = Color32::from_rgb(0xf0, 0xe0, 0x20);
pub const AP_FALSE_CLIPPED: Color32 = Color32::from_rgb(0xf0, 0x20, 0x20);
pub const AP_PEAK_RED: Color32 = Color32::from_rgb(0xff, 0x20, 0x20);
pub const AP_PEAK_GREEN: Color32 = Color32::from_rgb(0x20, 0xff, 0x20);
pub const AP_PEAK_BLUE: Color32 = Color32::from_rgb(0x30, 0x60, 0xff);
pub const AP_PEAK_YELLOW: Color32 = Color32::from_rgb(0xff, 0xe0, 0x00);

/// The plot area of a scope: a dark well in both themes, as on a hardware scope.
pub const AP_SCOPE_WELL: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0d);
pub const AP_SCOPE_GRID: Color32 = Color32::from_rgb(0x34, 0x38, 0x3e);
/// The vectorscope target boxes and the skin tone line.
pub const AP_SCOPE_MARK: Color32 = Color32::from_rgb(0x6b, 0x72, 0x7c);
pub const AP_SCOPE_TEXT: Color32 = Color32::from_rgb(0xa9, 0xb0, 0xba);
// COLOR traces. Picture colors, not the status set: a red trace is not a warning.
pub const AP_SCOPE_RED: Color32 = Color32::from_rgb(0xff, 0x6a, 0x5c);
pub const AP_SCOPE_GREEN: Color32 = Color32::from_rgb(0x5c, 0xd6, 0x5c);
pub const AP_SCOPE_BLUE: Color32 = Color32::from_rgb(0x6b, 0x8c, 0xff);

/// The alpha of a scope pixel: none for no pixels, more where more land.
/// The alpha is derived, so DESIGN.md has the rule and no extra token.
fn scope_alpha(count: u32, max: u32) -> Option<u8> {
    if count == 0 || max == 0 {
        return None;
    }
    let level = (count as f32 / max as f32).sqrt().min(1.0);
    Some((70.0 + 185.0 * level).round() as u8)
}

/// A scope pixel of `color`: clear for no pixels, else more alpha where more land.
pub fn scope_trace_in(color: Color32, count: u32, max: u32) -> Color32 {
    scope_alpha(count, max).map_or(Color32::TRANSPARENT, |a| {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
    })
}

/// The MONO trace: `ap-meter-hold`.
pub fn scope_trace(count: u32, max: u32) -> Color32 {
    scope_trace_in(AP_METER_HOLD, count, max)
}

fn to_linear(v: f32) -> f32 {
    let v = v / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(v: f32) -> u8 {
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Relative luminance that gives 4.5:1 on `ap-scope-well`, with a margin.
const SCOPE_TRACE_MIN_LUMINANCE: f32 = 0.2;

/// `rgb` scaled so its brightest part is that of `ap-meter-hold`, then mixed toward that grey in
/// linear light until it reads on the well at 4.5:1. The hue stays; black becomes the MONO grey.
pub fn scope_lift(rgb: [f32; 3]) -> Color32 {
    let top = rgb.iter().copied().fold(0.0_f32, f32::max);
    if top <= 0.0 {
        return AP_METER_HOLD;
    }
    let hold = f32::from(AP_METER_HOLD.r());
    let lin = rgb.map(|c| to_linear((c * hold / top).clamp(0.0, 255.0)));
    let y = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let grey = to_linear(hold);
    let t = if y(lin) >= SCOPE_TRACE_MIN_LUMINANCE {
        0.0
    } else {
        (SCOPE_TRACE_MIN_LUMINANCE - y(lin)) / (grey - y(lin))
    };
    let [r, g, b] = lin.map(|c| from_linear(c + t * (grey - c)));
    Color32::from_rgb(r, g, b)
}

/// A COLOR waveform pixel: the mean color of the bin's pixels, lifted, at the bin's alpha.
pub fn scope_trace_mean(mean: [u8; 3], count: u32, max: u32) -> Color32 {
    scope_trace_in(scope_lift(mean.map(f32::from)), count, max)
}

/// The hue of a vectorscope position. `cb` and `cr` are -0.5 to 0.5; the center is grey.
/// BT.709 weights: the hue is a guide to the angle, not a measure.
pub fn scope_hue(cb: f32, cr: f32) -> Color32 {
    let (kr, kb) = (0.2126, 0.0722);
    let y = 0.5;
    let r = y + 2.0 * (1.0 - kr) * cr;
    let b = y + 2.0 * (1.0 - kb) * cb;
    let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
    scope_lift([r, g, b].map(|c| c.clamp(0.0, 1.0)))
}

/// The tint that leaves a scope texture as it is.
pub const SCOPE_TEXTURE_TINT: Color32 = Color32::WHITE;

/// Token name (as in DESIGN.md) and value.
pub const COLORS: &[(&str, Color32)] = &[
    ("surface-base", SURFACE_BASE),
    ("surface-sunken", SURFACE_SUNKEN),
    ("surface-raised", SURFACE_RAISED),
    ("surface-overlay", SURFACE_OVERLAY),
    ("surface-control", SURFACE_CONTROL),
    ("surface-hover", SURFACE_HOVER),
    ("edge-soft", EDGE_SOFT),
    ("edge", EDGE),
    ("edge-hard", EDGE_HARD),
    ("shadow-rim", SHADOW_RIM),
    ("shadow-block", SHADOW_BLOCK),
    ("text", TEXT),
    ("text-muted", TEXT_MUTED),
    ("text-disabled", TEXT_DISABLED),
    ("accent", ACCENT),
    ("accent-hover", ACCENT_HOVER),
    ("current", CURRENT),
    ("latch", LATCH),
    ("text-on-latch", TEXT_ON_LATCH),
    ("text-on-accent", TEXT_ON_ACCENT),
    ("status-warn", STATUS_WARN),
    ("status-warn-fill", STATUS_WARN_FILL),
    ("lamp-warn", LAMP_WARN),
    ("status-error", STATUS_ERROR),
    ("lamp-error", LAMP_ERROR),
    ("status-idle", STATUS_IDLE),
    ("lamp-idle", LAMP_IDLE),
    ("status-info", STATUS_INFO),
    ("confirm", CONFIRM),
    ("ap-timeline-outside", AP_TIMELINE_OUTSIDE),
    ("ap-video-surround", AP_VIDEO_SURROUND),
    ("ap-meter-track", AP_METER_TRACK),
    ("ap-meter-peak", AP_METER_PEAK),
    ("ap-meter-rms", AP_METER_RMS),
    ("ap-meter-hold", AP_METER_HOLD),
    ("ap-alpha-black", AP_ALPHA_BLACK),
    ("ap-alpha-white", AP_ALPHA_WHITE),
    ("ap-alpha-gray", AP_ALPHA_GRAY),
    ("ap-alpha-tile-light", AP_ALPHA_TILE_LIGHT),
    ("ap-alpha-tile-dark", AP_ALPHA_TILE_DARK),
    ("ap-false-crushed", AP_FALSE_CRUSHED),
    ("ap-false-near-black", AP_FALSE_NEAR_BLACK),
    ("ap-false-mid-gray", AP_FALSE_MID_GRAY),
    ("ap-false-skin", AP_FALSE_SKIN),
    ("ap-false-near-clip", AP_FALSE_NEAR_CLIP),
    ("ap-false-clipped", AP_FALSE_CLIPPED),
    ("ap-peak-red", AP_PEAK_RED),
    ("ap-peak-green", AP_PEAK_GREEN),
    ("ap-peak-blue", AP_PEAK_BLUE),
    ("ap-peak-yellow", AP_PEAK_YELLOW),
    ("ap-scope-well", AP_SCOPE_WELL),
    ("ap-scope-grid", AP_SCOPE_GRID),
    ("ap-scope-mark", AP_SCOPE_MARK),
    ("ap-scope-text", AP_SCOPE_TEXT),
    ("ap-scope-red", AP_SCOPE_RED),
    ("ap-scope-green", AP_SCOPE_GREEN),
    ("ap-scope-blue", AP_SCOPE_BLUE),
    ("ap-caption-white", AP_CAPTION_WHITE),
    ("ap-caption-yellow", AP_CAPTION_YELLOW),
    ("ap-caption-box", AP_CAPTION_BOX),
];

/// Picture colors that may have a hue: mpv draws them on the picture, so the chrome rule skips them.
pub const PICTURE_CHROMA_COLORS: &[&str] = &[
    "ap-caption-yellow",
    "ap-false-crushed",
    "ap-false-near-black",
    "ap-false-mid-gray",
    "ap-false-skin",
    "ap-false-near-clip",
    "ap-false-clipped",
    "ap-peak-red",
    "ap-peak-green",
    "ap-peak-blue",
    "ap-peak-yellow",
];

/// Colors allowed to have a hue: the accent, the status set with their lamps, and the COLOR
/// scope traces, which are picture colors.
pub const CHROMA_COLORS: &[&str] = &[
    "accent",
    "accent-hover",
    "status-warn",
    "status-warn-fill",
    "lamp-warn",
    "status-error",
    "lamp-error",
    "status-idle",
    "lamp-idle",
    "status-info",
    "confirm",
    "ap-scope-red",
    "ap-scope-green",
    "ap-scope-blue",
];

/// The colors that change with the theme. The `ap-` tokens do not: they are picture, not chrome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub surface_base: Color32,
    pub surface_sunken: Color32,
    pub surface_raised: Color32,
    pub surface_overlay: Color32,
    pub surface_control: Color32,
    pub surface_hover: Color32,
    pub edge_soft: Color32,
    pub edge: Color32,
    pub edge_hard: Color32,
    pub shadow_rim: Color32,
    pub shadow_block: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub current: Color32,
    pub latch: Color32,
    pub text_on_latch: Color32,
    pub text_on_accent: Color32,
    pub status_warn: Color32,
    pub status_warn_fill: Color32,
    pub lamp_warn: Color32,
    pub status_error: Color32,
    pub lamp_error: Color32,
    pub status_idle: Color32,
    pub lamp_idle: Color32,
    pub status_info: Color32,
    pub confirm: Color32,
}

impl Palette {
    /// Each color `t` of the way from `self` to `other`; exactly `self` at 0 and `other` at 1.
    pub fn lerp(&self, other: &Palette, t: f32) -> Palette {
        if t <= 0.0 {
            return *self;
        }
        if t >= 1.0 {
            return *other;
        }
        let mix = |a: Color32, b: Color32| a.lerp_to_gamma(b, t);
        Palette {
            surface_base: mix(self.surface_base, other.surface_base),
            surface_sunken: mix(self.surface_sunken, other.surface_sunken),
            surface_raised: mix(self.surface_raised, other.surface_raised),
            surface_overlay: mix(self.surface_overlay, other.surface_overlay),
            surface_control: mix(self.surface_control, other.surface_control),
            surface_hover: mix(self.surface_hover, other.surface_hover),
            edge_soft: mix(self.edge_soft, other.edge_soft),
            edge: mix(self.edge, other.edge),
            edge_hard: mix(self.edge_hard, other.edge_hard),
            shadow_rim: mix(self.shadow_rim, other.shadow_rim),
            shadow_block: mix(self.shadow_block, other.shadow_block),
            text: mix(self.text, other.text),
            text_muted: mix(self.text_muted, other.text_muted),
            text_disabled: mix(self.text_disabled, other.text_disabled),
            accent: mix(self.accent, other.accent),
            accent_hover: mix(self.accent_hover, other.accent_hover),
            current: mix(self.current, other.current),
            latch: mix(self.latch, other.latch),
            text_on_latch: mix(self.text_on_latch, other.text_on_latch),
            text_on_accent: mix(self.text_on_accent, other.text_on_accent),
            status_warn: mix(self.status_warn, other.status_warn),
            status_warn_fill: mix(self.status_warn_fill, other.status_warn_fill),
            lamp_warn: mix(self.lamp_warn, other.lamp_warn),
            status_error: mix(self.status_error, other.status_error),
            lamp_error: mix(self.lamp_error, other.lamp_error),
            status_idle: mix(self.status_idle, other.status_idle),
            lamp_idle: mix(self.lamp_idle, other.lamp_idle),
            status_info: mix(self.status_info, other.status_info),
            confirm: mix(self.confirm, other.confirm),
        }
    }

    /// Token name (as in DESIGN.md) and value, for the tokens that change with the theme.
    pub fn colors(&self) -> Vec<(&'static str, Color32)> {
        vec![
            ("surface-base", self.surface_base),
            ("surface-sunken", self.surface_sunken),
            ("surface-raised", self.surface_raised),
            ("surface-overlay", self.surface_overlay),
            ("surface-control", self.surface_control),
            ("surface-hover", self.surface_hover),
            ("edge-soft", self.edge_soft),
            ("edge", self.edge),
            ("edge-hard", self.edge_hard),
            ("shadow-rim", self.shadow_rim),
            ("shadow-block", self.shadow_block),
            ("text", self.text),
            ("text-muted", self.text_muted),
            ("text-disabled", self.text_disabled),
            ("accent", self.accent),
            ("accent-hover", self.accent_hover),
            ("current", self.current),
            ("latch", self.latch),
            ("text-on-latch", self.text_on_latch),
            ("text-on-accent", self.text_on_accent),
            ("status-warn", self.status_warn),
            ("status-warn-fill", self.status_warn_fill),
            ("lamp-warn", self.lamp_warn),
            ("status-error", self.status_error),
            ("lamp-error", self.lamp_error),
            ("status-idle", self.status_idle),
            ("lamp-idle", self.lamp_idle),
            ("status-info", self.status_info),
            ("confirm", self.confirm),
        ]
    }
}

/// The dark values: the consts above.
pub const DARK: Palette = Palette {
    surface_base: SURFACE_BASE,
    surface_sunken: SURFACE_SUNKEN,
    surface_raised: SURFACE_RAISED,
    surface_overlay: SURFACE_OVERLAY,
    surface_control: SURFACE_CONTROL,
    surface_hover: SURFACE_HOVER,
    edge_soft: EDGE_SOFT,
    edge: EDGE,
    edge_hard: EDGE_HARD,
    shadow_rim: SHADOW_RIM,
    shadow_block: SHADOW_BLOCK,
    text: TEXT,
    text_muted: TEXT_MUTED,
    text_disabled: TEXT_DISABLED,
    accent: ACCENT,
    accent_hover: ACCENT_HOVER,
    current: CURRENT,
    latch: LATCH,
    text_on_latch: TEXT_ON_LATCH,
    text_on_accent: TEXT_ON_ACCENT,
    status_warn: STATUS_WARN,
    status_warn_fill: STATUS_WARN_FILL,
    lamp_warn: LAMP_WARN,
    status_error: STATUS_ERROR,
    lamp_error: LAMP_ERROR,
    status_idle: STATUS_IDLE,
    lamp_idle: LAMP_IDLE,
    status_info: STATUS_INFO,
    confirm: CONFIRM,
};

// The light values of Belay Lab UI (DESIGN.md, section `colors-light`).
pub const LIGHT: Palette = Palette {
    surface_base: Color32::from_rgb(0xf3, 0xf4, 0xf5),
    surface_sunken: Color32::from_rgb(0xff, 0xff, 0xff),
    surface_raised: Color32::from_rgb(0xff, 0xff, 0xff),
    surface_overlay: Color32::from_rgb(0xff, 0xff, 0xff),
    surface_control: Color32::from_rgb(0xe9, 0xeb, 0xee),
    surface_hover: Color32::from_rgb(0xd9, 0xdc, 0xe0),
    edge_soft: Color32::from_rgb(0xd9, 0xdc, 0xe0),
    edge: Color32::from_rgb(0x6b, 0x72, 0x7c),
    edge_hard: Color32::from_rgb(0x17, 0x19, 0x1c),
    shadow_rim: Color32::from_rgb(0xa9, 0xb0, 0xba),
    // #17191c at 14%, premultiplied.
    shadow_block: Color32::from_rgba_premultiplied(3, 4, 4, 36),
    text: Color32::from_rgb(0x17, 0x19, 0x1c),
    text_muted: Color32::from_rgb(0x45, 0x4b, 0x54),
    text_disabled: Color32::from_rgba_premultiplied(0x09, 0x0a, 0x0b, 0x61),
    accent: Color32::from_rgb(0x07, 0x54, 0x78),
    accent_hover: Color32::from_rgb(0x05, 0x40, 0x5c),
    current: Color32::from_rgb(0x00, 0x00, 0x00),
    latch: Color32::from_rgb(0x45, 0x4b, 0x54),
    text_on_latch: Color32::from_rgb(0xff, 0xff, 0xff),
    text_on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    status_warn: Color32::from_rgb(0x7e, 0x5e, 0x01),
    status_warn_fill: Color32::from_rgb(0xfa, 0xcc, 0x15),
    lamp_warn: Color32::from_rgb(0xfa, 0xcc, 0x15),
    status_error: Color32::from_rgb(0x8c, 0x1d, 0x18),
    lamp_error: Color32::from_rgb(0xef, 0x3b, 0x3b),
    status_idle: Color32::from_rgb(0x6d, 0x28, 0xb8),
    lamp_idle: Color32::from_rgb(0xa8, 0x55, 0xf7),
    status_info: Color32::from_rgb(0x07, 0x54, 0x78),
    confirm: Color32::from_rgb(0x11, 0x64, 0x3b),
};

/// What the operator chooses in the settings (SPEC 7.12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeSetting {
    /// Follows the OS.
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeSetting {
    pub const ALL: [ThemeSetting; 3] = [
        ThemeSetting::System,
        ThemeSetting::Dark,
        ThemeSetting::Light,
    ];

    /// `os` is what the OS reports now.
    pub fn resolve(self, os: Theme) -> Theme {
        match self {
            ThemeSetting::System => os,
            ThemeSetting::Dark => Theme::Dark,
            ThemeSetting::Light => Theme::Light,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeSetting::System => crate::labels::SYSTEM,
            ThemeSetting::Dark => crate::labels::DARK,
            ThemeSetting::Light => crate::labels::LIGHT,
        }
    }
}

std::thread_local! {
    // egui draws on one thread, and each test harness has its own thread.
    static SHOWING: std::cell::Cell<Theme> = const { std::cell::Cell::new(Theme::Dark) };
    // The blended palette while a theme change runs, else `None`.
    static BLENDED: std::cell::Cell<Option<Palette>> = const { std::cell::Cell::new(None) };
    // The egui style holds blended colors and must be set exact when the fade ends.
    static STYLE_BLENDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sets the theme of this frame. The shell calls it first, from `ctx.theme()`, so `System`
/// follows the OS.
pub fn set_showing(theme: Theme) {
    SHOWING.with(|s| s.set(theme));
    BLENDED.with(|b| b.set(None));
}

/// The palette of the theme on screen. Every color that changes with the theme comes from here;
/// the constants above are the dark values that DESIGN.md lists. During a theme change it is
/// the blend of the old and the new palette.
pub fn now() -> Palette {
    BLENDED
        .with(std::cell::Cell::get)
        .unwrap_or_else(|| *palette(SHOWING.with(std::cell::Cell::get)))
}

/// Theme change: the chrome cross-fades in this many seconds. The picture does not fade.
const THEME_FADE_S: f32 = 0.150;
/// A menu or panel fades and slides in over this many seconds.
pub const MENU_OPEN_S: f32 = 0.120;
/// It closes over this many seconds. A new press never waits for it.
pub const MENU_CLOSE_S: f32 = 0.090;
/// How far a menu or panel slides from its anchor, in px.
pub const MENU_SLIDE: f32 = 6.0;
/// Debug name of the end-of-pass hook that draws closing menus; not shown to the operator.
pub const MENU_GHOST_HOOK: &str = "anyplay_menu_ghosts";

fn blend_id() -> egui::Id {
    egui::Id::NULL.with("anyplay_theme_blend")
}

/// Sets the theme of this frame and blends the palette while it changes. The shell calls it
/// first, so `System` follows the OS. A theme change runs `THEME_FADE_S` long with ease-out and
/// requests repaints only until it ends; the first frame never fades.
pub fn begin_frame(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    crate::widgets::rule::install(&ctx);
    let theme = ctx.theme();
    SHOWING.with(|s| s.set(theme));
    let target = if theme == Theme::Light { 1.0 } else { 0.0 };
    let raw = ctx.animate_value_with_time(blend_id(), target, THEME_FADE_S);
    if raw == target {
        BLENDED.with(|b| b.set(None));
        if STYLE_BLENDED.with(|f| f.replace(false)) {
            ctx.set_style_of(theme, style_for(theme));
            ui.set_style(ctx.style_of(theme));
        }
        return;
    }
    // Ease-out along the direction of travel, so a reversal mid-fade also decelerates.
    let eased = if target == 1.0 {
        egui::emath::easing::quadratic_out(raw)
    } else {
        1.0 - egui::emath::easing::quadratic_out(1.0 - raw)
    };
    let blended = DARK.lerp(&LIGHT, eased);
    BLENDED.with(|b| b.set(Some(blended)));
    STYLE_BLENDED.with(|f| f.set(true));
    ctx.set_style_of(theme, style_from(&blended, theme == Theme::Dark));
    ui.set_style(ctx.style_of(theme));
}

pub fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Atkinson Hyperlegible Next.
    Next,
    /// Atkinson Hyperlegible Mono.
    Mono,
    /// GNU Unifont, for caption text: one look for every script. It has one weight.
    Unifont,
}

impl Face {
    pub const fn name(self) -> &'static str {
        match self {
            Face::Next => "Atkinson Hyperlegible Next",
            Face::Mono => "Atkinson Hyperlegible Mono",
            Face::Unifont => "Unifont",
        }
    }

    /// egui has no weight axis in `FontId`, so the font tickets map `weight` onto bundled files.
    pub fn family(self) -> FontFamily {
        match self {
            Face::Next => FontFamily::Proportional,
            Face::Mono => FontFamily::Monospace,
            Face::Unifont => FontFamily::Name(self.name().into()),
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
pub const TAB: TextToken = TextToken {
    face: Face::Next,
    size: 14.0,
    weight: 600,
    letter_spacing: 0.04,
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
/// The text of a segment: the button weight at the body size, so CHECKERBOARD fits its 128 px.
pub const SEGMENT: TextToken = TextToken {
    face: Face::Next,
    size: 14.0,
    weight: 600,
    letter_spacing: 0.02,
    line_height: None,
};
/// The text of the IN and OUT caps.
pub const CAP: TextToken = TextToken {
    face: Face::Next,
    size: 11.0,
    weight: 600,
    letter_spacing: 0.04,
    line_height: None,
};
pub const METER_SCALE: TextToken = TextToken {
    face: Face::Mono,
    size: 11.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};

/// The text of a cue in the CAPTIONS tab. 16 px is the pixel grid of the face.
pub const CUE: TextToken = TextToken {
    face: Face::Unifont,
    size: 16.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};
/// The times beside the cue list and its hover text.
pub const CUE_TIME: TextToken = TextToken {
    face: Face::Unifont,
    size: 12.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};

/// A word at the right end of a fact-strip caption.
pub const TAG: TextToken = TextToken {
    face: Face::Next,
    size: 11.0,
    weight: 600,
    letter_spacing: 0.06,
    line_height: None,
};

/// The caption under a transport glyph.
pub const TRANSPORT_CAPTION: TextToken = TextToken {
    face: Face::Next,
    size: 11.0,
    weight: 600,
    letter_spacing: 0.06,
    line_height: None,
};

pub const TYPOGRAPHY: &[(&str, TextToken)] = &[
    ("timecode", TIMECODE),
    ("readout", READOUT),
    ("button", BUTTON),
    ("tab", TAB),
    ("body", BODY),
    ("data", DATA),
    ("label", LABEL),
    ("segment", SEGMENT),
    ("cap", CAP),
    ("tag", TAG),
    ("transport-caption", TRANSPORT_CAPTION),
    ("meter-scale", METER_SCALE),
    ("cue", CUE),
    ("cue-time", CUE_TIME),
    ("timeline-hover", TIMELINE_HOVER_TEXT),
];

// Radii, in pixels.
pub const RADIUS_MARK: f32 = 4.0;
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_PANEL: f32 = 10.0;
pub const RADIUS_CHIP: f32 = 99.0;
pub const RADII: &[(&str, f32)] = &[
    ("mark", RADIUS_MARK),
    ("control", RADIUS_CONTROL),
    ("panel", RADIUS_PANEL),
    ("chip", RADIUS_CHIP),
];

// Spacing, the Belay scale at density 2, in pixels.
pub const SPACE_1: f32 = 2.0;
pub const SPACE_2: f32 = 4.0;
pub const SPACE_3: f32 = 7.0;
pub const SPACE_4: f32 = 9.0;
pub const SPACE_5: f32 = 14.0;
pub const SPACE_6: f32 = 16.0;
pub const SPACE_7: f32 = 18.0;
pub const SPACE_8: f32 = 22.0;
pub const SPACE_9: f32 = 28.0;
pub const SPACE_10: f32 = 38.0;
pub const SPACING: &[(&str, f32)] = &[
    ("space-1", SPACE_1),
    ("space-2", SPACE_2),
    ("space-3", SPACE_3),
    ("space-4", SPACE_4),
    ("space-5", SPACE_5),
    ("space-6", SPACE_6),
    ("space-7", SPACE_7),
    ("space-8", SPACE_8),
    ("space-9", SPACE_9),
    ("space-10", SPACE_10),
];

// Component sizes, in pixels.
pub const BUTTON_HEIGHT: f32 = 48.0;
pub const BUTTON_PAD_X: f32 = SPACE_6;
/// The kit has no control this tall: transport, SPEED and the empty-state buttons.
pub const AP_TRANSPORT_H: f32 = 64.0;
/// The widest short caption (FRAME) and 3 px each side. Nine controls share 800 px.
pub const BUTTON_TRANSPORT_WIDTH: f32 = 44.0;
/// REVERSE and FORWARD: FORWARD is the widest caption.
pub const BUTTON_TRANSPORT_WIDE_WIDTH: f32 = 66.0;
pub const BUTTON_TRANSPORT_PLAY_WIDTH: f32 = 96.0;
pub const CONTROL_H: f32 = 36.0;
pub const CONTROL_H_SM: f32 = 30.0;
pub const BUTTON_COMPACT_PAD_X: f32 = SPACE_5;
/// Wide enough for " 1.00×" in the readout style.
pub const BUTTON_SPEED_WIDTH: f32 = 84.0;
/// Mono 22 px for the time under the pointer on the timeline: twice the old 11 px tag.
pub const TIMELINE_HOVER_TEXT: TextToken = TextToken {
    face: Face::Mono,
    size: 22.0,
    weight: 600,
    letter_spacing: 0.0,
    line_height: None,
};
/// The speed dial: space left and right of the ruler, tick heights, and the Mono 16 px value
/// over the thumb. DESIGN.md gives them in the text under "Speed dial" and not as tokens.
pub const SPEED_DIAL_INSET: f32 = SPACE_6;
pub const SPEED_DIAL_TICK_LONG: f32 = 16.0;
pub const SPEED_DIAL_TICK_SHORT: f32 = 8.0;
pub const SPEED_DIAL_TEXT: TextToken = TextToken {
    face: Face::Mono,
    size: 16.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};
/// Minimum height of an annunciator row. A long label wraps and makes its row taller.
pub const ANNUNCIATOR_HEIGHT: f32 = 40.0;
pub const ALARM_SIDEBAR_WIDTH: f32 = 168.0;
pub const ALARM_SIDEBAR_PAD: f32 = SPACE_4;
pub const ALARM_LEVEL_BAR_WIDTH: f32 = 4.0;
pub const ALARM_ENTRY_PAD_Y: f32 = SPACE_3;
pub const ALARM_ENTRY_GAP: f32 = SPACE_4;
/// The line under the selected tab.
pub const TAB_LINE_HEIGHT: f32 = 2.0;
/// The tab strip, divider included.
pub const TAB_H: f32 = 40.0;
/// Each side of a tab label, less in a narrow column. The spare strip width is shared on top of it.
pub const TAB_PAD_X: f32 = 10.0;
pub const TIMELINE_HEIGHT: f32 = 44.0;
/// Free strip above the track, for the scrub tag, the IN and OUT caps and their reset buttons.
pub const TIMELINE_CAP_HEIGHT: f32 = 12.0;
pub const TIMELINE_MARK_HEIGHT: f32 = 12.0;
/// A fault of one frame, or a range narrower than this, is drawn this wide.
pub const TIMELINE_MARK_MIN_WIDTH: f32 = 4.0;
/// The to-end readout: the runtime over the time left.
pub const TIMELINE_TO_END_WIDTH: f32 = 136.0;
/// The line at each range point and the line that joins them.
pub const TIMELINE_RANGE_WIDTH: f32 = 2.0;
pub const TIMELINE_CAP_PAD_X: f32 = 3.0;
pub const TIMELINE_PLAYHEAD_WIDTH: f32 = 2.0;
pub const TIMELINE_TAG_HEIGHT: f32 = 12.0;
/// The hover time floats over the picture, above the band, at twice the size of the old tag.
pub const TIMELINE_HOVER_TAG_HEIGHT: f32 = 30.0;
/// The analyze graph: plot height, the room for the value labels at the left and the time labels
/// below, and the box that shows the stats at the pointer.
pub const GRAPH_HEIGHT: f32 = 220.0;
pub const GRAPH_AXIS_Y_WIDTH: f32 = 64.0;
pub const GRAPH_AXIS_X_HEIGHT: f32 = 22.0;
/// Seconds of file that the time axis shows while the file plays. A shorter file shows whole.
pub const GRAPH_PLAY_WINDOW_S: f64 = 60.0;
/// The arrow before a ruler label: it points at the tick of the label.
pub const TIMELINE_ARROW_WIDTH: f32 = 5.0;
pub const TIMELINE_ARROW_HEIGHT: f32 = 6.0;
pub const TIMELINE_ARROW_GAP: f32 = 2.0;
pub const TIMELINE_TAG_PAD_X: f32 = 4.0;
pub const TIMELINE_HOVER_WIDTH: f32 = 1.0;
pub const TIMELINE_TICK_WIDTH: f32 = 1.0;
pub const TIMELINE_TICK_HEIGHT: f32 = 14.0;
pub const TIMELINE_TICK_MINOR_HEIGHT: f32 = 3.0;
pub const READOUT_CELL_PAD: f32 = SPACE_4;
/// Side padding of a segment. The width is the label's or the fixed width, whichever is more.
pub const SEGMENT_PAD_X: f32 = SPACE_4;
/// The error label in the picture area is this many times the LABEL size, so it reads from across the room.
pub const ERROR_LABEL_SCALE: f32 = 2.0;
/// The right end of a caret button that holds the caret, and not the label.
pub const CARET_ZONE: f32 = CARET_WIDTH + SPACE_3;
/// The SETTINGS panel, under the SETTINGS button.
pub const SETTINGS_PANEL_WIDTH: f32 = 560.0;
/// The column at the right of each settings row: the segments or the AUDIO OUTPUT button.
pub const SETTINGS_CONTROL_WIDTH: f32 = 320.0;
/// A settings row is at least this high and grows with its text.
pub const SETTINGS_ROW_MIN_HEIGHT: f32 = 48.0;
pub const TOP_BAR_HEIGHT: f32 = 48.0;
pub const FACT_STRIP_HEIGHT: f32 = 48.0;
/// Widths of the seven cells after CODEC, which takes the rest (revision section C).
pub const FACT_CELL_WIDTHS: [f32; 7] = [128.0, 192.0, 144.0, 208.0, 184.0, 120.0, 104.0];
/// Each side of a fact cell's text. The strip has the same padding at its ends.
pub const FACT_CELL_PAD_X: f32 = SPACE_5;
/// A menu is never wider than this, however long its items are.
pub const MENU_MAX_WIDTH: f32 = 480.0;
/// Inner padding of a menu, around its items.
pub const MENU_PAD: f32 = SPACE_4;
/// Smallest gap between a menu and the window edge.
pub const MENU_EDGE_MARGIN: f32 = SPACE_4;
const SCROLL_BAR_WIDTH: f32 = 10.0;
/// Space between scrolled text and the bar, so the text does not touch it.
const SCROLL_BAR_GAP: f32 = SPACE_4;
/// Width the bar and its gap take from the rows.
pub const SCROLL_BAR_ROOM: f32 = SCROLL_BAR_WIDTH + SCROLL_BAR_GAP;
/// The default; the operator drags it from the minimum to half the window.
pub const RIGHT_COLUMN_WIDTH: f32 = 560.0;
pub const RIGHT_COLUMN_MIN_WIDTH: f32 = 440.0;
/// The transport buttons, the timecode readout and the speed button in one row.
pub const LEFT_COLUMN_MIN_WIDTH: f32 = 800.0;
/// The hit area of the handle, centered on the column's left divider.
pub const COLUMN_HANDLE_WIDTH: f32 = 8.0;
/// The hit area of the handle between the meters and the tabs, centered on the divider under the meters.
pub const METER_HANDLE_HEIGHT: f32 = 8.0;
/// The tab content never gets less than this when the operator drags the meter split.
pub const TABS_CONTENT_DRAG_MIN_HEIGHT: f32 = 160.0;
pub const METER_BAR_MIN_HEIGHT: f32 = 120.0;
pub const METER_BAR_MAX_WIDTH: f32 = 40.0;
/// The FILL / KEY / SPLIT switch in the top bar: three equal segments.
pub const ALPHA_VIEW_WIDTH: f32 = 152.0;
/// Width of the zoom minimap under the alarm list, in points. The column can make it narrower.
pub const MINIMAP_WIDTH: f32 = 160.0;
/// One square of the checkerboard, in points.
pub const ALPHA_TILE_SIZE: f32 = 16.0;

/// Wide enough for the MONITOR caption of the channel strip rows.
pub const METER_SCALE_WIDTH: f32 = 64.0;
pub const METER_CHANNEL_GAP: f32 = 2.0;
/// The clip light, and the gap under it down to the bar.
pub const METER_CLIP_HEIGHT: f32 = 8.0;
pub const METER_CLIP_ROW: f32 = 12.0;
/// One row of the channel strip (SOLO, MUTE, MONITOR), and the gap between two rows.
pub const METER_STRIP_ROW: f32 = 16.0;
pub const METER_STRIP_GAP: f32 = 2.0;
pub const METER_NUMBERS_GAP: f32 = 4.0;
pub const METER_BRACKET_GAP: f32 = 4.0;
pub const METER_BRACKET_HEIGHT: f32 = 16.0;
pub const METER_BOTTOM_PAD: f32 = 2.0;
/// The band of the volume fader, which is centered in it.
pub const METER_CONTROL_BAND: f32 = 50.0;
pub const METER_RESET_WIDTH: f32 = 52.0;
/// Labels are 12 px high, so "0" and "-6" are 12 px apart at the minimum bar and do not touch.
pub const METER_SCALE_LABEL_HEIGHT: f32 = 12.0;
/// Height of each of the two caption lines.
pub const LOUDNESS_CAPTION_HEIGHT: f32 = 18.0;
pub const LOUDNESS_CELL_HEIGHT: f32 = 36.0;
pub const LOUDNESS_PAD_TOP: f32 = 8.0;
/// The unit has its own slot, so every value ends at the same x and "dBTP" never touches the edge.
pub const LOUDNESS_UNIT_SLOT: f32 = 32.0;
/// The rule that joins parts of a line (`labels::SEPARATOR`): 1 px wide, about the cap height.
pub const RULE_WIDTH: f32 = 1.0;
pub const RULE_HEIGHT: f32 = 10.0;
/// Space each side of the rule, made of two spaces of the text.
pub const RULE_GAP: f32 = 6.0;
pub const FACT_CAPTION_HEIGHT: f32 = 14.0;
pub const FACT_VALUE_HEIGHT: f32 = 18.0;
/// Width of one OFF or ON segment.
pub const SETTINGS_SWITCH_SEGMENT_WIDTH: f32 = 60.0;
/// Below the track.
pub const TIMELINE_PLAYHEAD_OVERHANG: f32 = 4.0;
/// Above the track. The tag during a scrub sits in the strip over this part of the line.
pub const TIMELINE_PLAYHEAD_LEAD: f32 = 6.0;
pub const TIMELINE_TICK_BOTTOM_PAD: f32 = 3.0;
/// Glyph box and its gap to the caption on a transport button.
pub const BUTTON_GLYPH_BOX: f32 = 24.0;
pub const BUTTON_GLYPH_GAP: f32 = 6.0;
pub const LIVE_TAG_HEIGHT: f32 = 24.0;
pub const TIMELINE_BAND_HEIGHT: f32 = 60.0;
/// The reset X beside a set IN or OUT flag. It fits the 12 px strip.
pub const TIMELINE_RESET_ICON: f32 = 8.0;
pub const TRANSPORT_BAND_HEIGHT: f32 = 80.0;
/// Two caption lines and the 2 x 2 grid of cells with their padding.
pub const LOUDNESS_SECTION_HEIGHT: f32 = 128.0;
/// Tab content under the tab strip at the smallest tab area.
pub const TABS_CONTENT_MIN_HEIGHT: f32 = 180.0;
/// The accent border of the drop overlay.
pub const DROP_BORDER_WIDTH: f32 = 3.0;

/// The plain sizes of DESIGN.md `sizes`: strokes, carets and the fixed heights and widths inside
/// the panels. `theme_matches_design_md` checks each against the file.
pub const SIZES: &[(&str, f32)] = &[
    ("stroke", STROKE),
    ("stroke-thick", STROKE_THICK),
    ("caret-width", CARET_WIDTH),
    ("caret-height", CARET_HEIGHT),
    ("spinner-size", SPINNER_SIZE),
    ("meter-scale-width", METER_SCALE_WIDTH),
    ("meter-channel-gap", METER_CHANNEL_GAP),
    ("meter-clip-height", METER_CLIP_HEIGHT),
    ("meter-clip-row", METER_CLIP_ROW),
    ("meter-strip-row", METER_STRIP_ROW),
    ("meter-strip-gap", METER_STRIP_GAP),
    ("meter-numbers-gap", METER_NUMBERS_GAP),
    ("meter-bracket-gap", METER_BRACKET_GAP),
    ("meter-bracket-height", METER_BRACKET_HEIGHT),
    ("meter-bottom-pad", METER_BOTTOM_PAD),
    ("meter-control-band", METER_CONTROL_BAND),
    ("meter-reset-width", METER_RESET_WIDTH),
    ("meter-scale-label-height", METER_SCALE_LABEL_HEIGHT),
    ("loudness-caption-height", LOUDNESS_CAPTION_HEIGHT),
    ("loudness-cell-height", LOUDNESS_CELL_HEIGHT),
    ("loudness-pad-top", LOUDNESS_PAD_TOP),
    ("loudness-unit-slot", LOUDNESS_UNIT_SLOT),
    ("rule-width", RULE_WIDTH),
    ("rule-height", RULE_HEIGHT),
    ("rule-gap", RULE_GAP),
    ("fact-caption-height", FACT_CAPTION_HEIGHT),
    ("fact-value-height", FACT_VALUE_HEIGHT),
    (
        "settings-switch-segment-width",
        SETTINGS_SWITCH_SEGMENT_WIDTH,
    ),
    ("timeline-playhead-overhang", TIMELINE_PLAYHEAD_OVERHANG),
    ("timeline-playhead-lead", TIMELINE_PLAYHEAD_LEAD),
    ("timeline-tick-bottom-pad", TIMELINE_TICK_BOTTOM_PAD),
    ("timeline-hover-tag-height", TIMELINE_HOVER_TAG_HEIGHT),
    ("graph-height", GRAPH_HEIGHT),
    ("graph-axis-y-width", GRAPH_AXIS_Y_WIDTH),
    ("graph-axis-x-height", GRAPH_AXIS_X_HEIGHT),
    ("timeline-arrow-width", TIMELINE_ARROW_WIDTH),
    ("timeline-arrow-height", TIMELINE_ARROW_HEIGHT),
    ("timeline-arrow-gap", TIMELINE_ARROW_GAP),
    ("button-glyph-box", BUTTON_GLYPH_BOX),
    ("button-glyph-gap", BUTTON_GLYPH_GAP),
    ("live-tag-height", LIVE_TAG_HEIGHT),
    ("timeline-band-height", TIMELINE_BAND_HEIGHT),
    ("timeline-reset-icon", TIMELINE_RESET_ICON),
    ("transport-band-height", TRANSPORT_BAND_HEIGHT),
    ("loudness-section-height", LOUDNESS_SECTION_HEIGHT),
    ("tabs-content-min-height", TABS_CONTENT_MIN_HEIGHT),
    ("tabs-content-drag-min-height", TABS_CONTENT_DRAG_MIN_HEIGHT),
    ("drop-border-width", DROP_BORDER_WIDTH),
];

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
        "top-bar",
        Component {
            background: Some(SURFACE_RAISED),
            height: Some(TOP_BAR_HEIGHT),
            ..NONE
        },
    ),
    (
        "fact-strip",
        Component {
            background: Some(SURFACE_RAISED),
            height: Some(FACT_STRIP_HEIGHT),
            padding: Some((0.0, FACT_CELL_PAD_X)),
            ..NONE
        },
    ),
    (
        "fact-cell",
        Component {
            text: Some(TEXT),
            typography: Some("data"),
            padding: Some((0.0, FACT_CELL_PAD_X)),
            ..NONE
        },
    ),
    (
        "button",
        Component {
            background: Some(SURFACE_CONTROL),
            text: Some(TEXT),
            typography: Some("button"),
            rounded: Some(RADIUS_CONTROL),
            height: Some(BUTTON_HEIGHT),
            padding: Some((0.0, BUTTON_PAD_X)),
            ..NONE
        },
    ),
    (
        "button-hover",
        Component {
            background: Some(SURFACE_HOVER),
            ..NONE
        },
    ),
    (
        "button-selected",
        Component {
            background: Some(LATCH),
            text: Some(TEXT_ON_LATCH),
            ..NONE
        },
    ),
    (
        "tab",
        Component {
            typography: Some("tab"),
            height: Some(TAB_H),
            padding: Some((0.0, TAB_PAD_X)),
            ..NONE
        },
    ),
    (
        "tab-selected",
        Component {
            text: Some(CURRENT),
            ..NONE
        },
    ),
    (
        "tab-line",
        Component {
            background: Some(CURRENT),
            height: Some(TAB_LINE_HEIGHT),
            ..NONE
        },
    ),
    (
        "button-transport",
        Component {
            background: Some(SURFACE_CONTROL),
            text: Some(TEXT),
            typography: Some("transport-caption"),
            rounded: Some(RADIUS_CONTROL),
            height: Some(AP_TRANSPORT_H),
            width: Some(BUTTON_TRANSPORT_WIDTH),
            ..NONE
        },
    ),
    (
        "button-transport-wide",
        Component {
            height: Some(AP_TRANSPORT_H),
            width: Some(BUTTON_TRANSPORT_WIDE_WIDTH),
            ..NONE
        },
    ),
    (
        "button-transport-play",
        Component {
            height: Some(AP_TRANSPORT_H),
            width: Some(BUTTON_TRANSPORT_PLAY_WIDTH),
            ..NONE
        },
    ),
    (
        "button-speed",
        Component {
            background: Some(SURFACE_CONTROL),
            text: Some(TEXT),
            typography: Some("readout"),
            rounded: Some(RADIUS_CONTROL),
            height: Some(AP_TRANSPORT_H),
            width: Some(BUTTON_SPEED_WIDTH),
            ..NONE
        },
    ),
    (
        "button-compact",
        Component {
            height: Some(CONTROL_H),
            padding: Some((0.0, BUTTON_COMPACT_PAD_X)),
            ..NONE
        },
    ),
    (
        "segment",
        Component {
            background: Some(SURFACE_CONTROL),
            text: Some(TEXT),
            typography: Some("segment"),
            rounded: Some(RADIUS_CONTROL),
            height: Some(CONTROL_H),
            padding: Some((0.0, SEGMENT_PAD_X)),
            ..NONE
        },
    ),
    (
        "settings-panel",
        Component {
            background: Some(SURFACE_OVERLAY),
            rounded: Some(RADIUS_PANEL),
            width: Some(SETTINGS_PANEL_WIDTH),
            padding: Some((SPACE_4, SPACE_6)),
            ..NONE
        },
    ),
    (
        "settings-row",
        Component {
            height: Some(SETTINGS_ROW_MIN_HEIGHT),
            ..NONE
        },
    ),
    (
        "settings-control",
        Component {
            width: Some(SETTINGS_CONTROL_WIDTH),
            height: Some(CONTROL_H_SM),
            ..NONE
        },
    ),
    (
        "annunciator-off",
        Component {
            background: Some(SURFACE_BASE),
            text: Some(TEXT_DISABLED),
            rounded: Some(RADIUS_CONTROL),
            height: Some(ANNUNCIATOR_HEIGHT),
            ..NONE
        },
    ),
    (
        "annunciator",
        Component {
            background: Some(SURFACE_CONTROL),
            text: Some(TEXT),
            rounded: Some(RADIUS_CONTROL),
            height: Some(ANNUNCIATOR_HEIGHT),
            ..NONE
        },
    ),
    (
        "alarm-bar-caution",
        Component {
            background: Some(LAMP_WARN),
            width: Some(ALARM_LEVEL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "alarm-bar-warning",
        Component {
            background: Some(LAMP_ERROR),
            width: Some(ALARM_LEVEL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "alarm-sidebar",
        Component {
            background: Some(SURFACE_RAISED),
            width: Some(ALARM_SIDEBAR_WIDTH),
            padding: Some((ALARM_SIDEBAR_PAD, ALARM_SIDEBAR_PAD)),
            ..NONE
        },
    ),
    (
        "timeline",
        Component {
            background: Some(SURFACE_CONTROL),
            rounded: Some(RADIUS_CONTROL),
            height: Some(TIMELINE_HEIGHT),
            ..NONE
        },
    ),
    (
        "timeline-playhead",
        Component {
            background: Some(TEXT),
            width: Some(TIMELINE_PLAYHEAD_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-tag",
        Component {
            background: Some(TEXT),
            text: Some(SURFACE_BASE),
            typography: Some("meter-scale"),
            rounded: Some(RADIUS_MARK),
            height: Some(TIMELINE_TAG_HEIGHT),
            padding: Some((0.0, TIMELINE_TAG_PAD_X)),
            ..NONE
        },
    ),
    (
        "timeline-hover",
        Component {
            background: Some(TEXT_MUTED),
            width: Some(TIMELINE_HOVER_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-hover-tag",
        Component {
            background: Some(SURFACE_BASE),
            text: Some(TEXT),
            typography: Some("timeline-hover"),
            rounded: Some(RADIUS_MARK),
            height: Some(TIMELINE_HOVER_TAG_HEIGHT),
            padding: Some((0.0, TIMELINE_TAG_PAD_X)),
            ..NONE
        },
    ),
    (
        "timeline-mark",
        Component {
            height: Some(TIMELINE_MARK_HEIGHT),
            width: Some(TIMELINE_MARK_MIN_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-cap",
        Component {
            background: Some(TEXT_DISABLED),
            text: Some(TEXT_ON_ACCENT),
            typography: Some("cap"),
            rounded: Some(RADIUS_MARK),
            height: Some(TIMELINE_CAP_HEIGHT),
            padding: Some((0.0, TIMELINE_CAP_PAD_X)),
            ..NONE
        },
    ),
    (
        "timeline-range",
        Component {
            background: Some(ACCENT),
            width: Some(TIMELINE_RANGE_WIDTH),
            ..NONE
        },
    ),
    (
        "timeline-outside",
        Component {
            background: Some(AP_TIMELINE_OUTSIDE),
            ..NONE
        },
    ),
    (
        "timeline-to-end",
        Component {
            text: Some(TEXT_MUTED),
            typography: Some("data"),
            width: Some(TIMELINE_TO_END_WIDTH),
            ..NONE
        },
    ),
    (
        "mark-tip",
        Component {
            background: Some(SURFACE_OVERLAY),
            rounded: Some(RADIUS_PANEL),
            padding: Some((SPACE_3, SPACE_4)),
            ..NONE
        },
    ),
    (
        "timeline-tick",
        Component {
            background: Some(TEXT_MUTED),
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
            background: Some(SURFACE_BASE),
            rounded: Some(RADIUS_CONTROL),
            padding: Some((READOUT_CELL_PAD, READOUT_CELL_PAD)),
            ..NONE
        },
    ),
    (
        "menu",
        Component {
            background: Some(SURFACE_OVERLAY),
            rounded: Some(RADIUS_PANEL),
            padding: Some((MENU_PAD, MENU_PAD)),
            max_width: Some(MENU_MAX_WIDTH),
            margin: Some(MENU_EDGE_MARGIN),
            ..NONE
        },
    ),
    (
        "scroll-bar",
        Component {
            background: Some(SURFACE_BASE),
            rounded: Some(RADIUS_MARK),
            width: Some(SCROLL_BAR_WIDTH),
            ..NONE
        },
    ),
    (
        "scroll-bar-handle",
        Component {
            background: Some(EDGE),
            rounded: Some(RADIUS_MARK),
            ..NONE
        },
    ),
    (
        "scroll-bar-handle-hover",
        Component {
            background: Some(TEXT_MUTED),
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
            background: Some(TEXT_MUTED),
            ..NONE
        },
    ),
    (
        "meter-handle",
        Component {
            height: Some(METER_HANDLE_HEIGHT),
            ..NONE
        },
    ),
    (
        "meter-handle-hover",
        Component {
            background: Some(TEXT_MUTED),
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
        "meter-bar-max",
        Component {
            width: Some(METER_BAR_MAX_WIDTH),
            ..NONE
        },
    ),
    (
        "channel-label-solo",
        Component {
            background: Some(LATCH),
            text: Some(TEXT_ON_LATCH),
            rounded: Some(RADIUS_MARK),
            ..NONE
        },
    ),
    (
        "button-alpha-view",
        Component {
            height: Some(CONTROL_H),
            width: Some(ALPHA_VIEW_WIDTH),
            ..NONE
        },
    ),
    (
        "alpha-tile",
        Component {
            background: Some(AP_ALPHA_TILE_LIGHT),
            height: Some(ALPHA_TILE_SIZE),
            width: Some(ALPHA_TILE_SIZE),
            ..NONE
        },
    ),
];

/// The down-pointing triangle on a control that opens a menu.
pub const CARET_WIDTH: f32 = 9.0;
pub const CARET_HEIGHT: f32 = 5.0;
/// The spinner of a running job, drawn before its name.
pub const SPINNER_SIZE: f32 = 16.0;
/// The rim and every thin line: borders, outlines, strokes.
pub const STROKE: f32 = 1.0;
/// A line that must stand out from a rim: IN and OUT lines, the playhead.
pub const STROKE_THICK: f32 = 2.0;

impl Palette {
    /// The kit's overlay shadow, 0 8px 24px. The 1 px `shadow_rim` is drawn by the frame. It
    /// takes its color from the palette, so it follows the theme and the fade between themes.
    pub fn overlay_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: self.shadow_block,
        }
    }
}

fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px as u8)
}

fn stroke(color: Color32) -> Stroke {
    Stroke::new(1.0, color)
}

/// Install the tokens on `ctx`, dark. The app calls `apply_setting`; the dark default keeps the
/// widget tests, which read the dark tokens, independent of the machine's theme.
pub fn apply(ctx: &Context) {
    apply_setting(ctx, ThemeSetting::Dark);
}

/// `System` follows the OS through egui's own preference, so a change of the OS theme reaches the
/// next frame without a restart.
pub fn apply_setting(ctx: &Context, setting: ThemeSetting) {
    crate::widgets::rule::install(ctx);
    ctx.set_theme(match setting {
        ThemeSetting::System => ThemePreference::System,
        ThemeSetting::Dark => ThemePreference::Dark,
        ThemeSetting::Light => ThemePreference::Light,
    });
    ctx.set_style_of(Theme::Dark, style_for(Theme::Dark));
    ctx.set_style_of(Theme::Light, style_for(Theme::Light));
}

/// The dark style.
pub fn style() -> Style {
    style_for(Theme::Dark)
}

/// The style of one theme.
pub fn style_for(theme: Theme) -> Style {
    style_from(palette(theme), theme == Theme::Dark)
}

/// The style for a palette, which may be a blend during a theme change.
fn style_from(p: &Palette, dark: bool) -> Style {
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
    spacing.item_spacing = Vec2::splat(SPACE_4);
    spacing.window_margin = Margin::same(SPACE_4 as i8);
    spacing.menu_margin = Margin::same(SPACE_2 as i8);
    spacing.button_padding = Vec2::new(BUTTON_PAD_X, SPACE_4);
    spacing.interact_size = Vec2::new(CONTROL_H, CONTROL_H);
    spacing.indent = SPACE_6;
    spacing.scroll = scroll_style();

    let v = &mut style.visuals;
    v.dark_mode = dark;
    v.override_text_color = None;
    v.weak_text_color = Some(p.text_muted);
    v.hyperlink_color = p.text;
    v.faint_bg_color = p.surface_raised;
    v.extreme_bg_color = p.surface_base;
    v.text_edit_bg_color = Some(p.surface_base);
    v.warn_fg_color = p.status_warn;
    v.error_fg_color = p.status_error;
    v.window_fill = p.surface_overlay;
    v.window_stroke = stroke(p.shadow_rim);
    v.window_corner_radius = radius(RADIUS_PANEL);
    v.menu_corner_radius = radius(RADIUS_PANEL);
    v.panel_fill = p.surface_raised;
    v.window_shadow = p.overlay_shadow();
    v.popup_shadow = p.overlay_shadow();
    v.image_loading_spinners = false;
    v.slider_trailing_fill = false;
    v.text_cursor.stroke = Stroke::new(2.0, p.accent);

    // Text on a selection uses `fg_stroke`, so it must be the dark ink for the accent fill.
    v.selection.bg_fill = p.accent;
    v.selection.stroke = stroke(p.text_on_accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface_raised;
    w.noninteractive.weak_bg_fill = p.surface_raised;
    w.noninteractive.bg_stroke = stroke(p.edge_soft);
    w.noninteractive.fg_stroke = stroke(p.text);
    w.inactive.bg_fill = p.surface_control;
    w.inactive.weak_bg_fill = p.surface_control;
    w.inactive.bg_stroke = stroke(p.edge);
    w.inactive.fg_stroke = stroke(p.text);
    w.hovered.bg_fill = p.surface_hover;
    w.hovered.weak_bg_fill = p.surface_hover;
    w.hovered.bg_stroke = stroke(p.edge);
    w.hovered.fg_stroke = stroke(p.text);
    // Pressed: hover fill plus a 1 px `text` border.
    w.active.bg_fill = p.surface_hover;
    w.active.weak_bg_fill = p.surface_hover;
    w.active.bg_stroke = stroke(p.text);
    w.active.fg_stroke = stroke(p.text);
    w.open = w.hovered;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = radius(RADIUS_CONTROL);
        state.expansion = 0.0;
    }

    style
}

/// The DESIGN.md scroll bar: solid, so it takes its own width and never floats over text.
pub fn scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        bar_width: SCROLL_BAR_WIDTH,
        bar_inner_margin: SCROLL_BAR_GAP,
        bar_outer_margin: 0.0,
        handle_min_length: SPACE_8,
        ..egui::style::ScrollStyle::solid()
    }
}
