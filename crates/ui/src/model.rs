//! What the UI draws. `app` builds one `ViewModel` per frame; the UI holds only view state
//! (selected tab and mode, FIND text, open menus). Each field names the SPEC section it serves.

use crate::labels;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Session {
    #[default]
    Empty,
    File,
    Live,
}

/// Which access the system prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessWait {
    Camera,
    Microphone,
}

impl AccessWait {
    pub fn label(self) -> &'static str {
        match self {
            AccessWait::Camera => labels::ALLOW_CAMERA_ACCESS,
            AccessWait::Microphone => labels::ALLOW_MICROPHONE_ACCESS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// A fact the operator may want, not a fault of the file. Grey.
    Info,
    Caution,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Tab {
    #[default]
    File,
    Video,
    Audio,
    Color,
    Metadata,
    Scopes,
    Captions,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::File,
        Tab::Video,
        Tab::Audio,
        Tab::Color,
        Tab::Metadata,
        Tab::Scopes,
        Tab::Captions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::File => labels::FILE,
            Tab::Video => labels::TAB_VIDEO,
            Tab::Audio => labels::TAB_AUDIO,
            Tab::Color => labels::TAB_COLOR,
            Tab::Metadata => labels::TAB_METADATA,
            Tab::Scopes => labels::TAB_SCOPES,
            Tab::Captions => labels::CAPTIONS_NAME,
        }
    }
}

/// Every state of SPEC 9 that has an annunciator in the fault strip.
/// States without one are in other fields: the level above the true-peak limit in
/// `Channel::true_peak_dbtp`, HDR tone mapping in `FactTag`, VFR in `VideoTrack::frame_rate_type`.
#[derive(Clone, Debug, PartialEq)]
pub enum FaultKind {
    ChNoSignal(usize),
    ChClip(usize),
    TruePeak,
    ColorAssumed,
    /// The container and the bitstream have different color tags.
    ColorConflict,
    /// The operator put a value over a color tag.
    ColorOverride,
    FramesMissingInFile,
    DecodeError,
    CannotPlayThisFile,
    FileNotFound,
    CannotReadFile,
    /// A live mode that the camera or the decoder would not open. Holds the mode text.
    CannotOpenMode(String),
    StatsNotAvailable,
    AnalysisFailed,
    CameraDisconnected,
    /// A source on the network gives no picture.
    NoSignal,
    NoCameraPermission,
    NoAudioInputPermission,
    NoAudioOutput,
    /// The channels after the first 32.
    MoreThan32Channels(u32),
    OneFileOnly,
    /// The track has an alpha plane, but the decoder gave a picture without it. The picture
    /// shows opaque.
    AlphaNotDecoded,
    /// The settings file could not be written: a read-only or full drive.
    SettingsNotSaved,
}

/// What a press on an annunciator goes to (SPEC 7.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Evidence {
    Time(f64),
    Tab(Tab),
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub kind: FaultKind,
    /// Seconds of the first occurrence, for the states that have a time.
    pub first_time: Option<f64>,
}

impl Fault {
    pub fn new(kind: FaultKind) -> Self {
        Self {
            kind,
            first_time: None,
        }
    }

    pub fn at(kind: FaultKind, seconds: f64) -> Self {
        Self {
            kind,
            first_time: Some(seconds),
        }
    }

    pub fn level(&self) -> Level {
        use FaultKind::*;
        match self.kind {
            ChClip(_)
            | TruePeak
            | DecodeError
            | CannotPlayThisFile
            | FileNotFound
            | CannotReadFile
            | CannotOpenMode(_)
            | AnalysisFailed
            | CameraDisconnected
            | NoSignal
            | NoCameraPermission
            | NoAudioInputPermission => Level::Warning,
            ChNoSignal(_)
            | ColorAssumed
            | ColorConflict
            | ColorOverride
            | FramesMissingInFile
            | StatsNotAvailable
            | NoAudioOutput
            | MoreThan32Channels(_)
            | OneFileOnly
            | AlphaNotDecoded
            | SettingsNotSaved => Level::Caution,
        }
    }

    pub fn label(&self) -> String {
        use FaultKind::*;
        match &self.kind {
            ChNoSignal(n) => labels::ch_no_signal(*n),
            ChClip(n) => labels::ch_clip(*n),
            TruePeak => labels::TRUE_PEAK_WARNING.into(),
            ColorAssumed => labels::COLOR_ASSUMED.into(),
            ColorConflict => labels::COLOR_CONFLICT.into(),
            ColorOverride => labels::COLOR_OVERRIDE.into(),
            FramesMissingInFile => labels::FRAMES_MISSING_IN_FILE.into(),
            DecodeError => labels::DECODE_ERROR.into(),
            CannotPlayThisFile => labels::CANNOT_PLAY_THIS_FILE.into(),
            FileNotFound => labels::FILE_NOT_FOUND.into(),
            CannotReadFile => labels::CANNOT_READ_FILE.into(),
            CannotOpenMode(mode) => labels::cannot_open_mode(mode),
            StatsNotAvailable => labels::STATS_NOT_AVAILABLE.into(),
            AnalysisFailed => labels::ANALYSIS_FAILED.into(),
            CameraDisconnected => labels::CAMERA_DISCONNECTED.into(),
            NoSignal => labels::NO_SIGNAL.into(),
            NoCameraPermission => labels::NO_CAMERA_PERMISSION.into(),
            NoAudioInputPermission => labels::NO_AUDIO_INPUT_PERMISSION.into(),
            NoAudioOutput => labels::NO_AUDIO_OUTPUT.into(),
            MoreThan32Channels(n) => labels::more_than_32_channels(*n),
            OneFileOnly => labels::ONE_FILE_ONLY.into(),
            SettingsNotSaved => labels::SETTINGS_NOT_SAVED.into(),
            AlphaNotDecoded => labels::ALPHA_NOT_DECODED.into(),
        }
    }

    /// A state with a time seeks to it, a state with a value opens its tab (SPEC 7.4).
    pub fn evidence(&self) -> Evidence {
        use FaultKind::*;
        match (&self.kind, self.first_time) {
            (ChClip(_) | TruePeak | DecodeError | FramesMissingInFile, Some(t)) => {
                Evidence::Time(t)
            }
            (FramesMissingInFile, None) | (AlphaNotDecoded, _) => Evidence::Tab(Tab::Video),
            (ColorAssumed | ColorConflict | ColorOverride, _) => Evidence::Tab(Tab::Color),
            (StatsNotAvailable | AnalysisFailed, _) => Evidence::Tab(Tab::File),
            _ => Evidence::Nothing,
        }
    }
}

