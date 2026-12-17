//! The settings of SPEC 7.12 and the camera memory, in one small JSON file in the OS config
//! directory. A missing or damaged file gives the defaults.

use crate::live::Memory;
use crate::session::{Factory, Player};
use anyplay_meters::model::Ballistics as MeterBallistics;
use anyplay_meters::targets::{Preset, Target};
use anyplay_player::{Core, Options};
use anyplay_stream::{RecentUrls, StreamSpec};
use anyplay_ui::action::Setting;
use anyplay_ui::labels;
use anyplay_ui::model::{
    AlphaBackground, AlphaView, Ballistics, BoxOpacity, CaptionColor, CaptionPosition,
    CaptionSettings, CaptionSize, CustomTarget, Decklink, LoudnessTargetKind, Ndi, PluginState,
    ScrubMode, Selector, Settings as UiSettings, Smoothing,
};
use anyplay_ui::theme::ThemeSetting;
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub play_on_open: bool,
    /// Applies at the next open.
    pub hardware_decode: bool,
    pub display_color_correction: bool,
    /// An mpv device name. `None` is the system default.
    pub audio_output: Option<String>,
    /// The right column, in whole pixels. `None` is the UI's default; the window clamps it.
    pub right_width: Option<u32>,
    /// Applies to the picture at once: the alpha pass draws it, not mpv.
    pub alpha_background: AlphaBackground,
    /// NONE is the default: nothing changes for an operator who sets nothing.
    pub loudness_target: LoudnessTargetKind,
    pub custom_target: CustomTarget,
    /// SYSTEM follows the OS.
    pub theme: ThemeSetting,
    /// The KEY / FILL / SPLIT switch of the picture.
    pub alpha_view: AlphaView,
    /// Applies at once. FAST is the default.
    pub scrub: ScrubMode,
    /// The analyze graphs. LOW is the default.
    pub smoothing: Smoothing,
    /// How the meter bars move. Applies at once.
    pub ballistics: Ballistics,
    /// The meter section height in whole pixels. `None` is the shared default; the window clamps it.
    pub meter_height: Option<u32>,
    /// INSTALL DECKLINK PLUGIN is checked. The plugin installs and runs only while it is.
    pub decklink: bool,
    /// The DeckLink output and mode as `<device id>/<mode id>`. `None` is NO OUTPUT. A card that
    /// is gone stays here, because it may come back.
    pub output: Option<String>,
    /// INSTALL NDI PLUGIN is checked. The plugin installs and runs only while it is.
    pub ndi: bool,
    /// OPEN STREAM's list, newest first. Never a passphrase or a password: each URL is the
    /// stream's `recent_url`, and a loaded entry is cleaned again.
    pub recent_streams: Vec<String>,
    /// The CAPTIONS group. Style applies at once, CAPTIONS ON or OFF at the next open.
    pub captions: CaptionSettings,
}

fn ballistics_word(b: Ballistics) -> &'static str {
    match b {
        Ballistics::DigitalPeak => "digital_peak",
        Ballistics::Vu => "vu",
        Ballistics::PpmI => "ppm_type_1",
        Ballistics::PpmII => "ppm_type_2",
    }
}

/// One row of the OUTPUT list: what the helper reported for a card output and one of its modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputChoice {
    pub id: String,
    pub label: String,
}

/// The words of the settings file, so the file stays readable and a label change cannot break it.
fn alpha_background_word(a: AlphaBackground) -> &'static str {
    match a {
        AlphaBackground::Checkerboard => "checkerboard",
        AlphaBackground::Black => "black",
        AlphaBackground::White => "white",
        AlphaBackground::Gray => "gray",
    }
}

fn scrub_word(m: ScrubMode) -> &'static str {
    match m {
        ScrubMode::Speed => "speed",
        ScrubMode::Quality => "quality",
    }
}

fn smoothing_word(s: Smoothing) -> &'static str {
    match s {
        Smoothing::Off => "off",
        Smoothing::Low => "low",
        Smoothing::High => "high",
    }
}

