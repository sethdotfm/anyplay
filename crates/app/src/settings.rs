//! The settings of SPEC 7.12 and the camera memory, in one small JSON file in the folder of
//! SPEC 13.1. A missing or damaged file gives the defaults, and a save keeps a copy of a damaged one.

use crate::live::Memory;
use crate::lut::Slot;
use crate::session::{Factory, Player};
use anyplay_meters::model::Ballistics as MeterBallistics;
use anyplay_meters::targets::{Preset, Target};
use anyplay_player::{Core, Options};
use anyplay_probe::Transform;
use anyplay_stream::{RecentUrls, StreamSpec};
use anyplay_ui::action::Setting;
use anyplay_ui::labels;
use anyplay_ui::model::{
    AlphaBackground, AlphaView, Ballistics, CaptionColor, CaptionPosition, CaptionSettings,
    CaptionSize, CustomTarget, Decklink, LoudnessTargetKind, Ndi, PluginState, PortableState,
    PortableView, ScrubMode, Selector, Settings as UiSettings, Smoothing, hex_color_text,
    parse_hex_color,
};
use anyplay_ui::theme::ThemeSetting;
use anyplay_ui::workspace::Workspace;
use serde_json::{Map, Value, json};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    /// Where each unit is, as `workspace::to_json` writes it. `None` is the default layout.
    pub workspace: Option<Value>,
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
    /// The files that opened, newest first, as full paths. At most `RECENT_FILES`.
    pub recent_files: Vec<String>,
    /// The operator's file in each slot of LOG TO 709. `None` is no file. A file of the LUT
    /// folder is its name alone, so a portable folder works from any drive (ADR 0014).
    pub lut_slots: [Option<String>; 4],
    /// The factory LUT of another place in each slot with no file. A key of its own, so that an
    /// older version keeps it and still reads `lut_slots`.
    pub lut_slot_builtins: [Option<Transform>; 4],
    /// The CAPTIONS section. Applies at once.
    pub captions: CaptionSettings,
}

/// The length of the recent file list in the settings file and in the OPEN menu's source.
pub const RECENT_FILES: usize = 10;

/// `path` at the top of `list`, once, and the list cut to `RECENT_FILES`.
pub fn push_recent_file(list: &[String], path: &str) -> Vec<String> {
    std::iter::once(path.to_owned())
        .chain(list.iter().filter(|p| p.as_str() != path).cloned())
        .take(RECENT_FILES)
        .collect()
}