/// The faults that have a place in time (SPEC 9). Each one is a `FaultEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    Clip,
    TruePeak,
    NoSignal,
    /// The recording has a hole in its video times (a fault of the file).
    FramesMissingInFile,
    /// mpv dropped frames while playing (not a fault of the file).
    PlayerDroppedFrames,
    DecodeError,
    /// The integrated loudness is outside the tolerance of the loudness target (SPEC 6.2).
    OutOfTarget,
    /// A network stream stopped (SPEC 5.8). The range is from the stop to the first new frame.
    StreamNoSignal,
}

impl EventKind {
    pub fn level(self) -> Level {
        match self {
            EventKind::Clip
            | EventKind::TruePeak
            | EventKind::DecodeError
            | EventKind::StreamNoSignal => Level::Warning,
            EventKind::NoSignal | EventKind::FramesMissingInFile | EventKind::OutOfTarget => {
                Level::Caution
            }
            EventKind::PlayerDroppedFrames => Level::Info,
        }
    }
}

/// What the sidebar entry and the hover box of a mark say about an event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventData {
    /// Channels from 1. Empty for a fault of the picture.
    pub channels: Vec<usize>,
    /// Highest level in the range: dBFS for a clip, dBTP for a true peak.
    pub peak_db: Option<f32>,
    /// Frames of the range: dropped frames, or frames with a decode error or a clip.
    pub frames: Option<u64>,
}

/// One fault over one stretch of time. The sidebar entry and the timeline mark are two views of
/// it. Times are seconds in the file's own time base: the same value as the playhead position.
/// The panels print them as file timecode, or as time from zero when the file has none.
#[derive(Clone, Debug, PartialEq)]
pub struct FaultEvent {
    pub kind: EventKind,
    pub data: EventData,
    pub start: f64,
    /// `None` while the fault is still active.
    pub end: Option<f64>,
}

impl FaultEvent {
    pub fn level(&self) -> Level {
        self.kind.level()
    }
}

/// Events of one kind and channel set. The sidebar shows one entry for it and the timeline shows
/// one mark for each event.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub kind: EventKind,
    pub channels: Vec<usize>,
    pub count: usize,
    pub first_start: f64,
    /// End of the first event. `None` when it is still active, or when it has no range.
    pub first_end: Option<f64>,
    /// Highest peak and total frames over the group.
    pub peak_db: Option<f32>,
    pub frames: Option<u64>,
}

impl Occurrence {
    pub fn level(&self) -> Level {
        self.kind.level()
    }
}

/// Groups events by kind and channel set. Entries come in order of their first start.
pub fn group_occurrences(events: &[FaultEvent]) -> Vec<Occurrence> {
    let mut sorted: Vec<&FaultEvent> = events.iter().collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Occurrence> = Vec::new();
    for e in sorted {
        match out
            .iter_mut()
            .find(|o| o.kind == e.kind && o.channels == e.data.channels)
        {
            Some(o) => {
                o.count += 1;
                o.peak_db = match (o.peak_db, e.data.peak_db) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                o.frames = match (o.frames, e.data.frames) {
                    (Some(a), Some(b)) => Some(a + b),
                    (a, b) => a.or(b),
                };
            }
            None => out.push(Occurrence {
                kind: e.kind,
                channels: e.data.channels.clone(),
                count: 1,
                first_start: e.start,
                first_end: e.end,
                peak_db: e.data.peak_db,
                frames: e.data.frames,
            }),
        }
    }
    out
}

/// A fault mark on the timeline (SPEC 7.7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub seconds: f64,
    pub level: Level,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopBar {
    pub name: String,
    /// Shown on hover over the name.
    pub path: String,
    /// Container, duration and file size. `None` until the header probe returns.
    pub summary: Option<String>,
    /// File length as timecode from zero, for the ANALYZE FILE row. `None` until the rate is known.
    pub file_length: Option<String>,
    /// Length of IN to OUT as timecode from zero, for the ANALYZE RANGE row. `None` with no range.
    pub range_length: Option<String>,
    /// A notice about the last action, such as ONE FILE ONLY. Not a fault in the file.
    pub notice: Option<String>,
    /// The AnyPlay version at the right end, so that a report names the build. Empty shows nothing.
    pub version: String,
    /// Shown on hover over the version. `None` for a build with no git, such as a source zip.
    pub build: Option<Build>,
}

/// Where the running binary came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    /// Short git commit hash.
    pub commit: String,
    /// UTC build date, YYYY-MM-DD.
    pub date: String,
}

/// The eight cells of the fact strip, left to right (SPEC 7.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactId {
    Codec,
    FrameSize,
    FrameRate,
    Scan,
    Color,
    Audio,
    Duration,
    BitRate,
}