/// The words of the file. SPLIT was FILL + KEY, saved as `fill_key`, so a file from before still loads.
fn alpha_view_word(v: AlphaView) -> &'static str {
    match v {
        AlphaView::Fill => "fill",
        AlphaView::Key => "key",
        AlphaView::Split => "split",
    }
}

fn alpha_view_from_word(w: &str) -> Option<AlphaView> {
    match w {
        "fill" => Some(AlphaView::Fill),
        "key" => Some(AlphaView::Key),
        "split" | "fill_key" => Some(AlphaView::Split),
        _ => None,
    }
}

fn theme_word(t: ThemeSetting) -> &'static str {
    match t {
        ThemeSetting::System => "system",
        ThemeSetting::Dark => "dark",
        ThemeSetting::Light => "light",
    }
}

fn loudness_target_word(k: LoudnessTargetKind) -> &'static str {
    match k {
        LoudnessTargetKind::None => "none",
        LoudnessTargetKind::R128 => "r128",
        LoudnessTargetKind::Atsc => "atsc",
        LoudnessTargetKind::Streaming14 => "streaming14",
        LoudnessTargetKind::Streaming16 => "streaming16",
        LoudnessTargetKind::Custom => "custom",
    }
}

/// A value of the file that is not a whole number in `range` keeps the default.
fn caption_size_word(v: CaptionSize) -> &'static str {
    match v {
        CaptionSize::S => "s",
        CaptionSize::M => "m",
        CaptionSize::L => "l",
        CaptionSize::Xl => "xl",
    }
}

fn caption_color_word(v: CaptionColor) -> &'static str {
    match v {
        CaptionColor::White => "white",
        CaptionColor::Yellow => "yellow",
        CaptionColor::Green => "green",
        CaptionColor::Cyan => "cyan",
    }
}

fn box_opacity_word(v: BoxOpacity) -> &'static str {
    match v {
        BoxOpacity::P25 => "25",
        BoxOpacity::P50 => "50",
        BoxOpacity::P75 => "75",
        BoxOpacity::P100 => "100",
    }
}

fn caption_position_word(v: CaptionPosition) -> &'static str {
    match v {
        CaptionPosition::File => "file",
        CaptionPosition::Bottom => "bottom",
        CaptionPosition::Top => "top",
    }
}

/// Each value of the group that is missing or damaged keeps its default.
fn captions_from_json(v: Option<&Value>) -> CaptionSettings {
    let d = CaptionSettings::default();
    let Some(v) = v else {
        return d;
    };
    let flag = |k: &str, default: bool| v.get(k).and_then(Value::as_bool).unwrap_or(default);
    fn word<T: Copy>(v: &Value, k: &str, all: &[T], name: fn(T) -> &'static str, d: T) -> T {
        v.get(k)
            .and_then(Value::as_str)
            .and_then(|w| all.iter().copied().find(|x| name(*x) == w))
            .unwrap_or(d)
    }
    CaptionSettings {
        on: flag("on", d.on),
        size: word(v, "size", &CaptionSize::ALL, caption_size_word, d.size),
        text: word(v, "text", &CaptionColor::ALL, caption_color_word, d.text),
        box_on: flag("box", d.box_on),
        box_opacity: word(
            v,
            "box_opacity",
            &BoxOpacity::ALL,
            box_opacity_word,
            d.box_opacity,
        ),
        outline: flag("outline", d.outline),
        position: word(
            v,
            "position",
            &CaptionPosition::ALL,
            caption_position_word,
            d.position,
        ),
    }
}

fn captions_to_json(c: &CaptionSettings) -> Value {
    json!({
        "on": c.on,
        "size": caption_size_word(c.size),
        "text": caption_color_word(c.text),
        "box": c.box_on,
        "box_opacity": box_opacity_word(c.box_opacity),
        "outline": c.outline,
        "position": caption_position_word(c.position),
    })
}

fn tenths(v: &Value, key: &str, range: (i32, i32), default: i32) -> i32 {
    v.get(key)
        .and_then(Value::as_i64)
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| (range.0..=range.1).contains(n))
        .unwrap_or(default)
}