/// A slot that is not a string is its built-in, and the others keep their files.
fn lut_slots_from_json(v: Option<&Value>) -> [Option<String>; 4] {
    std::array::from_fn(|i| {
        v?.get(i)?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

/// An unknown word, or the slot's own factory LUT, is `None`.
fn lut_builtins_from_json(v: Option<&Value>) -> [Option<Transform>; 4] {
    std::array::from_fn(|i| {
        let t = Transform::from_id(v?.get(i)?.as_str()?)?;
        (t != Transform::ALL[i]).then_some(t)
    })
}

/// The keys that together say what the slots hold.
const LUT_KEYS: [&str; 2] = ["lut_slots", "lut_slot_builtins"];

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
        CaptionColor::Hex => "hex",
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
        size: word(v, "size", &CaptionSize::ALL, caption_size_word, d.size),
        text: word(v, "text", &CaptionColor::ALL, caption_color_word, d.text),
        box_on: flag("box", d.box_on),
        hex: v
            .get("hex")
            .and_then(Value::as_str)
            .and_then(parse_hex_color)
            .unwrap_or(d.hex),
        box_opacity: v
            .get("box_opacity")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| *n <= 100)
            .unwrap_or(d.box_opacity),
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
        "size": caption_size_word(c.size),
        "text": caption_color_word(c.text),
        "box": c.box_on,
        "hex": hex_color_text(c.hex),
        "box_opacity": c.box_opacity,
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
    /// Each value that has the wrong type keeps its default. `own` holds the `OWN_KEYS`.
    fn from_json(v: &Value, own: &Value) -> Settings {
        let bool_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let flag = |k: &str| bool_of(v, k);
        let own_flag = |k: &str| bool_of(own, k);
        Settings {
            play_on_open: flag("play_on_open"),
            hardware_decode: own_flag("hardware_decode"),
            display_color_correction: flag("display_color_correction"),
            audio_output: own
                .get("audio_output")
                .and_then(Value::as_str)
                .map(str::to_owned),
            right_width: own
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
            decklink: own_flag("decklink"),
            output: own.get("output").and_then(Value::as_str).map(str::to_owned),
            ndi: own_flag("ndi"),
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
            meter_height: own
                .get("meter_height")
                .and_then(Value::as_u64)
                .filter(|h| (1..=RIGHT_WIDTH_LIMIT).contains(h))
                .map(|h| h as u32),
            workspace: own.get("workspace").filter(|w| w.is_object()).cloned(),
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
            recent_files: own
                .get("recent_files")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .filter(|p| !p.is_empty())
                        .take(RECENT_FILES)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            lut_slots: lut_slots_from_json(v.get("lut_slots")),
            lut_slot_builtins: lut_builtins_from_json(v.get("lut_slot_builtins")),
        }
    }

    /// The values that follow the settings file from computer to computer.
    fn shared_json(&self) -> Value {
        json!({
            "play_on_open": self.play_on_open,
            "display_color_correction": self.display_color_correction,
            "alpha_background": alpha_background_word(self.alpha_background),
            "scrub": scrub_word(self.scrub),
            "smoothing": smoothing_word(self.smoothing),
            "ballistics": ballistics_word(self.ballistics),
            "alpha_view": alpha_view_word(self.alpha_view),
            "theme": theme_word(self.theme),
            "loudness_target": loudness_target_word(self.loudness_target),
            "custom_target": {
                "integrated_tenths": self.custom_target.integrated_tenths,
                "tolerance_tenths": self.custom_target.tolerance_tenths,
                "true_peak_tenths": self.custom_target.true_peak_tenths,
            },
            "recent_streams": self.recent_streams,
            "lut_slots": self.lut_slots,
            "lut_slot_builtins": self.lut_slot_builtins.map(|t| t.map(Transform::id)),
            "captions": captions_to_json(&self.captions),
        })
    }

    /// The values that stay with one computer: its devices, screen, plugins and paths. The keys
    /// are `OWN_KEYS`.
    fn own_json(&self, memory: &Memory) -> Value {
        json!({
            "hardware_decode": self.hardware_decode,
            "audio_output": self.audio_output,
            "right_width": self.right_width,
            "meter_height": self.meter_height,
            "workspace": self.workspace,
            "decklink": self.decklink,
            "output": self.output,
            "ndi": self.ndi,
            "recent_files": self.recent_files,
            "live": memory.to_json(),
        })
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
            // `app` knows the system.
            color_picker: false,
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
            portable: PortableView::default(),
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
/// The portable data folder: when it is beside the app, the settings live in it (ADR 0014).
pub const DATA_DIR: &str = "AnyPlay Data";
/// The folder of `.cube` files that LOAD lists, beside the settings file.
pub const LUTS_DIR: &str = "LUTs";

/// `settings.json` holds one section for each computer under this key.
const COMPUTERS: &str = "computers";
const SETTINGS_VERSION: u64 = 2;
/// The keys of a computer's section. A version 1 file has them at the top level.
const OWN_KEYS: [&str; 10] = [
    "hardware_decode",
    "audio_output",
    "right_width",
    "meter_height",
    "workspace",
    "decklink",
    "output",
    "ndi",
    "recent_files",
    "live",
];

/// The settings folder: `ANYPLAY_CONFIG_DIR` (tests), then `AnyPlay Data` beside the app or one
/// folder up when it exists, then the OS folder for `os`. Only `Persist::make_portable` makes
/// the portable folder.
pub fn config_dir(
    exe: Option<&Path>,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
    os: &str,
) -> Option<PathBuf> {
    if let Some(d) = var("ANYPLAY_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    if let Some(d) = exe.and_then(existing_portable_dir) {
        return Some(d);
    }
    let home = || var("HOME").map(PathBuf::from);
    match os {
        "macos" => Some(home()?.join("Library/Application Support/AnyPlay")),
        "windows" => Some(PathBuf::from(var("APPDATA")?).join("AnyPlay")),
        _ => match var("XDG_CONFIG_HOME") {
            Some(x) => Some(PathBuf::from(x).join("anyplay")),
            None => Some(home()?.join(".config/anyplay")),
        },
    }
}

/// The folder that holds the app: that of `AnyPlay.app` on macOS, never inside the bundle (a
/// write there breaks its signature), and that of `AnyPlay.exe` elsewhere.
fn holder(exe: &Path) -> Option<&Path> {
    exe.ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
        .unwrap_or(exe)
        .parent()
}

/// `AnyPlay Data` beside the app.
pub fn portable_dir(exe: &Path) -> Option<PathBuf> {
    Some(holder(exe)?.join(DATA_DIR))
}

/// The portable folder in use: beside the app, then one folder up, where a Mac copy and a
/// Windows copy on one drive both find it.
fn existing_portable_dir(exe: &Path) -> Option<PathBuf> {
    let beside = holder(exe)?;
    [Some(beside), beside.parent()]
        .into_iter()
        .flatten()
        .map(|d| d.join(DATA_DIR))
        .find(|d| d.is_dir())
}

/// Where MAKE PORTABLE puts the folder. The Windows package is a folder whose name has the
/// version, so there it goes beside that folder: the next version and a Mac copy find it too.
pub fn new_portable_dir(exe: &Path) -> Option<PathBuf> {
    let beside = holder(exe)?;
    let bare_exe = exe.parent() == Some(beside);
    let place = beside.parent().filter(|_| bare_exe).unwrap_or(beside);
    Some(place.join(DATA_DIR))
}

/// The portable folder in use or to make. `None` when `ANYPLAY_CONFIG_DIR` rules.
pub fn portable_target(
    exe: Option<&Path>,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    if var("ANYPLAY_CONFIG_DIR").is_some() {
        return None;
    }
    let exe = exe?;
    existing_portable_dir(exe).or_else(|| new_portable_dir(exe))
}

/// FNV-1a. The file keeps the result, so it must not change with the Rust version.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The hardware UUID: a Mac's host name can change with the network.
#[cfg(target_os = "macos")]
fn computer_name() -> Option<Vec<u8>> {
    let mut id = [0u8; 16];
    let wait = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    // SAFETY: `id` is the 16 bytes of a uuid_t, and both pointers live through the call.
    let ok = unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } == 0;
    ok.then(|| id.to_vec())
}

#[cfg(not(target_os = "macos"))]
fn computer_name() -> Option<Vec<u8>> {
    let name = std::env::var_os("COMPUTERNAME")?;
    Some(name.to_string_lossy().into_owned().into_bytes())
}

/// Names this computer in the settings file. A hash, so a USB drive does not carry the names of
/// the computers it was in.
fn computer_id() -> String {
    let os = std::env::consts::OS;
    match computer_name() {
        Some(n) => format!("{os}-{:016x}", hash(&n)),
        None => os.to_owned(),
    }
}

/// How long a save waits for the save of another window. It runs on the window thread.
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// The file, and the rule for when it is written.
pub struct Store {
    path: PathBuf,
    computer: String,
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self::for_computer(path, computer_id())
    }

    /// As `new` on the computer `computer`, so a test can be two computers.
    pub fn for_computer(path: PathBuf, computer: String) -> Self {
        Self { path, computer }
    }

    pub fn default_path() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok();
        let dir = config_dir(
            exe.as_deref(),
            |k| std::env::var_os(k),
            std::env::consts::OS,
        )?;
        Some(dir.join(FILE_NAME))
    }

    /// The `LUTs` folder beside the settings file (SPEC 7.14).
    pub fn luts_dir(&self) -> Option<PathBuf> {
        Some(self.path.parent()?.join(LUTS_DIR))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where a save puts a damaged file.
    fn damaged_path(&self) -> PathBuf {
        self.path.with_extension("json.bad")
    }

    pub fn load(&self) -> (Settings, Memory) {
        self.parse(&Value::Object(
            self.read().ok().flatten().unwrap_or_default(),
        ))
    }

    fn parse(&self, v: &Value) -> (Settings, Memory) {
        let own = self.own(v);
        (
            Settings::from_json(v, own),
            own.get("live").map(Memory::from_json).unwrap_or_default(),
        )
    }

    /// The section of this computer, or the top level of a file that has none for it.
    fn own<'a>(&self, v: &'a Value) -> &'a Value {
        v.get(COMPUTERS)
            .and_then(|c| c.get(&self.computer))
            .filter(|o| o.is_object())
            .unwrap_or(v)
    }

    /// A missing or empty file has no values, and a damaged one is `None`. A file that is there
    /// but cannot be read is an error, so a save never replaces what it did not see.
    fn read(&self) -> io::Result<Option<Map<String, Value>>> {
        let bytes = match std::fs::read(&self.path) {
            Ok(b) if !b.is_empty() => b,
            Ok(_) => return Ok(Some(Map::new())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some(Map::new())),
            Err(e) => return Err(e),
        };
        Ok(match serde_json::from_slice(&bytes) {
            Ok(Value::Object(o)) => Some(o),
            _ => None,
        })
    }

    /// Hold it from the read of the file to its write, so that windows save one after the other.
    /// `None` after `LOCK_WAIT`, with no folder yet (an empty one would win at the next start), in
    /// a read-only folder and on a drive with no locks: the save then goes on without it. The
    /// system frees the lock of a window that crashed, so the empty file can stay.
    fn lock(&self) -> Option<std::fs::File> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("json.lock"))
            .ok()?;
        let end = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => return Some(file),
                Err(std::fs::TryLockError::WouldBlock) if Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return None,
            }
        }
    }

    /// What the file holds now. `None` when it is missing or damaged, so its defaults do not
    /// count as a choice of the operator.
    fn load_present(&self) -> Option<(Settings, Memory)> {
        let file = self.read().ok().flatten().filter(|f| !f.is_empty())?;
        Some(self.parse(&Value::Object(file)))
    }

    /// As `save`, but a value that is the same as in `saved` stays as another window wrote it.
    fn save_changes(
        &self,
        saved: &(Settings, Memory),
        settings: &Settings,
        memory: &Memory,
    ) -> io::Result<()> {
        let Some((disk, disk_memory)) = self.load_present() else {
            return self.save(settings, memory);
        };
        let mut shared = disk.shared_json();
        let (was, now) = (saved.0.shared_json(), settings.shared_json());
        // A file wins over a factory LUT, so half of a change could hide behind the other half.
        if LUT_KEYS.iter().any(|k| was[k] != now[k]) {
            for k in LUT_KEYS {
                shared[k] = now[k].clone();
            }
        }
        apply_changes(&mut shared, &was, now);
        let mut own = disk.own_json(&disk_memory);
        apply_changes(
            &mut own,
            &saved.0.own_json(&saved.1),
            settings.own_json(memory),
        );
        self.write(shared, own)
    }

    /// Changes only what this version knows: another version's keys and words and the other
    /// computers' sections stay. Writes a temporary file beside the target and renames it, so a
    /// reader or a crash never sees half a file.
    pub fn save(&self, settings: &Settings, memory: &Memory) -> io::Result<()> {
        self.write(settings.shared_json(), settings.own_json(memory))
    }

    fn write(&self, shared: Value, own_values: Value) -> io::Result<()> {
        let values = match self.read()? {
            Some(v) => v,
            // It can hold the settings of other computers, and a person can repair it.
            None => {
                std::fs::rename(&self.path, self.damaged_path())?;
                Map::new()
            }
        };
        let mut disk = Value::Object(values);
        let read_as = Settings::from_json(&disk, self.own(&disk)).shared_json();
        merge(&mut disk, &read_as, shared);
        let mut file = object(disk);
        for k in OWN_KEYS {
            file.remove(k);
        }
        let version = file
            .get("settings_version")
            .and_then(Value::as_u64)
            .map_or(SETTINGS_VERSION, |v| v.max(SETTINGS_VERSION));
        file.insert("settings_version".into(), version.into());
        let mut computers = file.remove(COMPUTERS).map(object).unwrap_or_default();
        let mut own = computers
            .remove(&self.computer)
            .map(object)
            .unwrap_or_default();
        own.extend(object(own_values));
        computers.insert(self.computer.clone(), own.into());
        file.insert(COMPUTERS.into(), computers.into());

        let text = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // The process id, because another window can save in the same moment.
        let tmp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        let result = std::fs::File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(text.as_bytes())?;
                // Without it, a drive that is pulled out can keep the new name and no content.
                f.sync_all()
            })
            .and_then(|()| std::fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

/// Puts `new` over `disk` and leaves what `new` does not name. `read_as` is what this version
/// read from `disk`: a word of a newer version reads as the default, and it stays until the
/// operator picks another. Only words: a list is always written, because loading cleans it.
fn merge(disk: &mut Value, read_as: &Value, new: Value) {
    match (disk, new) {
        (Value::Object(disk), Value::Object(new)) => {
            for (k, v) in new {
                match disk.get_mut(&k) {
                    Some(old) => merge(old, &read_as[&k], v),
                    None => {
                        disk.insert(k, v);
                    }
                }
            }
        }
        (Value::String(_), new) if new.is_string() && *read_as == new => {}
        (disk, new) => *disk = new,
    }
}

/// Puts into `disk` each value of `new` that is not the same as in `saved`. The workspace is one
/// value: half of one layout and half of another is no layout.
fn apply_changes(disk: &mut Value, saved: &Value, new: Value) {
    match (disk, new) {
        (Value::Object(disk), Value::Object(new)) => {
            for (k, v) in new {
                match disk.get_mut(&k) {
                    _ if saved.get(&k) == Some(&v) => {}
                    Some(old) if k != "workspace" => apply_changes(old, &saved[&k], v),
                    _ => {
                        disk.insert(k, v);
                    }
                }
            }
        }
        (disk, new) => *disk = new,
    }
}

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

/// The settings in use, and the one rule for the file: a change writes it at once, and only what
/// this window changed (ADR 0007).
pub struct Persist {
    store: Option<Store>,
    pub settings: Settings,
    /// What this window last read or wrote. The difference to `settings` is what it changed.
    saved: (Settings, Memory),
    dirty: bool,
    save_failed: bool,
    /// The portable folder in use or to make (`portable_target`).
    portable: Option<PathBuf>,
    portable_failed: bool,
}

impl Persist {
    /// `store: None` keeps everything in memory (test runs of the binary).
    pub fn new(store: Option<Store>) -> (Self, Memory) {
        let (settings, memory) = store.as_ref().map(Store::load).unwrap_or_default();
        (
            Self {
                store,
                saved: (settings.clone(), memory.clone()),
                settings,
                dirty: false,
                save_failed: false,
                portable: None,
                portable_failed: false,
            },
            memory,
        )
    }

    /// Offers `target` as the portable folder. Without a store there is nothing to move.
    pub fn with_portable(mut self, target: Option<PathBuf>) -> Self {
        self.portable = target.filter(|_| self.store.is_some());
        self
    }

    pub fn portable_view(&self) -> PortableView {
        let (Some(store), Some(target)) = (&self.store, &self.portable) else {
            return PortableView::default();
        };
        let state = if store.path().parent() == Some(target) {
            PortableState::On
        } else if self.portable_failed {
            PortableState::Failed
        } else {
            PortableState::Off
        };
        PortableView {
            state,
            folder: target.display().to_string(),
        }
    }

    /// MAKE PORTABLE: makes the folder, copies the settings and the LUT files into it and uses
    /// it from now on. After an error nothing changed: an empty folder left behind would win at
    /// the next start and look like lost settings.
    pub fn make_portable(&mut self, memory: &Memory) -> io::Result<()> {
        self.reload_lut_slots();
        let (Some(store), Some(target)) = (&self.store, &self.portable) else {
            return Ok(());
        };
        let result = copy_to_portable(store, target, &self.saved, &self.settings, memory);
        self.portable_failed = result.is_err();
        self.store = Some(result?);
        // The folder can be there from another window, with other slots in it.
        self.reload_lut_slots();
        if self.settings != self.saved.0 {
            let _lock = self.lock();
            self.write(memory);
        }
        self.dirty = false;
        Ok(())
    }

    /// True once after a save that failed.
    pub fn take_save_failed(&mut self) -> bool {
        std::mem::take(&mut self.save_failed)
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

    /// The UI sends this once for each change of the layout, so it writes at once.
    pub fn set_workspace(&mut self, workspace: &Workspace, memory: &Memory) {
        let workspace = crate::workspace::to_json(workspace);
        if self.settings.workspace != workspace {
            self.settings.workspace = workspace;
            self.save(memory);
        }
    }

    /// OPEN STREAM ran: the URL goes to the top of the list, without its secrets.
    pub fn stream_opened(&mut self, spec: &StreamSpec, memory: &Memory) {
        let _lock = self.lock();
        self.reload_recent();
        let mut recent = RecentUrls::from_saved(self.settings.recent_streams.clone());
        recent.push(spec);
        let urls = recent.urls().to_vec();
        if urls != self.settings.recent_streams {
            self.settings.recent_streams = urls;
            self.save_locked(memory);
        }
    }

    /// A file opened: it goes to the top of the recent list.
    pub fn file_opened(&mut self, path: &Path, memory: &Memory) {
        let _lock = self.lock();
        self.reload_recent();
        let list = push_recent_file(&self.settings.recent_files, &path.display().to_string());
        if list != self.settings.recent_files {
            self.settings.recent_files = list;
            self.save_locked(memory);
        }
    }

    /// The slots of LOG TO 709, each file as a full path.
    pub fn lut_slots(&self) -> [Slot; 4] {
        let dir = self.luts_dir();
        std::array::from_fn(|i| {
            if let Some(name) = &self.settings.lut_slots[i] {
                let path = PathBuf::from(name);
                Slot::File(match &dir {
                    Some(d) if path.components().count() == 1 => d.join(path),
                    _ => path,
                })
            } else {
                self.settings.lut_slot_builtins[i].map_or(Slot::Own, |t| Slot::factory(i, t))
            }
        })
    }

    /// Takes the slots that another window saved. Slots that this window could not save stay.
    pub fn reload_lut_slots(&mut self) {
        let (now, saved) = (&self.settings, &self.saved.0);
        if now.lut_slots != saved.lut_slots || now.lut_slot_builtins != saved.lut_slot_builtins {
            return;
        }
        if let Some((disk, _)) = self.store.as_ref().and_then(Store::load_present) {
            let (now, saved) = (&mut self.settings, &mut self.saved.0);
            now.lut_slots = disk.lut_slots.clone();
            now.lut_slot_builtins = disk.lut_slot_builtins;
            saved.lut_slots = disk.lut_slots;
            saved.lut_slot_builtins = disk.lut_slot_builtins;
        }
    }

    /// Takes the recent lists that another window saved. A list that this window could not save
    /// stays.
    fn reload_recent(&mut self) {
        let Some((disk, _)) = self.store.as_ref().and_then(Store::load_present) else {
            return;
        };
        let (now, saved) = (&mut self.settings, &mut self.saved.0);
        if now.recent_files == saved.recent_files {
            now.recent_files = disk.recent_files.clone();
            saved.recent_files = disk.recent_files;
        }
        if now.recent_streams == saved.recent_streams {
            now.recent_streams = disk.recent_streams.clone();
            saved.recent_streams = disk.recent_streams;
        }
    }

    /// REPLACE or RESET ALL ran, so it writes at once.
    pub fn set_lut_slots(&mut self, slots: &[Slot; 4], memory: &Memory) {
        let dir = self.luts_dir();
        let files = slots.each_ref().map(|s| {
            let Slot::File(path) = s else { return None };
            let in_folder = dir.is_some() && path.parent() == dir.as_deref();
            let kept = match path.file_name() {
                Some(name) if in_folder => Path::new(name),
                _ => path,
            };
            Some(kept.display().to_string())
        });
        let builtins = std::array::from_fn(|i| match &slots[i] {
            Slot::Factory(t) if *t != Transform::ALL[i] => Some(*t),
            _ => None,
        });
        if self.settings.lut_slots != files || self.settings.lut_slot_builtins != builtins {
            self.settings.lut_slots = files;
            self.settings.lut_slot_builtins = builtins;
            let _lock = self.lock();
            self.write(memory);
        }
    }

    /// The LUT folder, `None` when nothing is saved (test runs of the binary).
    pub fn luts_dir(&self) -> Option<PathBuf> {
        self.store.as_ref()?.luts_dir()
    }

    pub fn pairing_changed(&mut self, memory: &Memory) {
        self.save(memory);
    }

    fn lock(&self) -> Option<std::fs::File> {
        self.store.as_ref()?.lock()
    }

    fn save(&mut self, memory: &Memory) {
        let _lock = self.lock();
        self.save_locked(memory);
    }

    /// The caller has the lock: a second one in the same process would wait for the first.
    /// The slots come from the file, so the next REPLACE in this window keeps the slots that
    /// another one replaced.
    fn save_locked(&mut self, memory: &Memory) {
        self.reload_lut_slots();
        self.write(memory);
    }

    fn write(&mut self, memory: &Memory) {
        let Some(store) = &self.store else { return };
        match store.save_changes(&self.saved, &self.settings, memory) {
            Ok(()) => {
                self.saved = (self.settings.clone(), memory.clone());
                self.dirty = false;
            }
            Err(e) => {
                self.save_failed = true;
                eprintln!("settings: cannot save {}: {e}", store.path().display());
            }
        }
    }
}

fn copy_to_portable(
    from: &Store,
    dir: &Path,
    saved: &(Settings, Memory),
    settings: &Settings,
    memory: &Memory,
) -> io::Result<Store> {
    let to = Store::for_computer(dir.join(FILE_NAME), from.computer.clone());
    let made = match std::fs::create_dir(dir) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => false,
        Err(e) => return Err(e),
    };
    // Another window made it since this one started. Its files stay as they are.
    if to.path().is_file() {
        return Ok(to);
    }
    let luts = dir.join(LUTS_DIR);
    let luts_made = !luts.exists();
    // Each file that this call adds, noted before the copy: a failed copy can leave a part.
    let mut added: Vec<PathBuf> = [to.path().to_owned(), to.damaged_path()]
        .into_iter()
        .filter(|p| !p.exists())
        .collect();
    let mut fill = || {
        std::fs::create_dir_all(&luts)?;
        for file in from
            .luts_dir()
            .map(|d| crate::lut::library(&d))
            .unwrap_or_default()
        {
            let copy = luts.join(file.file_name().unwrap_or_default());
            if !copy.exists() {
                added.push(copy.clone());
                std::fs::copy(&file, copy)?;
            }
        }
        // The whole file, so the settings of another version come along too.
        if from.path().is_file() {
            std::fs::copy(from.path(), to.path())?;
        }
        to.save_changes(saved, settings, memory)
    };
    if let Err(e) = fill() {
        if made {
            let _ = std::fs::remove_dir_all(dir);
        } else {
            for file in &added {
                let _ = std::fs::remove_file(file);
            }
            if luts_made {
                let _ = std::fs::remove_dir(&luts);
            }
        }
        return Err(e);
    }
    Ok(to)
}