impl FactId {
    pub const ALL: [FactId; 8] = [
        FactId::Codec,
        FactId::FrameSize,
        FactId::FrameRate,
        FactId::Scan,
        FactId::Color,
        FactId::Audio,
        FactId::Duration,
        FactId::BitRate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FactId::Codec => labels::CODEC,
            FactId::FrameSize => labels::FRAME_SIZE,
            FactId::FrameRate => labels::FRAME_RATE,
            FactId::Scan => labels::SCAN,
            FactId::Color => labels::TAB_COLOR,
            FactId::Audio => labels::TAB_AUDIO,
            FactId::Duration => labels::DURATION,
            FactId::BitRate => labels::BIT_RATE,
        }
    }

    /// The tab that a press on the cell opens.
    pub fn tab(self) -> Tab {
        match self {
            FactId::Codec | FactId::FrameSize | FactId::FrameRate | FactId::Scan => Tab::Video,
            FactId::Color => Tab::Color,
            FactId::Audio => Tab::Audio,
            FactId::Duration | FactId::BitRate => Tab::File,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FactValue {
    Text(String),
    /// The frame rate while playing: the nominal rate, then the measured display rate.
    /// `slow` is the red state, and it comes with the SLOW tag.
    Rate {
        nominal: String,
        measured: String,
        slow: bool,
    },
    /// The header gives no value: "--" in `status-warn`.
    NotInHeader,
    /// No header exists (live mode, empty state): "--" in secondary text.
    NoHeader,
}

/// A word at the right end of a cell's caption row.
#[derive(Clone, Debug, PartialEq)]
pub struct FactTag {
    pub text: String,
}

impl FactTag {
    /// "CC 3" on the CODEC cell: the count of caption tracks. Hidden at zero.
    pub fn cc(count: usize) -> Option<Self> {
        (count > 0).then(|| Self {
            text: labels::cc_tag(count),
        })
    }

    /// The color follows `caution::color`: a caution word is `status-warn`, any other tag (ALPHA) is secondary text.
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FactCell {
    pub id: FactId,
    pub value: FactValue,
    pub tags: Vec<FactTag>,
}

/// The strip under the top bar. A cell that the list lacks shows `NoHeader`, so the default is the empty state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactStrip {
    pub cells: Vec<FactCell>,
}

impl FactStrip {
    pub fn cell(&self, id: FactId) -> FactCell {
        self.cells
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .unwrap_or(FactCell {
                id,
                value: FactValue::NoHeader,
                tags: Vec::new(),
            })
    }
}

/// What the SCOPES tab and the scope overlay show. `app` fills `data` from the displayed frame,
/// and only while `shell::scopes_wanted` is true.
#[derive(Clone, Debug, PartialEq)]
pub struct ScopesView {
    /// The scopes that are on, in the order of the name row. Never empty.
    pub kinds: Vec<anyplay_scopes::ScopeKind>,
    /// COLOR or MONO, for every scope. Not saved.
    pub mode: anyplay_scopes::TraceMode,
    /// The scopes that are on also show small on the picture.
    pub overlay: bool,
    /// Matrix of the picture, from the probe. It places the vectorscope targets.
    pub matrix: anyplay_scopes::Matrix,
    /// Range of the picture, from the probe. It sets the code value scale.
    pub range: anyplay_scopes::SignalRange,
    /// One entry for each scope that is on, once the first frame is binned. Shared, so the view
    /// model of each frame does not copy the bins (a parade is about 1.5 MB).
    pub data: Vec<std::sync::Arc<anyplay_scopes::ScopeData>>,
}

impl Default for ScopesView {
    fn default() -> Self {
        Self {
            kinds: vec![anyplay_scopes::ScopeKind::Waveform],
            mode: anyplay_scopes::TraceMode::Mono,
            overlay: false,
            matrix: anyplay_scopes::Matrix::Bt709,
            range: anyplay_scopes::SignalRange::Limited,
            data: Vec::new(),
        }
    }
}

impl ScopesView {
    pub fn is_on(&self, kind: anyplay_scopes::ScopeKind) -> bool {
        self.kinds.contains(&kind)
    }

    pub fn data_of(&self, kind: anyplay_scopes::ScopeKind) -> Option<&anyplay_scopes::ScopeData> {
        self.data.iter().find(|d| d.kind() == kind).map(|d| &**d)
    }

    /// The set with `kind` turned on or off, in the order of the name row. The last one on stays.
    pub fn toggled(&self, kind: anyplay_scopes::ScopeKind) -> Vec<anyplay_scopes::ScopeKind> {
        let on = |k: anyplay_scopes::ScopeKind| (k == kind) != self.is_on(k);
        let kinds: Vec<_> = anyplay_scopes::ScopeKind::ALL
            .into_iter()
            .filter(|k| on(*k))
            .collect();
        if kinds.is_empty() {
            self.kinds.clone()
        } else {
            kinds
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub aspect: f32,
    /// Error text in the picture area: a fault and one line of reason (SPEC 7.14).
    pub error: Option<(Fault, String)>,
    /// What the operator can do about the error, under the reason.
    pub error_help: Option<String>,
    /// The video track has an alpha channel (SPEC 7.15). The ALPHA VIEW control shows only then.
    pub alpha: bool,
    pub alpha_view: AlphaView,
    /// The safe-area guides show on the picture (SPEC 7.17). The G key toggles them.
    pub guides: bool,
    /// False color and focus peaking (SPEC 7.20).
    pub aids: anyplay_scopes::Aids,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            aspect: 16.0 / 9.0,
            error: None,
            error_help: None,
            alpha: false,
            alpha_view: AlphaView::Fill,
            guides: false,
            aids: Default::default(),
        }
    }
}

/// How a drag on the timeline seeks (SPEC 7.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum ScrubMode {
    #[default]
    Speed,
    Quality,
}

impl ScrubMode {
    pub const ALL: [ScrubMode; 2] = [ScrubMode::Speed, ScrubMode::Quality];

    pub fn label(self) -> &'static str {
        match self {
            ScrubMode::Speed => labels::SPEED,
            ScrubMode::Quality => labels::QUALITY,
        }
    }
}

/// What shows behind transparent pixels (SPEC 7.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum AlphaBackground {
    #[default]
    Checkerboard,
    Black,
    White,
    Gray,
}

impl AlphaBackground {
    pub const ALL: [AlphaBackground; 4] = [
        AlphaBackground::Checkerboard,
        AlphaBackground::Black,
        AlphaBackground::White,
        AlphaBackground::Gray,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AlphaBackground::Checkerboard => labels::CHECKERBOARD,
            AlphaBackground::Black => labels::BLACK,
            AlphaBackground::White => labels::WHITE,
            AlphaBackground::Gray => labels::GRAY,
        }
    }
}

/// SIZE of the caption text (SPEC 7.12). mpv `sub-scale` on a base of 1.0 at 1080 lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum CaptionSize {
    S,
    #[default]
    M,
    L,
    Xl,
}

impl CaptionSize {
    pub const ALL: [CaptionSize; 4] = [
        CaptionSize::S,
        CaptionSize::M,
        CaptionSize::L,
        CaptionSize::Xl,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CaptionSize::S => labels::SIZE_S,
            CaptionSize::M => labels::SIZE_M,
            CaptionSize::L => labels::SIZE_L,
            CaptionSize::Xl => labels::SIZE_XL,
        }
    }

    pub fn scale(self) -> f64 {
        match self {
            CaptionSize::S => 0.75,
            CaptionSize::M => 1.0,
            CaptionSize::L => 1.5,
            CaptionSize::Xl => 2.0,
        }
    }
}

/// TEXT color of plain text captions: two fixed colors, or the operator's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum CaptionColor {
    #[default]
    White,
    Yellow,
    Hex,
}

impl CaptionColor {
    pub const ALL: [CaptionColor; 3] =
        [CaptionColor::White, CaptionColor::Yellow, CaptionColor::Hex];

    pub fn label(self) -> &'static str {
        match self {
            CaptionColor::White => labels::WHITE,
            CaptionColor::Yellow => labels::YELLOW,
            CaptionColor::Hex => labels::HEX,
        }
    }
}

/// `#RRGGBB`, with or without the `#`, in either case.
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn hex_color_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// POSITION of text captions. FILE is the only value that leaves 608 positions alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum CaptionPosition {
    #[default]
    File,
    Bottom,
    Top,
}