fn custom_target_from_json(v: Option<&Value>) -> CustomTarget {
    let d = CustomTarget::default();
    let Some(v) = v.filter(|v| v.is_object()) else {
        return d;
    };
    CustomTarget {
        integrated_tenths: tenths(
            v,
            "integrated_tenths",
            CustomTarget::INTEGRATED_RANGE,
            d.integrated_tenths,
        ),
        tolerance_tenths: tenths(
            v,
            "tolerance_tenths",
            CustomTarget::TOLERANCE_RANGE,
            d.tolerance_tenths,
        ),
        true_peak_tenths: tenths(
            v,
            "true_peak_tenths",
            CustomTarget::TRUE_PEAK_RANGE,
            d.true_peak_tenths,
        ),
    }
}

/// Wider than any screen: a larger number in the file is damage, not a width.
const RIGHT_WIDTH_LIMIT: u64 = 16_384;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

impl Settings {
    /// Each value that has the wrong type keeps its default.
    fn from_json(v: &Value) -> Settings {
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        Settings {
            play_on_open: flag("play_on_open"),
            hardware_decode: flag("hardware_decode"),
            display_color_correction: flag("display_color_correction"),
            audio_output: v
                .get("audio_output")
                .and_then(Value::as_str)
                .map(str::to_owned),
            right_width: v
                .get("right_width")
                .and_then(Value::as_u64)
                .filter(|w| (1..=RIGHT_WIDTH_LIMIT).contains(w))
                .map(|w| w as u32),
            alpha_background: v
                .get("alpha_background")
                .and_then(Value::as_str)
                .and_then(|w| {
                    AlphaBackground::ALL
                        .into_iter()
                        .find(|a| alpha_background_word(*a) == w)
                })
                .unwrap_or_default(),
            decklink: flag("decklink"),
            output: v.get("output").and_then(Value::as_str).map(str::to_owned),
            ndi: flag("ndi"),
            theme: v
                .get("theme")
                .and_then(Value::as_str)
                .and_then(|w| ThemeSetting::ALL.into_iter().find(|t| theme_word(*t) == w))
                .unwrap_or_default(),
            alpha_view: v
                .get("alpha_view")
                .and_then(Value::as_str)
                .and_then(alpha_view_from_word)
                .unwrap_or_default(),
            scrub: v
                .get("scrub")
                .and_then(Value::as_str)
                .and_then(|w| ScrubMode::ALL.into_iter().find(|m| scrub_word(*m) == w))
                .unwrap_or_default(),
            smoothing: v
                .get("smoothing")
                .and_then(Value::as_str)
                .and_then(|w| Smoothing::ALL.into_iter().find(|s| smoothing_word(*s) == w))
                .unwrap_or_default(),
            ballistics: v
                .get("ballistics")
                .and_then(Value::as_str)
                .and_then(|w| {
                    Ballistics::ALL
                        .into_iter()
                        .find(|b| ballistics_word(*b) == w)
                })
                .unwrap_or_default(),
            meter_height: v
                .get("meter_height")
                .and_then(Value::as_u64)
                .filter(|h| (1..=RIGHT_WIDTH_LIMIT).contains(h))
                .map(|h| h as u32),
            loudness_target: v
                .get("loudness_target")
                .and_then(Value::as_str)
                .and_then(|w| {
                    LoudnessTargetKind::ALL
                        .into_iter()
                        .find(|k| loudness_target_word(*k) == w)
                })
                .unwrap_or_default(),
            custom_target: custom_target_from_json(v.get("custom_target")),
            captions: captions_from_json(v.get("captions")),
            recent_streams: RecentUrls::from_saved(
                v.get("recent_streams")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
            )
            .urls()
            .to_vec(),
        }
    }

    pub fn meter_height(&self) -> Option<f32> {
        self.meter_height.map(|h| h as f32)
    }

    /// The rules for the meter model: the UI crate holds the choice, the meters crate the maths.
    pub fn meter_ballistics(&self) -> MeterBallistics {
        match self.ballistics {
            Ballistics::DigitalPeak => MeterBallistics::DigitalPeak,
            Ballistics::Vu => MeterBallistics::Vu,
            Ballistics::PpmI => MeterBallistics::PpmTypeI,
            Ballistics::PpmII => MeterBallistics::PpmTypeII,
        }
    }