impl CaptionPosition {
    pub const ALL: [CaptionPosition; 3] = [
        CaptionPosition::File,
        CaptionPosition::Bottom,
        CaptionPosition::Top,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CaptionPosition::File => labels::FILE,
            CaptionPosition::Bottom => labels::BOTTOM,
            CaptionPosition::Top => labels::TOP,
        }
    }
}

/// The CAPTIONS section of the settings (SPEC 7.12). Saved in the settings file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaptionSettings {
    pub position: CaptionPosition,
    pub size: CaptionSize,
    pub text: CaptionColor,
    /// The operator's color. Kept while TEXT is WHITE or YELLOW.
    pub hex: [u8; 3],
    pub box_on: bool,
    /// Percent, 0 to 100 in steps of `BOX_OPACITY_STEP`.
    pub box_opacity: u8,
    pub outline: bool,
}

impl CaptionSettings {
    pub const BOX_OPACITY_STEP: u8 = 5;

    pub fn text_color(&self) -> egui::Color32 {
        match self.text {
            CaptionColor::White => crate::theme::AP_CAPTION_WHITE,
            CaptionColor::Yellow => crate::theme::AP_CAPTION_YELLOW,
            CaptionColor::Hex => crate::theme::caption_hex(self.hex),
        }
    }

    /// Alpha of the BOX from 0 (clear) to 255 (solid).
    pub fn box_alpha(&self) -> u8 {
        if self.box_on {
            (f32::from(self.box_opacity.min(100)) * 2.55).round() as u8
        } else {
            0
        }
    }
}

impl Default for CaptionSettings {
    fn default() -> Self {
        Self {
            position: CaptionPosition::File,
            size: CaptionSize::M,
            text: CaptionColor::White,
            hex: [0xff; 3],
            box_on: true,
            box_opacity: 75,
            outline: true,
        }
    }
}

/// One row of a caption track: a name, a value and an optional caution tag after the value.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionRow {
    pub name: &'static str,
    pub value: Field,
    /// NO CUES, NOT SUPPORTED or UNKNOWN CODE, in the caution color.
    pub tag: Option<&'static str>,
}

impl CaptionRow {
    pub fn new(name: &'static str, value: Field) -> Self {
        Self {
            name,
            value,
            tag: None,
        }
    }

    pub fn tagged(mut self, tag: &'static str) -> Self {
        self.tag = Some(tag);
        self
    }
}

/// One caption track in the CAPTIONS section of the VIDEO tab.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionTrackView {
    /// mpv's `sid`, which a press on the row sends.
    pub id: u32,
    /// "CAPTIONS 1", the separator and "CC1".
    pub heading: String,
    /// FORMAT, LANGUAGE, CHANNEL or SERVICE, DEFAULT, FORCED, SOURCE.
    pub rows: Vec<CaptionRow>,
    /// CUES, FIRST CUE and LAST CUE. NOT IN HEADER before ANALYZE FILE.
    pub cue_rows: Vec<CaptionRow>,
}

/// The CAPTIONS section (SPEC 7.18). Live mode has no caption tracks and the section is off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptionsView {
    pub show: bool,
    pub tracks: Vec<CaptionTrackView>,
    pub selected: Option<u32>,
    /// The cue rows come from ANALYZE FILE.
    pub analyzed: bool,
    pub enabled: bool,
}

/// One caption of the CAPTIONS tab. Times are seconds of play, as `Transport::position`.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    /// Lines are split with `\n`.
    pub text: String,
}

/// The cues of one track in time order. Shared, and equal only to itself: a file can have
/// thousands of cues, and a view model is compared and cloned each frame.
#[derive(Clone, Debug)]
pub struct Cues(Arc<[Cue]>, usize);

impl Cues {
    pub fn new(cues: Vec<Cue>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(cues.into(), NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Changes with the list, for state that belongs to one list. Not the address, which a later
    /// list can get again.
    pub fn id(&self) -> usize {
        self.1
    }
}

impl std::ops::Deref for Cues {
    type Target = [Cue];
    fn deref(&self) -> &[Cue] {
        &self.0
    }
}

impl PartialEq for Cues {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What the CAPTIONS tab shows for the selected track (SPEC 7.19).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CueList {
    #[default]
    NoCaptions,
    Live,
    /// The track is pictures of text.
    Bitmap,
    /// 608/708 in the video frames: the player learns each caption only as it plays.
    Embedded,
    NotSupported,
    /// The track is in the file, and the operator has not asked for a read of it.
    NotRead,
    Reading,
    /// The tool's last error line, which can be empty.
    Failed(String),
    /// The track has no captions.
    Empty,
    Ready(Cues),
}

/// How the meter bars move (SPEC 6.2). The meters crate has the rules; this is the operator's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Ballistics {
    #[default]
    DigitalPeak,
    Vu,
    PpmI,
    PpmII,
}

impl Ballistics {
    pub const ALL: [Ballistics; 4] = [
        Ballistics::DigitalPeak,
        Ballistics::Vu,
        Ballistics::PpmI,
        Ballistics::PpmII,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Ballistics::DigitalPeak => labels::DIGITAL_PEAK,
            Ballistics::Vu => labels::VU,
            Ballistics::PpmI => labels::PPM_I,
            Ballistics::PpmII => labels::PPM_II,
        }
    }
}

/// How the picture shows a track with alpha (SPEC 7.15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum AlphaView {
    /// The picture over the alpha background.
    #[default]
    Fill,
    /// Alpha as grey: white is opaque, black is transparent.
    Key,
    /// Fill on the left half, key on the right half.
    Split,
}

impl AlphaView {
    /// The positions of the switch, left to right.
    pub const ALL: [AlphaView; 3] = [AlphaView::Fill, AlphaView::Key, AlphaView::Split];

    /// The order of the A key.
    pub fn next(self) -> Self {
        match self {
            AlphaView::Fill => AlphaView::Key,
            AlphaView::Key => AlphaView::Split,
            AlphaView::Split => AlphaView::Fill,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AlphaView::Fill => labels::FILL,
            AlphaView::Key => labels::KEY,
            AlphaView::Split => labels::SPLIT,
        }
    }
}

/// SPEC 4.3, 4.4 and 7.7.
#[derive(Clone, Debug, PartialEq)]
pub struct Transport {
    pub playing: bool,
    /// Shuttle speed. Negative is backward.
    pub speed: f32,
    pub position: f64,
    pub duration: f64,
    pub timecode: String,
    pub drop_frame: bool,
    pub frame_number: Option<u64>,
    /// The frame number is approximate, so it shows "~" (SPEC 4.4).
    pub frame_approximate: bool,
    pub frame_rate: Option<f64>,
    /// Seconds of frame 0. Above 0 when the picture starts after the sound.
    pub first_frame: f64,
    /// The file has no timecode, so the count starts at zero (SPEC 4.4).
    pub timecode_not_set: bool,
    /// Live mode: every time in the panels (sidebar, loudness FROM) is a time of day in seconds,
    /// from one clock. `position` stays the time since open.
    pub clock_time: bool,
    /// The file is a still image: one frame, no time line. PLAY, the speed control and the
    /// scrub bar are off.
    pub still: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            playing: false,
            speed: 1.0,
            position: 0.0,
            duration: 0.0,
            timecode: String::new(),
            drop_frame: false,
            frame_number: None,
            frame_approximate: false,
            frame_rate: None,
            first_frame: 0.0,
            timecode_not_set: false,
            clock_time: false,
            still: false,
        }
    }
}

/// The IN and OUT points of the open file, in seconds (SPEC 4.3, 7.7). `None` is the end of the
/// file that the point belongs to: the start for IN, the end for OUT.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    pub in_point: Option<f64>,
    pub out_point: Option<f64>,
    /// The loop is on. Each new range starts with it on, and clearing the range turns it off.
    loop_enabled: bool,
}

impl Range {
    pub fn is_set(&self) -> bool {
        self.in_point.is_some() || self.out_point.is_some()
    }

    /// LOOP is on. With no range it loops the whole file.
    pub fn looping(&self) -> bool {
        self.loop_enabled
    }

    pub fn start(&self) -> f64 {
        self.in_point.unwrap_or(0.0)
    }

    pub fn end(&self, duration: f64) -> f64 {
        self.out_point.unwrap_or(duration)
    }

    /// The loop points for mpv, or `None` when the loop is off.
    pub fn loop_bounds(&self, duration: f64) -> Option<(f64, f64)> {
        self.looping().then(|| (self.start(), self.end(duration)))
    }

    fn touched(&mut self, was_set: bool) {
        if !was_set {
            self.loop_enabled = true;
        }
        if !self.is_set() {
            self.loop_enabled = false;
        }
    }

    /// Sets IN. A time at or after OUT sends OUT back to the end. A time at the end is ignored,
    /// because nothing would play.
    pub fn set_in(&mut self, seconds: f64, duration: f64) {
        if !seconds.is_finite() || seconds >= duration {
            return;
        }
        let was = self.is_set();
        let t = seconds.max(0.0);
        if self.out_point.is_some_and(|o| t >= o) {
            self.out_point = None;
        }
        self.in_point = Some(t);
        self.touched(was);
    }

    /// Sets OUT. A time at or before IN sends IN back to the start.
    pub fn set_out(&mut self, seconds: f64, duration: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let was = self.is_set();
        let t = seconds.min(duration);
        if self.in_point.is_some_and(|i| t <= i) {
            self.in_point = None;
        }
        self.out_point = Some(t);
        self.touched(was);
    }

    pub fn clear_in(&mut self) {
        self.in_point = None;
        self.touched(true);
    }

    pub fn clear_out(&mut self) {
        self.out_point = None;
        self.touched(true);
    }

    pub fn clear(&mut self) {
        *self = Range::default();
    }

    /// LOOP press. With no range the loop is the whole file.
    pub fn toggle_loop(&mut self) {
        self.loop_enabled = !self.loop_enabled;
    }
}

/// A list of names and the one in use. `selected` is `None` for none of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selector {
    pub options: Vec<String>,
    pub selected: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Where a channel goes in the monitor mix. A channel with no side is off (X).
pub enum Side {
    Left,
    Right,
    /// Both outputs at equal gain.
    Mono,
}

/// One audio channel (SPEC 6, 7.5). Levels are dB; `NEG_INFINITY` means no signal yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    /// From 1, across all tracks.
    pub number: usize,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub hold_dbfs: f32,
    /// The highest sample peak since the last reset. Unlike the hold mark it does not fall.
    pub highest_dbfs: f32,
    pub true_peak_dbtp: f32,
    pub silent: bool,
    pub clipped: bool,
    pub muted: bool,
    pub soloed: bool,
    /// The route tag under the meter. `None` is off.
    pub route: Option<Side>,
}

impl Channel {
    pub fn new(number: usize) -> Self {
        Self {
            number,
            peak_dbfs: f32::NEG_INFINITY,
            rms_dbfs: f32::NEG_INFINITY,
            hold_dbfs: f32::NEG_INFINITY,
            highest_dbfs: f32::NEG_INFINITY,
            true_peak_dbtp: f32::NEG_INFINITY,
            silent: false,
            clipped: false,
            muted: false,
            soloed: false,
            route: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// From 1.
    pub number: usize,
    pub channel_count: usize,
    /// Layout name such as "5.1".
    pub layout: String,
}

/// The audio track that plays and that the tap measures (GLOSSARY: active track).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActiveTrack {
    /// An audio track numbered from 1.
    Track(usize),
    /// Every track merged, channels numbered across the tracks. Only with two or more tracks.
    All,
}

impl ActiveTrack {
    /// "TRACK 2" or "ALL TRACKS".
    pub fn name(self) -> String {
        match self {
            ActiveTrack::Track(n) => labels::track_short(n),
            ActiveTrack::All => labels::ALL_TRACKS.to_owned(),
        }
    }
}

/// One row of the AUDIO TRACK list: `TRACK 2 | FRANCAIS | 2 CH`, or ALL TRACKS.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackChoice {
    pub pick: ActiveTrack,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    /// Empty when the file or the live input has no audio: a normal state, not a fault.
    pub channels: Vec<Channel>,
    /// The tracks that the meters show: the active track, or every track for ALL TRACKS.
    pub tracks: Vec<Track>,
    /// `None` with no audio and in live mode.
    pub active_track: Option<ActiveTrack>,
    /// The AUDIO TRACK list in its order. Empty hides the control (one track or none).
    pub track_choices: Vec<TrackChoice>,
    /// Setting of SPEC 9. Default -1 dBTP.
    pub true_peak_limit_dbtp: f32,
    /// The listening volume in dB, from `VOLUME_OFF_DB` (OFF) to 0.
    pub volume_db: f32,
}

/// The fader value that means OFF. The fader has no gain above 0 dB.
pub const VOLUME_OFF_DB: f32 = -60.0;

impl Default for Audio {
    fn default() -> Self {
        Self {
            channels: Vec::new(),
            tracks: Vec::new(),
            active_track: None,
            track_choices: Vec::new(),
            true_peak_limit_dbtp: -1.0,
            volume_db: 0.0,
        }
    }
}