    /// The target to check against, or `None` for NONE.
    pub fn target(&self) -> Option<Target> {
        let c = self.custom_target;
        match self.loudness_target {
            LoudnessTargetKind::None => None,
            LoudnessTargetKind::R128 => Some(Target::preset(Preset::R128)),
            LoudnessTargetKind::Atsc => Some(Target::preset(Preset::Atsc)),
            LoudnessTargetKind::Streaming14 => Some(Target::preset(Preset::Streaming14)),
            LoudnessTargetKind::Streaming16 => Some(Target::preset(Preset::Streaming16)),
            LoudnessTargetKind::Custom => Some(Target::custom(
                f64::from(c.integrated_tenths) / 10.0,
                f64::from(c.tolerance_tenths) / 10.0,
                f64::from(c.true_peak_tenths) / 10.0,
            )),
        }
    }

    pub fn right_width(&self) -> Option<f32> {
        self.right_width.map(|w| w as f32)
    }

    /// The sheet's index 0 is the system device, then the listed devices.
    pub fn apply(&mut self, s: Setting, devices: &[AudioDevice]) {
        match s {
            Setting::PlayOnOpen(on) => self.play_on_open = on,
            Setting::HardwareDecode(on) => self.hardware_decode = on,
            Setting::DisplayColorCorrection(on) => self.display_color_correction = on,
            Setting::AudioOutput(i) => {
                self.audio_output = i
                    .checked_sub(1)
                    .and_then(|i| devices.get(i))
                    .map(|d| d.name.clone());
            }
            Setting::AlphaBackground(a) => self.alpha_background = a,
            Setting::Scrub(m) => self.scrub = m,
            Setting::Smoothing(m) => self.smoothing = m,
            Setting::Ballistics(b) => self.ballistics = b,
            Setting::AlphaView(v) => self.alpha_view = v,
            Setting::Theme(t) => self.theme = t,
            Setting::InstallDecklink(on) => self.decklink = on,
            Setting::InstallNdi(on) => self.ndi = on,
            // The index means a row of the helper's list, which `apply_output` has.
            Setting::Output(_) => {}
            Setting::LoudnessTarget(k) => self.loudness_target = k,
            Setting::Captions(c) => self.captions = c,
            Setting::CustomTarget(c) => {
                self.custom_target = CustomTarget {
                    integrated_tenths: c.integrated_tenths.clamp(
                        CustomTarget::INTEGRATED_RANGE.0,
                        CustomTarget::INTEGRATED_RANGE.1,
                    ),
                    tolerance_tenths: c.tolerance_tenths.clamp(
                        CustomTarget::TOLERANCE_RANGE.0,
                        CustomTarget::TOLERANCE_RANGE.1,
                    ),
                    true_peak_tenths: c.true_peak_tenths.clamp(
                        CustomTarget::TRUE_PEAK_RANGE.0,
                        CustomTarget::TRUE_PEAK_RANGE.1,
                    ),
                };
            }
        }
    }

    /// Index 0 of the OUTPUT list is NO OUTPUT, then one row for each of `outputs`.
    pub fn apply_output(&mut self, i: usize, outputs: &[OutputChoice]) {
        self.output = i
            .checked_sub(1)
            .and_then(|i| outputs.get(i))
            .map(|o| o.id.clone());
    }

    /// The core options for the next open. A device that the system no longer lists is the
    /// system default, and a name from the file never reaches mpv unchecked.
    pub fn options(&self, devices: &[AudioDevice]) -> Options {
        let mut o = Options {
            hwdec: self.hardware_decode,
            icc_profile: self.display_color_correction,
            ..Options::default()
        };
        if let Some(name) = self
            .audio_output
            .as_ref()
            .filter(|n| devices.iter().any(|d| &d.name == *n))
        {
            o.extra.push(("audio-device".into(), name.clone()));
        }
        o.extra.extend(crate::captions::mpv_options(
            &self.captions,
            crate::captions::fonts_dir().as_deref(),
        ));
        o
    }