/// SPEC 7.6. `None` shows no value yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loudness {
    /// Names the source, which follows the routes.
    pub source: String,
    pub momentary_lufs: Option<f32>,
    pub short_term_lufs: Option<f32>,
    pub integrated_lufs: Option<f32>,
    pub true_peak_dbtp: Option<f32>,
    /// Seconds in the file where INTEGRATED and TRUE PEAK start counting: the last seek, reset
    /// or IN. `None` shows no span line.
    pub counted_from: Option<f64>,
}

/// The whole-file loudness of one source, from the loudness scan (SPEC 7.8).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceLoudness {
    pub source: String,
    pub integrated_lufs: Option<f32>,
    pub loudness_range_lu: Option<f32>,
    pub true_peak_dbtp: Option<f32>,
}

/// One value of a tab (SPEC 7.8).
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    NotInHeader,
    NotSet,
    /// The file has no such value, for example no mastering display (COLOR tab).
    None,
    Header(String),
    Measured(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: &'static str,
    pub value: Field,
    /// The value that the player used when the file has none: the ASSUMED tag.
    pub assumed: Option<String>,
}

impl Row {
    pub fn new(name: &'static str, value: Field) -> Self {
        Self {
            name,
            value,
            assumed: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    /// Bit rate in Mb/s for each second, for each track. A scan in progress gives a prefix of the
    /// seconds, and the graph keeps the whole duration on its time axis.
    pub bit_rate_graph: Vec<Vec<f32>>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileTab {
    pub rows: Vec<Row>,
    /// The camera facts of a photo, under a PHOTO caption. Empty for any other file.
    pub photo: Vec<Row>,
    pub measured: Option<Measured>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoTrack {
    pub rows: Vec<Row>,
    /// Header value, "VFR LIKELY", or the measured fact after a packet scan.
    pub frame_rate_type: Field,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoTab {
    pub tracks: Vec<VideoTrack>,
    /// `Some(name)` for hardware decode with the decoder name.
    pub hardware_decoder: Option<String>,
    /// Frames the packet scan found missing in the file. `None` before ANALYZE.
    pub file_missing_frames: Option<u64>,
    /// Frames mpv dropped since the last RESET.
    pub player_dropped_frames: u64,
    pub captions: CaptionsView,
}

/// One line of an analyze graph: value `i` covers `start_s + i * step_s` and the step after it.
/// A value that is not finite is a gap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphSeries {
    pub name: String,
    pub start_s: f64,
    pub step_s: f64,
    pub values: Vec<f32>,
}

/// How much the analyze graphs smooth their lines (SPEC 8). Only the drawn line changes: the
/// stats, the peaks and the faults stay raw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Smoothing {
    Off,
    #[default]
    Low,
    High,
}

impl Smoothing {
    pub const ALL: [Smoothing; 3] = [Smoothing::Off, Smoothing::Low, Smoothing::High];

    pub fn label(self) -> &'static str {
        match self {
            Smoothing::Off => labels::OFF,
            Smoothing::Low => labels::LOW,
            Smoothing::High => labels::HIGH,
        }
    }

    /// Seconds of the centered moving average.
    pub fn window_s(self) -> f64 {
        match self {
            Smoothing::Off => 0.0,
            Smoothing::Low => 1.0,
            Smoothing::High => 5.0,
        }
    }
}

/// The part of the file that the graphs of one tab show, after a zoom. `None` is the whole file,
/// or the play window while the file plays. It is not saved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphZoom {
    pub window: Option<(f64, f64)>,
}

/// What the AUDIO tab shows of one audio track besides its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioTrackInfo {
    /// `TRACK 2 | FRANCAIS`.
    pub heading: String,
    /// The value of the track's row in a group: `MONO | UNDEFINED`.
    pub summary: String,
    /// The language code is not in the table: UNKNOWN CODE after it.
    pub unknown_code: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackGroup {
    /// Indexes into `AudioTab::tracks`, from 0.
    pub first: usize,
    pub last: usize,
    /// `TRACKS 1 TO 16 | 16 x MONO PCM 24 bit 48 kHz`.
    pub heading: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioTab {
    /// After the loudness scan: the sample peak of each channel over time, in dBFS.
    pub peak_series: Vec<GraphSeries>,
    /// After the loudness scan: the momentary loudness of each source over time, in LUFS.
    pub momentary_series: Vec<GraphSeries>,
    pub tracks: Vec<Vec<Row>>,
    /// The heading and group row of each track, in step with `tracks`. Empty gives plain headings.
    pub track_info: Vec<AudioTrackInfo>,
    /// Runs of like mono tracks shown as one group: first and last index into `tracks`, heading.
    pub groups: Vec<TrackGroup>,
    /// After the loudness scan: channel number from 1, whole-file sample peak in dBFS, and
    /// whether the channel has signal.
    pub channel_peaks: Vec<(usize, f32, bool)>,
    pub sources: Vec<SourceLoudness>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorTag {
    Primaries,
    Transfer,
    Matrix,
    Range,
}

impl ColorTag {
    pub const ALL: [ColorTag; 4] = [
        ColorTag::Primaries,
        ColorTag::Transfer,
        ColorTag::Matrix,
        ColorTag::Range,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColorTag::Primaries => labels::PRIMARIES,
            ColorTag::Transfer => labels::TRANSFER,
            ColorTag::Matrix => labels::MATRIX,
            ColorTag::Range => labels::RANGE,
        }
    }
}

/// One color tag: what the file says next to what the picture has.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorTagRow {
    pub tag: ColorTag,
    pub file: Field,
    /// The container's value and the bitstream's value, when they disagree.
    pub conflict: Option<(String, String)>,
    /// `None` when nothing says.
    pub in_use: Option<String>,
    /// The player selected the value in use, because the file does not set the tag.
    pub assumed: bool,
    /// The values that the operator can put over the tag. Empty shows no menu.
    pub choices: Vec<String>,
    /// The place in `choices` of the override in use. `None` is AUTO.
    pub chosen: Option<usize>,
}

impl ColorTagRow {
    pub fn new(tag: ColorTag, file: Field) -> Self {
        Self {
            tag,
            file,
            conflict: None,
            in_use: None,
            assumed: false,
            choices: Vec::new(),
            chosen: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorTab {
    /// The four color tags. Empty for a source without a video track.
    pub tags: Vec<ColorTagRow>,
    pub rows: Vec<Row>,
    pub tone_mapped: bool,
    /// The name of the active LUT. `None` shows NONE.
    pub lut: Option<String>,
    pub lut_status: Option<LutStatus>,
    /// Why the last load of a LUT file failed.
    pub lut_fault: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetaGroup {
    /// The heading row above the groups of one source: FORMAT, a track, a chapter.
    pub section: String,
    /// A smaller heading inside the section. Empty for the plain fields, which have none.
    pub name: String,
    pub tags: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetadataTab {
    pub groups: Vec<MetaGroup>,
    /// The full ffprobe JSON that COPY AS JSON puts on the clipboard.
    pub raw_json: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabs {
    pub file: FileTab,
    pub video: VideoTab,
    pub audio: AudioTab,
    pub color: ColorTab,
    pub metadata: MetadataTab,
    pub captions: CueList,
}

/// ANALYZE FILE (SPEC 7.8, 8).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Job {
    #[default]
    Idle,
    Running {
        percent: f32,
    },
    Done,
    /// One line of reason for the FILE tab, under ANALYSIS FAILED.
    Failed {
        reason: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PluginState {
    #[default]
    NotInstalled,
    Installing,
    Installed {
        version: String,
    },
    /// The reason in plain words.
    Failed {
        reason: String,
    },
    /// No helper is published for this build, so ON can do nothing.
    NotAvailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decklink {
    pub state: PluginState,
    /// Blackmagic Desktop Video is not on this computer.
    pub driver_missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ndi {
    pub state: PluginState,
    /// The NDI runtime is not on this computer.
    pub runtime_missing: bool,
    /// AnyPlay did not install the plugin that is there, so OFF must not remove it.
    pub by_hand: bool,
}

/// The delivery target that the loudness readout and the meters show (SPEC 6.2). NONE is the
/// default, so nothing changes for an operator who sets nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LoudnessTargetKind {
    #[default]
    None,
    R128,
    Atsc,
    Streaming14,
    Streaming16,
    Custom,
}

impl LoudnessTargetKind {
    pub const ALL: [LoudnessTargetKind; 6] = [
        LoudnessTargetKind::None,
        LoudnessTargetKind::R128,
        LoudnessTargetKind::Atsc,
        LoudnessTargetKind::Streaming14,
        LoudnessTargetKind::Streaming16,
        LoudnessTargetKind::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LoudnessTargetKind::None => labels::NONE,
            LoudnessTargetKind::R128 => labels::TARGET_R128,
            LoudnessTargetKind::Atsc => labels::TARGET_ATSC,
            LoudnessTargetKind::Streaming14 => labels::TARGET_STREAMING_14,
            LoudnessTargetKind::Streaming16 => labels::TARGET_STREAMING_16,
            LoudnessTargetKind::Custom => labels::CUSTOM,
        }
    }
}

/// The values of the CUSTOM target, in tenths of a unit so the settings stay exact and comparable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomTarget {
    /// LUFS.
    pub integrated_tenths: i32,
    /// LU.
    pub tolerance_tenths: i32,
    /// dBTP.
    pub true_peak_tenths: i32,
}

impl Default for CustomTarget {
    /// The R128 values, so a first CUSTOM starts from a real delivery target.
    fn default() -> Self {
        Self {
            integrated_tenths: -230,
            tolerance_tenths: 10,
            true_peak_tenths: -10,
        }
    }
}

impl CustomTarget {
    /// The step of a press on - or +.
    pub const STEP_TENTHS: i32 = 5;
    /// The ranges that a press can reach. They keep a value in the range of a delivery spec.
    pub const INTEGRATED_RANGE: (i32, i32) = (-700, 0);
    pub const TOLERANCE_RANGE: (i32, i32) = (0, 100);
    pub const TRUE_PEAK_RANGE: (i32, i32) = (-200, 0);

    fn stepped(value: i32, direction: i32, (low, high): (i32, i32)) -> i32 {
        (value + direction.signum() * Self::STEP_TENTHS).clamp(low, high)
    }

    /// `direction` is -1 for a press on - and 1 for a press on +.
    pub fn step_integrated(self, direction: i32) -> Self {
        Self {
            integrated_tenths: Self::stepped(
                self.integrated_tenths,
                direction,
                Self::INTEGRATED_RANGE,
            ),
            ..self
        }
    }

    pub fn step_tolerance(self, direction: i32) -> Self {
        Self {
            tolerance_tenths: Self::stepped(
                self.tolerance_tenths,
                direction,
                Self::TOLERANCE_RANGE,
            ),
            ..self
        }
    }

    pub fn step_true_peak(self, direction: i32) -> Self {
        Self {
            true_peak_tenths: Self::stepped(
                self.true_peak_tenths,
                direction,
                Self::TRUE_PEAK_RANGE,
            ),
            ..self
        }
    }
}

/// What the readout and the meters know of the target in use. `app` builds it from the setting
/// and checks the readings, so the UI draws marks and labels and holds no loudness rule.
#[derive(Clone, Debug, PartialEq)]
pub struct LoudnessTargetView {
    pub name: String,
    pub integrated_lufs: f32,
    pub tolerance_lu: f32,
    pub true_peak_dbtp: f32,
    /// The integrated value is outside the tolerance.
    pub integrated_caution: bool,
    /// The true peak is over the limit.
    pub true_peak_caution: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub play_on_open: bool,
    pub hardware_decode: bool,
    pub audio_output: Selector,
    pub alpha_background: AlphaBackground,
    pub loudness_target: LoudnessTargetKind,
    pub custom_target: CustomTarget,
    pub decklink: Decklink,
    /// NO OUTPUT first, then one row for each card output and mode.
    pub output: Selector,
    pub ndi: Ndi,
    pub theme: crate::theme::ThemeSetting,
    pub ballistics: Ballistics,
    pub scrub: ScrubMode,
    /// The analyze graphs, all of them.
    pub smoothing: Smoothing,
    pub lut: LutView,
    pub portable: PortableView,
    pub captions: CaptionSettings,
    /// This system has a color picker, so the caption swatch takes a press.
    pub color_picker: bool,
}

/// The PORTABLE SETTINGS row (SPEC 13.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortableView {
    pub state: PortableState,
    /// The path of the portable folder, in use or to make.
    pub folder: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PortableState {
    /// No row: a test folder rules, or nothing is saved.
    #[default]
    Hidden,
    Off,
    On,
    /// The folder could not be made, with the reason in the words of the system. The old folder
    /// stays in use.
    Failed(String),
}

/// What the picture on screen does with the LUT, from what mpv did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LutStatus {
    Applied,
    /// The media has no picture that a LUT could change.
    NotAvailable,
    /// The reason. The picture is plain.
    Fault(String),
}

/// The LUT in use, for the settings sheet. A LUT is a view aid: the facts, the scans and the
/// meters do not change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LutView {
    /// The file name, or the label of the built-in transform. `None` is NONE.
    pub name: Option<String>,
    /// The LUT in use is a `.cube` file, not a factory LUT.
    pub is_file: bool,
    /// The slot of LOG TO 709 that is in use.
    pub slot: Option<usize>,
    /// What each slot holds: a file name, or the label of another place's factory LUT. `None`
    /// is the factory LUT at that place in `labels::TRANSFORMS`.
    pub slots: [Option<String>; 4],
    /// Why the last load failed. The old LUT stays active.
    pub fault: Option<String>,
    /// The `.cube` files of the LUT folder, by name. LOAD lists them when there are any.
    pub library: Vec<std::path::PathBuf>,
    pub status: Option<LutStatus>,
}

/// A file hovers over the window. winit does not report the pointer during a drag, so `app`
/// supplies its position, in points from the window's top-left corner (ADR 0003).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DropHover {
    pub pointer: Option<egui::Pos2>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewModel {
    pub session: Session,
    /// Moves at each open by the operator, also of the same file. A reconnect of a stream does
    /// not move it.
    pub open_count: u64,
    /// Plain forward play at 1x stayed below the file's frame rate: the measured rate and the
    /// file's rate, in frames per second.
    pub slow_decode: Option<(f64, f64)>,
    /// The pictures arrive decoded (NDI), so HARDWARE DECODE cannot help.
    pub no_decode: bool,
    /// The window is fullscreen: the picture, the transport band and the meter overlay only.
    pub fullscreen: bool,
    pub top_bar: TopBar,
    pub faults: Vec<Fault>,
    /// Every fault with a time, one event for each range. Drawn by the sidebar and the timeline.
    pub events: Vec<FaultEvent>,
    /// The events grouped by kind and channel set, with a count and the first time.
    pub occurrences: Vec<Occurrence>,
    pub fact_strip: FactStrip,
    pub picture: Picture,
    pub transport: Transport,
    /// The IN and OUT points. Empty in live mode.
    pub range: Range,
    pub marks: Vec<Mark>,
    /// The live sources, filled while the CAMERA panel or the live input bar shows them.
    pub sources: crate::source::Sources,
    /// The system prompt for camera or microphone access is open (SPEC 5.4). The live bar says so
    /// in place of the selectors, and the open waits with no deadline.
    pub live_wait: Option<AccessWait>,
    pub audio: Audio,
    pub loudness: Loudness,
    pub tabs: Tabs,
    pub job: Job,
    /// IN and OUT in seconds of the run that the tabs show. `None` for a run over the whole file.
    pub analyzed_range: Option<(f64, f64)>,
    /// The audio track the shown results measured (`TRACK 2`, `ALL TRACKS`). `None` with no audio.
    pub analyzed_track: Option<String>,
    /// A file hovers over the window (SPEC 7.10).
    pub drop: Option<DropHover>,
    pub settings: Settings,
    pub settings_open: bool,
    /// The loudness target in use. `None` when the setting is NONE.
    pub loudness_target: Option<LoudnessTargetView>,
    /// The scope of the displayed picture (SPEC 7.8, 7.16).
    pub scopes: ScopesView,
    /// One row for each bound key, from the key table in `app`, for the shortcuts panel.
    pub shortcuts: Vec<ShortcutRow>,
    /// A network stream is open (SPEC 5.8). `None` for a file and a camera.
    pub stream: Option<StreamView>,
    /// OPEN STREAM's list, newest first, never with a passphrase.
    pub recent_streams: Vec<String>,
    /// The files that opened, newest first.
    pub recent_files: Vec<std::path::PathBuf>,
}

/// One line of the shortcuts panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRow {
    /// What the key does, as a label.
    pub what: String,
    /// The keys with their modifiers, for example "Cmd+W".
    pub keys: String,
}

/// Where a stream is: the live bar says it in place of the camera selectors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StreamStatus {
    #[default]
    Connecting,
    /// A listener with no sender yet. No deadline.
    WaitingForSender,
    Playing,
    /// The stream stopped; the next connect try is in this many seconds.
    NoSignal {
        next_try_s: u64,
    },
}

/// The stream part of live mode. The facts go into the FILE tab rows and the BIT RATE cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamView {
    /// The URL with no secret.
    pub url: String,
    pub status: StreamStatus,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(channel: usize, start: f64, end: Option<f64>, peak: f32) -> FaultEvent {
        FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![channel],
                peak_db: Some(peak),
                frames: Some(1),
            },
            start,
            end,
        }
    }