    pub fn view(&self, devices: &[AudioDevice]) -> UiSettings {
        // No helper is published and the installers are not wired yet, so both rows say so.
        let decklink = Decklink {
            state: PluginState::NotAvailable,
            ..Decklink::default()
        };
        self.view_with(devices, decklink, &[])
    }

    pub fn view_with(
        &self,
        devices: &[AudioDevice],
        decklink: Decklink,
        outputs: &[OutputChoice],
    ) -> UiSettings {
        let mut output_options = vec![labels::NO_OUTPUT.to_owned()];
        output_options.extend(outputs.iter().map(|o| o.label.clone()));
        let output_selected = self
            .output
            .as_ref()
            .and_then(|id| outputs.iter().position(|o| &o.id == id))
            .map_or(0, |i| i + 1);
        let mut options = vec![labels::SYSTEM_DEVICE.to_owned()];
        options.extend(devices.iter().map(|d| d.description.clone()));
        let selected = self
            .audio_output
            .as_ref()
            .and_then(|n| devices.iter().position(|d| &d.name == n))
            .map_or(0, |i| i + 1);
        UiSettings {
            play_on_open: self.play_on_open,
            hardware_decode: self.hardware_decode,
            display_color_correction: self.display_color_correction,
            audio_output: Selector {
                options,
                selected: Some(selected),
            },
            alpha_background: self.alpha_background,
            scrub: self.scrub,
            smoothing: self.smoothing,
            ballistics: self.ballistics,
            lut: anyplay_ui::model::LutView::default(),
            theme: self.theme,
            decklink,
            output: Selector {
                options: output_options,
                selected: Some(output_selected),
            },
            ndi: Ndi {
                state: PluginState::NotAvailable,
                ..Ndi::default()
            },
            loudness_target: self.loudness_target,
            custom_target: self.custom_target,
            captions: self.captions,
        }
    }
}

/// mpv's `audio-device-list`, without the automatic entry that the sheet shows as the system
/// device. Anything that is not a list of named devices gives an empty list.
pub fn parse_audio_devices(json: &str) -> Vec<AudioDevice> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?;
            if name == "auto" || name.is_empty() {
                return None;
            }
            let description = d
                .get("description")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or(name);
            Some(AudioDevice {
                name: name.to_owned(),
                description: description.to_owned(),
            })
        })
        .collect()
}

/// Asks mpv, through a core that plays nothing and is destroyed here. Read when the sheet opens.
pub fn audio_devices() -> Vec<AudioDevice> {
    let Ok(core) = Core::create(&Options::null()) else {
        return Vec::new();
    };
    let list = core
        .property_string("audio-device-list")
        .map(|s| parse_audio_devices(&s))
        .unwrap_or_default();
    let _ = core.destroy();
    list
}

/// The factory of a session: it reads the options when a player is made, so a change reaches the
/// next open and never the core that is running.
pub fn factory(
    options: Arc<Mutex<Options>>,
    make: impl Fn(&Options) -> Result<Box<dyn Player>, String> + 'static,
) -> Factory {
    Box::new(move || {
        let o = options.lock().unwrap_or_else(|e| e.into_inner()).clone();
        make(&o)
    })
}

pub const FILE_NAME: &str = "settings.json";

/// The file, and the rule for when it is written.
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// `ANYPLAY_CONFIG_DIR` first, for tests.
    pub fn default_path() -> Option<PathBuf> {
        let dir = if let Some(d) = std::env::var_os("ANYPLAY_CONFIG_DIR") {
            PathBuf::from(d)
        } else if cfg!(target_os = "macos") {
            PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/AnyPlay")
        } else if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?).join("AnyPlay")
        } else if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(x).join("anyplay")
        } else {
            PathBuf::from(std::env::var_os("HOME")?).join(".config/anyplay")
        };
        Some(dir.join(FILE_NAME))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> (Settings, Memory) {
        let parsed = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .filter(Value::is_object);
        match parsed {
            Some(v) => (
                Settings::from_json(&v),
                v.get("live").map(Memory::from_json).unwrap_or_default(),
            ),
            None => (Settings::default(), Memory::default()),
        }
    }

    /// Writes a temporary file beside the target and renames it, so a reader or a crash never
    /// sees half a file.
    pub fn save(&self, settings: &Settings, memory: &Memory) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&json!({
            "settings_version": 1,
            "play_on_open": settings.play_on_open,
            "hardware_decode": settings.hardware_decode,
            "display_color_correction": settings.display_color_correction,
            "audio_output": settings.audio_output,
            "right_width": settings.right_width,
            "alpha_background": alpha_background_word(settings.alpha_background),
            "scrub": scrub_word(settings.scrub),
            "smoothing": smoothing_word(settings.smoothing),
            "ballistics": ballistics_word(settings.ballistics),
            "meter_height": settings.meter_height,
            "alpha_view": alpha_view_word(settings.alpha_view),
            "theme": theme_word(settings.theme),
            "decklink": settings.decklink,
            "output": settings.output,
            "ndi": settings.ndi,
            "loudness_target": loudness_target_word(settings.loudness_target),
            "custom_target": {
                "integrated_tenths": settings.custom_target.integrated_tenths,
                "tolerance_tenths": settings.custom_target.tolerance_tenths,
                "true_peak_tenths": settings.custom_target.true_peak_tenths,
            },
            "recent_streams": settings.recent_streams,
            "captions": captions_to_json(&settings.captions),
            "live": memory.to_json(),
        }))
        .map_err(io::Error::other)?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let result = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

/// The settings in use, and the one rule for the file: it is written when the sheet closes after
/// a change, when a camera pairing changes, and when a drag of the right column ends with a new
/// width. Nothing else writes it.
pub struct Persist {
    store: Option<Store>,
    pub settings: Settings,
    dirty: bool,
}

impl Persist {
    /// `store: None` keeps everything in memory (test runs of the binary).
    pub fn new(store: Option<Store>) -> (Self, Memory) {
        let (settings, memory) = store.as_ref().map(Store::load).unwrap_or_default();
        (
            Self {
                store,
                settings,
                dirty: false,
            },
            memory,
        )
    }

    pub fn set(&mut self, s: Setting, devices: &[AudioDevice]) {
        let before = self.settings.clone();
        self.settings.apply(s, devices);
        self.dirty |= self.settings != before;
    }

    pub fn sheet_closed(&mut self, memory: &Memory) {
        if self.dirty {
            self.save(memory);
        }
    }

    /// The UI sends this once, at the end of a drag or on the reset, so it writes at once.
    pub fn set_right_width(&mut self, width: f32, memory: &Memory) {
        if !(width.is_finite() && width >= 1.0) {
            return;
        }
        let width = Some((width.round() as u64).min(RIGHT_WIDTH_LIMIT) as u32);
        if self.settings.right_width != width {
            self.settings.right_width = width;
            self.save(memory);
        }
    }

    /// The UI sends this once, at the end of a drag or on the reset (`None`), so it writes at once.
    pub fn set_meter_height(&mut self, height: Option<f32>, memory: &Memory) {
        let height = match height {
            Some(h) if h.is_finite() && h >= 1.0 => {
                Some((h.round() as u64).min(RIGHT_WIDTH_LIMIT) as u32)
            }
            Some(_) => return,
            None => None,
        };
        if self.settings.meter_height != height {
            self.settings.meter_height = height;
            self.save(memory);
        }
    }

    /// OPEN STREAM ran: the URL goes to the top of the list, without its secrets.
    pub fn stream_opened(&mut self, spec: &StreamSpec, memory: &Memory) {
        let mut recent = RecentUrls::from_saved(self.settings.recent_streams.clone());
        recent.push(spec);
        let urls = recent.urls().to_vec();
        if urls != self.settings.recent_streams {
            self.settings.recent_streams = urls;
            self.save(memory);
        }
    }

    pub fn pairing_changed(&mut self, memory: &Memory) {
        self.save(memory);
    }

    fn save(&mut self, memory: &Memory) {
        let Some(store) = &self.store else { return };
        match store.save(&self.settings, memory) {
            Ok(()) => self.dirty = false,
            Err(e) => eprintln!("settings: cannot save {}: {e}", store.path().display()),
        }
    }
}