    #[test]
    fn fault_event_has_kind_data_and_time() {
        let e = clip(2, 31.0, Some(31.5), -0.02);
        assert_eq!(e.kind, EventKind::Clip);
        assert_eq!(e.level(), Level::Warning);
        assert_eq!(e.data.channels, [2]);
        assert_eq!(e.data.peak_db, Some(-0.02));
        assert_eq!((e.start, e.end), (31.0, Some(31.5)));
        let levels = [
            (EventKind::TruePeak, Level::Warning),
            (EventKind::DecodeError, Level::Warning),
            (EventKind::NoSignal, Level::Caution),
            (EventKind::FramesMissingInFile, Level::Caution),
            (EventKind::PlayerDroppedFrames, Level::Info),
            (EventKind::StreamNoSignal, Level::Warning),
            (EventKind::OutOfTarget, Level::Caution),
        ];
        for (k, l) in levels {
            assert_eq!(k.level(), l, "{k:?}");
        }
    }

    #[test]
    fn occurrences_group_by_kind_and_channel() {
        let mut dropped = clip(0, 5.0, None, 0.0);
        dropped.kind = EventKind::PlayerDroppedFrames;
        dropped.data = EventData {
            frames: Some(12),
            ..EventData::default()
        };
        let events = [
            clip(2, 40.0, Some(40.1), -0.1),
            clip(1, 20.0, Some(20.1), -0.5),
            clip(2, 10.0, None, -0.02),
            dropped,
            clip(2, 50.0, Some(50.1), -0.3),
        ];
        let o = group_occurrences(&events);
        assert_eq!(o.len(), 3, "{o:?}");
        // First start orders the entries.
        assert_eq!(
            (o[0].kind, o[0].first_start),
            (EventKind::PlayerDroppedFrames, 5.0)
        );
        assert_eq!(o[0].frames, Some(12));
        assert_eq!((o[1].channels.clone(), o[1].first_start), (vec![2], 10.0));
        assert_eq!((o[1].count, o[1].first_end), (3, None));
        assert_eq!(o[1].peak_db, Some(-0.02));
        assert_eq!(o[1].frames, Some(3));
        assert_eq!((o[2].channels.clone(), o[2].count), (vec![1], 1));
        assert!(group_occurrences(&[]).is_empty());
    }
}
