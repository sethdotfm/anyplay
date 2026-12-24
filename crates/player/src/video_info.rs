//! What the COLOR and VIDEO tabs read from mpv after the first frame, the faults that mpv logs,
//! and the display options that change at run time.
//!
//! mpv's names (`bt.709`, `bt.2020-ncl`, `pq`) go to `anyplay_probe::color_report`, which meets
//! them with ffprobe's. The values come from `video-out-params`: `video-params` still holds the
//! decoder's `auto` for a moment after the first frame. Values that mpv has not decided yet read `auto` and become `None`.

use crate::core::{Core, Error};
use crate::events::{Event, LogLevel, LogLine};
use anyplay_probe::{ContentLightLevel, MasteringDisplay, PlayerColor, is_hdr_transfer};

/// mpv's OpenGL renderer swaps U and V of packed 4:2:2 (`uyvy422`, `yuyv422`; the macOS camera
/// format `2vuy` and 8-bit DeckLink), so skin shows blue. Planar 4:2:2 draws right.
pub fn is_packed_422(pixel_format: &str) -> bool {
    matches!(pixel_format, "uyvy422" | "yuyv422" | "yvyu422")
}

/// The `vf` value that converts packed 4:2:2 to planar 4:2:2 before the renderer, with no loss.
pub const PLANAR_422_FILTER: &str = "format=fmt=yuv422p";

/// The few property reads that this module makes, so that tests can use a fake.
pub trait PropertySource {
    fn prop_string(&self, name: &str) -> Option<String>;
    fn prop_f64(&self, name: &str) -> Option<f64>;
    fn prop_i64(&self, name: &str) -> Option<i64>;
}

impl PropertySource for Core {
    fn prop_string(&self, name: &str) -> Option<String> {
        self.property_string(name)
    }
    fn prop_f64(&self, name: &str) -> Option<f64> {
        self.property_f64(name)
    }
    fn prop_i64(&self, name: &str) -> Option<i64> {
        self.property_i64(name)
    }
}

/// Reads from the values that `Core::watch` keeps, so it never waits for the mpv core thread.
pub struct Watched<'a>(pub &'a Core);

impl PropertySource for Watched<'_> {
    fn prop_string(&self, name: &str) -> Option<String> {
        self.0.watched_string(name)
    }
    fn prop_f64(&self, name: &str) -> Option<f64> {
        self.0.watched_f64(name)
    }
    fn prop_i64(&self, name: &str) -> Option<i64> {
        self.0.watched_i64(name)
    }
}

/// The properties that the window reads on each update, with the format that `Watched` expects.
pub fn watch_for_display(core: &Core) {
    use crate::core::ObserveFormat::{Double, Int, Str};
    const NAMES: &[(&str, crate::core::ObserveFormat)] = &[
        ("time-pos", Double),
        ("audio-pts", Double),
        ("duration", Double),
        ("demuxer-start-time", Double),
        ("stream-pos", Int),
        ("width", Int),
        ("height", Int),
        ("dwidth", Int),
        ("dheight", Int),
        ("container-fps", Double),
        ("estimated-vf-fps", Double),
        ("video-bitrate", Double),
        ("audio-bitrate", Double),
        ("estimated-display-fps", Double),
        ("frame-drop-count", Int),
        ("decoder-frame-drop-count", Int),
        ("track-list", Str),
        ("hwdec-current", Str),
        ("video-params/colormatrix", Str),
        ("current-ao", Str),
        ("video-codec", Str),
        ("video-out-params/w", Int),
        ("video-out-params/h", Int),
        ("video-out-params/primaries", Str),
        ("video-out-params/gamma", Str),
        ("video-out-params/colormatrix", Str),
        ("video-out-params/colorlevels", Str),
        ("video-params/pixelformat", Str),
        ("video-out-params/prim-red-x", Double),
        ("video-out-params/prim-red-y", Double),
        ("video-out-params/prim-green-x", Double),
        ("video-out-params/prim-green-y", Double),
        ("video-out-params/prim-blue-x", Double),
        ("video-out-params/prim-blue-y", Double),
        ("video-out-params/prim-white-x", Double),
        ("video-out-params/prim-white-y", Double),
        ("video-out-params/min-luma", Double),
        ("video-out-params/max-luma", Double),
        ("video-out-params/max-cll", Double),
        ("video-out-params/max-fall", Double),
    ];
    for (n, f) in NAMES {
        // A property that this mpv lacks only leaves its readout empty.
        let _ = core.watch(n, *f);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decoder {
    /// The hardware decoder (`videotoolbox-copy`), or the software codec description.
    pub name: String,
    pub hardware: bool,
}

/// Values from mpv for the first frame.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoReport {
    /// What mpv used for the picture. `None` where mpv has not decided.
    pub color: PlayerColor,
    pub mastering_display: Option<MasteringDisplay>,
    pub content_light_level: Option<ContentLightLevel>,
    /// The transfer is PQ or HLG, so mpv maps the picture to SDR.
    pub tone_mapped: bool,
    pub decoder: Decoder,
    pub pixel_format: Option<String>,
    pub width: u32,
    pub height: u32,
}

fn decided(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty() && s != "auto" && s != "unknown")
}

/// Reads the report. `None` until mpv has a first frame, and for a file with no picture.
pub fn read_video_info(src: &impl PropertySource) -> Option<VideoReport> {
    let width = u32::try_from(src.prop_i64("video-out-params/w")?).ok()?;
    let height = u32::try_from(src.prop_i64("video-out-params/h")?).ok()?;
    let color = PlayerColor {
        primaries: decided(src.prop_string("video-out-params/primaries")),
        transfer: decided(src.prop_string("video-out-params/gamma")),
        matrix: decided(src.prop_string("video-out-params/colormatrix")),
        range: decided(src.prop_string("video-out-params/colorlevels")),
    };
    let f = |k: &str| src.prop_f64(&format!("video-out-params/{k}"));
    // The primaries exist only when the file carries mastering display metadata.
    let mastering_display = match (
        f("prim-red-x"),
        f("prim-red-y"),
        f("prim-green-x"),
        f("prim-green-y"),
        f("prim-blue-x"),
        f("prim-blue-y"),
        f("prim-white-x"),
        f("prim-white-y"),
    ) {
        (Some(rx), Some(ry), Some(gx), Some(gy), Some(bx), Some(by), Some(wx), Some(wy)) => {
            Some(MasteringDisplay {
                red: (rx, ry),
                green: (gx, gy),
                blue: (bx, by),
                white_point: (wx, wy),
                min_luminance_nits: f("min-luma").unwrap_or(0.0),
                max_luminance_nits: f("max-luma").unwrap_or(0.0),
            })
        }
        _ => None,
    };
    let content_light_level = match (f("max-cll"), f("max-fall")) {
        (Some(cll), Some(fall)) if cll > 0.0 || fall > 0.0 => Some(ContentLightLevel {
            max_cll_nits: cll.round() as u32,
            max_fall_nits: fall.round() as u32,
        }),
        _ => None,
    };
    let tone_mapped = color.transfer.as_deref().is_some_and(is_hdr_transfer);
    Some(VideoReport {
        tone_mapped,
        color,
        mastering_display,
        content_light_level,
        decoder: read_decoder(src),
        // Before the filters: the planar filter below must not hide the camera's own format.
        pixel_format: decided(src.prop_string("video-params/pixelformat")),
        width,
        height,
    })
}

pub fn read_decoder(src: &impl PropertySource) -> Decoder {
    let hw = src
        .prop_string("hwdec-current")
        .filter(|s| !s.is_empty() && s != "no");
    match hw {
        Some(name) => Decoder {
            name,
            hardware: true,
        },
        None => Decoder {
            name: src.prop_string("video-codec").unwrap_or_default(),
            hardware: false,
        },
    }
}

/// The measured rate may fall this far under the target before the player counts as behind.
pub const SLOW_TOLERANCE: f64 = 0.02;
/// Seconds that the measured rate stays under the limit before the readout turns red.
pub const SLOW_AFTER_S: f64 = 1.0;
/// Seconds of samples that the shown rate averages.
pub const AVERAGE_S: f64 = 1.0;

/// The display rate that the fact strip shows next to the nominal rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveRate {
    /// Frames per second on the display, averaged over `AVERAGE_S`.
    pub measured: f64,
    /// Below the target for more than `SLOW_AFTER_S`.
    pub slow: bool,
}

/// Averages the display rate and tells when the player cannot keep up.
#[derive(Clone, Debug, Default)]
pub struct RateMeter {
    samples: std::collections::VecDeque<(f64, f64)>,
    behind_since: Option<f64>,
    current: Option<LiveRate>,
}

impl RateMeter {
    /// Call on each update. `target` is the nominal rate times the speed. With nothing playing,
    /// or no rate to compare, the meter starts again so that old samples never show.
    pub fn update(&mut self, now: f64, measured: Option<f64>, target: Option<f64>, playing: bool) {
        let (Some(m), Some(t), true) = (measured, target, playing) else {
            *self = Self::default();
            return;
        };
        if !m.is_finite() || !t.is_finite() || t <= 0.0 {
            *self = Self::default();
            return;
        }
        self.samples.push_back((now, m));
        while self.samples.front().is_some_and(|s| now - s.0 > AVERAGE_S) {
            self.samples.pop_front();
        }
        let mean = self.samples.iter().map(|s| s.1).sum::<f64>() / self.samples.len() as f64;
        if mean < t * (1.0 - SLOW_TOLERANCE) {
            self.behind_since.get_or_insert(now);
        } else {
            self.behind_since = None;
        }
        let slow = self.behind_since.is_some_and(|s| now - s > SLOW_AFTER_S);
        self.current = Some(LiveRate {
            measured: mean,
            slow,
        });
    }

    pub fn read(&self) -> Option<LiveRate> {
        self.current
    }
}

/// The rate of pictures on screen: the target rate less the frames dropped in the last
/// `AVERAGE_S`. mpv's `estimated-display-fps` exists only in display-sync mode, and files play
/// with `video-sync=audio`, so the drop counters are the measure that is always there.
#[derive(Clone, Debug, Default)]
pub struct ShownRate {
    samples: std::collections::VecDeque<(f64, u64)>,
}

impl ShownRate {
    /// Call on each update with the dropped-frame total since the file loaded. Returns `None`
    /// while not playing, so the `RateMeter` that takes the result starts again.
    pub fn update(
        &mut self,
        now: f64,
        dropped: u64,
        target: Option<f64>,
        playing: bool,
    ) -> Option<f64> {
        let (Some(t), true) = (target, playing) else {
            self.samples.clear();
            return None;
        };
        if !t.is_finite() || t <= 0.0 {
            self.samples.clear();
            return None;
        }
        // A total that went down (a reset) starts the window again.
        if self.samples.back().is_some_and(|s| dropped < s.1) {
            self.samples.clear();
        }
        self.samples.push_back((now, dropped));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|s| now - s.0 > AVERAGE_S)
        {
            self.samples.pop_front();
        }
        let &(t0, d0) = self.samples.front()?;
        let span = now - t0;
        if span <= 0.0 {
            return Some(t);
        }
        Some((t - (dropped - d0) as f64 / span).max(0.0))
    }
}

/// Seconds after a seek or scrub in which dropped frames do not count: the decoder catches
/// up after a seek and drops frames that were never late in play.
pub const DROP_SETTLE_S: f64 = 0.5;

/// Tells when dropped frames are from a seek: while one is active, and `DROP_SETTLE_S` after.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeekGate {
    seeking: bool,
    settle_until: f64,
}

impl SeekGate {
    /// Call on each update with the time `now` (seconds) and whether a seek is active.
    pub fn update(&mut self, seeking: bool, now: f64) {
        if seeking {
            self.seeking = true;
        } else if self.seeking {
            self.seeking = false;
            self.settle_until = now + DROP_SETTLE_S;
        }
    }

    pub fn closed(&self, now: f64) -> bool {
        self.seeking || now < self.settle_until
    }
}

/// Frames dropped since the last reset. mpv's counters only grow, so a reset keeps a baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DropCounter {
    base_vo: i64,
    base_decoder: i64,
    /// Counters at the last `track`, and the drops that came while the gate was closed.
    seen_vo: i64,
    seen_decoder: i64,
    ignored_vo: i64,
    ignored_decoder: i64,
    gate: SeekGate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DroppedFrames {
    /// Dropped by the video output because they were late.
    pub output: u32,
    /// Dropped by the decoder.
    pub decoder: u32,
}

impl DroppedFrames {
    pub fn total(&self) -> u32 {
        self.output.saturating_add(self.decoder)
    }
}

fn counters(src: &impl PropertySource) -> (i64, i64) {
    (
        src.prop_i64("frame-drop-count").unwrap_or(0),
        src.prop_i64("decoder-frame-drop-count").unwrap_or(0),
    )
}

impl DropCounter {
    /// Starts from the counters now. Call it when a file loads, because mpv counts across files.
    pub fn reset(&mut self, src: &impl PropertySource) {
        let (vo, dec) = counters(src);
        *self = DropCounter {
            base_vo: vo,
            base_decoder: dec,
            seen_vo: vo,
            seen_decoder: dec,
            ..DropCounter::default()
        };
    }

    /// Call on each update. Drops that come during a seek, or just after, are set aside.
    pub fn track(&mut self, src: &impl PropertySource, seeking: bool, now: f64) {
        self.gate.update(seeking, now);
        let (vo, dec) = counters(src);
        if self.gate.closed(now) {
            // A counter that went backwards (a new file) restarted from zero.
            self.ignored_vo += vo - if vo < self.seen_vo { 0 } else { self.seen_vo };
            self.ignored_decoder += dec
                - if dec < self.seen_decoder {
                    0
                } else {
                    self.seen_decoder
                };
        }
        self.seen_vo = vo;
        self.seen_decoder = dec;
    }

    pub fn read(&self, src: &impl PropertySource) -> DroppedFrames {
        let (vo, dec) = counters(src);
        // A counter that went backwards (a new file) counts from zero.
        let since = |now: i64, base: i64| u32::try_from((now - base).max(0)).unwrap_or(u32::MAX);
        let (vo_base, dec_base) = (
            if vo < self.base_vo { 0 } else { self.base_vo },
            if dec < self.base_decoder {
                0
            } else {
                self.base_decoder
            },
        );
        DroppedFrames {
            output: since(vo - self.ignored_vo, vo_base),
            decoder: since(dec - self.ignored_decoder, dec_base),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The demuxer found damaged or missing data.
    Read(String),
    /// The decoder could not decode a frame.
    Decode(String),
}

/// Maps one mpv log line to a fault. Samples are in the tests (from `truncated.mp4`).
pub fn classify_log(line: &LogLine) -> Option<Fault> {
    if line.level > LogLevel::Warn {
        return None;
    }
    let text = line.text.to_ascii_lowercase();
    let p = line.prefix.as_str();
    if p.starts_with("ffmpeg/demuxer") || p == "demux" || p == "lavf" || p == "mkv" {
        let damaged = [
            "packet corrupt",
            "partial file",
            "incomplete file",
            "truncated",
            "invalid data",
            "error while reading",
            "i/o error",
        ];
        return damaged
            .iter()
            .any(|k| text.contains(k))
            .then(|| Fault::Read(line.text.clone()));
    }
    let decoder = p.starts_with("ffmpeg/video") || p.starts_with("ffmpeg/audio");
    if decoder && NOT_DAMAGE.iter().any(|k| text.contains(k)) {
        return None;
    }
    // Each codec has its own words for damage, so the level decides. At level warn a decoder also
    // reports things that are not damage, so there the words decide. `ad` stays out: it has one
    // line for all causes, and a seek in a good MPEG program stream gives it too.
    let bad = [
        "error while decoding",
        "invalid nal",
        "error splitting",
        "decode error",
        "corrupt",
        "missing picture",
        "invalid data",
    ];
    let damaged = (decoder && line.level <= LogLevel::Error)
        || ((p == "vd" || p.starts_with("ffmpeg/video")) && bad.iter().any(|k| text.contains(k)));
    damaged.then(|| Fault::Decode(line.text.clone()))
}

/// Decoder lines that a good file gives, in lower case: from the pinned FFmpeg, on good files.
const NOT_DAMAGE: &[&str] = &[
    // A start or a seek between keyframes: the pictures before them were never read.
    "mmco: unref short failure",
    "number of reference frames",
    "missing reference picture",
    "reference picture missing",
    "co located pocs unavailable",
    "could not find ref with poc",
    "error constructing the frame rps",
    "not all references are available",
    "keyframe",
    "non-existing pps",
    "non-existing sps",
    "pps id out of range",
    "no frame!",
    "invalid frame dimensions 0x0",
    // The same for MPEG audio: a seek lands inside a frame.
    "header missing",
    // Hardware decode that does not work on this computer. A picture that it cannot decode also
    // gives the `vd` line, which counts.
    "hwaccel",
    "hardware",
    "videotoolbox",
    "vt decoder",
    "setup for format",
    "get_format",
    "get_buffer",
    "failed to ",
];

/// Counts faults from the event stream. Feed it every event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaultTracker {
    pub read_errors: u32,
    pub decode_errors: u32,
    pub last: Option<Fault>,
}

impl FaultTracker {
    pub fn observe(&mut self, ev: &Event) -> Option<Fault> {
        let Event::Log(line) = ev else { return None };
        let fault = classify_log(line)?;
        match fault {
            Fault::Read(_) => self.read_errors = self.read_errors.saturating_add(1),
            Fault::Decode(_) => self.decode_errors = self.decode_errors.saturating_add(1),
        }
        self.last = Some(fault.clone());
        Some(fault)
    }

    pub fn total(&self) -> u32 {
        self.read_errors.saturating_add(self.decode_errors)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The settings that change the picture path while a file is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplaySettings {
    /// `hwdec=auto-copy`. Software decode otherwise.
    pub hwdec: bool,
    /// Use the display's ICC profile. Off by default (ADR 0008).
    pub icc_profile: bool,
}

/// Applies the settings to a running core. mpv restarts the decoder on a `hwdec` change.
pub fn apply_display_settings(core: &Core, s: &DisplaySettings) -> Result<(), Error> {
    core.set_property("hwdec", if s.hwdec { "auto-copy" } else { "no" })?;
    core.set_property("icc-profile-auto", if s.icc_profile { "yes" } else { "no" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_422_is_drawn_as_planar() {
        for f in ["uyvy422", "yuyv422", "yvyu422"] {
            assert!(is_packed_422(f), "{f}");
        }
        // Planar and RGB formats draw right as they are, so they keep no filter.
        for f in ["yuv422p", "yuv422p10le", "nv12", "yuv420p", "bgr0", "v210"] {
            assert!(!is_packed_422(f), "{f}");
        }
        assert_eq!(PLANAR_422_FILTER, "format=fmt=yuv422p");
    }
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(std::cell::RefCell<HashMap<String, String>>);

    impl Fake {
        fn set(&self, k: &str, v: &str) {
            self.0.borrow_mut().insert(k.into(), v.into());
        }
    }

    impl PropertySource for Fake {
        fn prop_string(&self, n: &str) -> Option<String> {
            self.0.borrow().get(n).cloned()
        }
        fn prop_f64(&self, n: &str) -> Option<f64> {
            self.prop_string(n)?.parse().ok()
        }
        fn prop_i64(&self, n: &str) -> Option<i64> {
            self.prop_string(n)?.parse().ok()
        }
    }

    #[test]
    fn dropped_frame_counter() {
        let f = Fake::default();
        f.set("frame-drop-count", "1");
        f.set("decoder-frame-drop-count", "0");
        let mut c = DropCounter::default();
        // Before any reset the counter is mpv's own.
        assert_eq!(
            c.read(&f),
            DroppedFrames {
                output: 1,
                decoder: 0
            }
        );
        c.reset(&f);
        assert_eq!(c.read(&f).total(), 0);
        f.set("frame-drop-count", "6");
        f.set("decoder-frame-drop-count", "3");
        assert_eq!(
            c.read(&f),
            DroppedFrames {
                output: 5,
                decoder: 3
            }
        );
        assert_eq!(c.read(&f).total(), 8);
        c.reset(&f);
        assert_eq!(c.read(&f).total(), 0);
        // A new file starts mpv's counters again.
        f.set("frame-drop-count", "2");
        f.set("decoder-frame-drop-count", "0");
        assert_eq!(
            c.read(&f),
            DroppedFrames {
                output: 2,
                decoder: 0
            }
        );
    }

    #[test]
    fn counter_sets_aside_drops_from_a_seek_and_its_settle_time() {
        let f = Fake::default();
        f.set("frame-drop-count", "0");
        f.set("decoder-frame-drop-count", "0");
        let mut c = DropCounter::default();
        c.reset(&f);
        c.track(&f, false, 0.0);
        f.set("frame-drop-count", "4");
        c.track(&f, true, 1.0);
        f.set("frame-drop-count", "6");
        c.track(&f, false, 1.1);
        f.set("frame-drop-count", "7");
        c.track(&f, false, 1.5);
        assert_eq!(c.read(&f).total(), 0, "inside the settle time");
        f.set("frame-drop-count", "9");
        c.track(&f, false, 1.7);
        assert_eq!(c.read(&f).total(), 2, "after the settle time");
    }

    #[test]
    fn missing_counters_read_zero() {
        assert_eq!(DropCounter::default().read(&Fake::default()).total(), 0);
    }

    #[test]
    fn no_report_before_the_first_frame() {
        assert_eq!(read_video_info(&Fake::default()), None);
    }

    #[test]
    fn auto_values_are_not_decided() {
        let f = Fake::default();
        f.set("video-out-params/w", "320");
        f.set("video-out-params/h", "180");
        f.set("video-out-params/primaries", "auto");
        f.set("video-out-params/gamma", "bt.1886");
        f.set("video-out-params/colormatrix", "bt.601");
        f.set("video-out-params/colorlevels", "limited");
        let r = read_video_info(&f).unwrap();
        assert_eq!(r.color.primaries, None);
        assert_eq!(r.color.transfer.as_deref(), Some("bt.1886"));
        assert!(!r.tone_mapped);
        assert_eq!(r.mastering_display, None);
        assert_eq!(r.content_light_level, None);
    }

    #[test]
    fn hdr_values_and_tone_mapped_flag() {
        let f = Fake::default();
        for (k, v) in [
            ("w", "320"),
            ("h", "180"),
            ("gamma", "pq"),
            ("max-cll", "1000.000000"),
            ("max-fall", "400.000000"),
            ("max-luma", "1000.000000"),
            ("min-luma", "0.000100"),
            ("prim-red-x", "0.68"),
            ("prim-red-y", "0.32"),
            ("prim-green-x", "0.265"),
            ("prim-green-y", "0.69"),
            ("prim-blue-x", "0.15"),
            ("prim-blue-y", "0.06"),
            ("prim-white-x", "0.3127"),
            ("prim-white-y", "0.329"),
        ] {
            f.set(&format!("video-out-params/{k}"), v);
        }
        let r = read_video_info(&f).unwrap();
        assert!(r.tone_mapped);
        assert_eq!(
            r.content_light_level,
            Some(ContentLightLevel {
                max_cll_nits: 1000,
                max_fall_nits: 400
            })
        );
        let m = r.mastering_display.unwrap();
        assert_eq!(m.max_luminance_nits, 1000.0);
        assert_eq!(m.red, (0.68, 0.32));
        assert_eq!((m.green, m.blue), ((0.265, 0.69), (0.15, 0.06)));
        assert_eq!(m.white_point, (0.3127, 0.329));
        assert_eq!(m.min_luminance_nits, 0.0001);
        // Many files state only one of the two light levels. Two zeros state neither.
        for (cll, fall, want) in [("1000", "0", true), ("0", "400", true), ("0", "0", false)] {
            f.set("video-out-params/max-cll", cll);
            f.set("video-out-params/max-fall", fall);
            let r = read_video_info(&f).unwrap();
            assert_eq!(r.content_light_level.is_some(), want, "{cll} {fall}");
        }
    }

    #[test]
    fn hlg_has_no_light_level_when_the_file_gives_none() {
        let f = Fake::default();
        for (k, v) in [
            ("w", "320"),
            ("h", "180"),
            ("gamma", "hlg"),
            ("max-cll", "0.000000"),
            ("max-fall", "0.000000"),
            ("max-luma", "1000.000000"),
        ] {
            f.set(&format!("video-out-params/{k}"), v);
        }
        let r = read_video_info(&f).unwrap();
        assert!(r.tone_mapped);
        assert_eq!(r.content_light_level, None);
        assert_eq!(r.mastering_display, None);
    }

    #[test]
    fn decoder_name_is_the_hardware_decoder_or_the_codec() {
        let f = Fake::default();
        f.set("video-codec", "H.264 / AVC");
        f.set("hwdec-current", "no");
        assert_eq!(
            read_decoder(&f),
            Decoder {
                name: "H.264 / AVC".into(),
                hardware: false
            }
        );
        f.set("hwdec-current", "videotoolbox-copy");
        assert_eq!(
            read_decoder(&f),
            Decoder {
                name: "videotoolbox-copy".into(),
                hardware: true
            }
        );
    }

    fn line(level: LogLevel, prefix: &str, text: &str) -> LogLine {
        LogLine {
            level,
            prefix: prefix.into(),
            text: text.into(),
        }
    }

    #[test]
    fn log_lines_of_a_truncated_file_classify() {
        // Samples from mpv 0.42 playing truncated.mp4.
        let read = [
            (
                LogLevel::Warn,
                "ffmpeg/demuxer",
                "mov,mp4,m4a,3gp,3g2,mj2: Packet corrupt (stream = 0, dts = 31744).",
            ),
            (
                LogLevel::Error,
                "ffmpeg/demuxer",
                "mov,mp4,m4a,3gp,3g2,mj2: stream 0, offset 0x1a0f8: partial file",
            ),
        ];
        let decode = [
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: Invalid NAL unit size (1451 > 449).",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: Error splitting the input into NAL units.",
            ),
            (LogLevel::Warn, "vd", "Error while decoding frame!"),
        ];
        for (l, p, t) in read {
            assert!(
                matches!(classify_log(&line(l, p, t)), Some(Fault::Read(_))),
                "{t}"
            );
        }
        for (l, p, t) in decode {
            assert!(
                matches!(classify_log(&line(l, p, t)), Some(Fault::Decode(_))),
                "{t}"
            );
        }
    }

    #[test]
    fn a_matroska_file_that_is_cut_is_a_read_fault() {
        // mpv reads Matroska with its own demuxer, so the line has another prefix than MP4.
        let t = "mkv metadata beyond end of file - incomplete file?";
        assert!(
            matches!(
                classify_log(&line(LogLevel::Warn, "mkv", t)),
                Some(Fault::Read(_))
            ),
            "{t}"
        );
    }

    #[test]
    fn ordinary_log_lines_are_not_faults() {
        for (l, p, t) in [
            (LogLevel::Warn, "cplayer", "Audio device underrun detected."),
            (LogLevel::Info, "vd", "Error while decoding frame!"),
            (
                LogLevel::Warn,
                "ffmpeg/demuxer",
                "mov: timestamps are unset in a packet",
            ),
            (
                LogLevel::Error,
                "ffmpeg",
                "NULL: missing picture in access unit with size 453",
            ),
        ] {
            assert_eq!(classify_log(&line(l, p, t)), None, "{t}");
        }
    }

    #[test]
    fn each_codec_has_its_own_words_for_damage() {
        // From files with random bytes in them, one group for each codec.
        for (p, t) in [
            ("ffmpeg/video", "prores: ac tex damaged 1024, 1024"),
            ("ffmpeg/video", "prores: invalid plane data size"),
            ("ffmpeg/video", "hevc: CABAC_MAX_BIN : 32"),
            (
                "ffmpeg/video",
                "hevc: The cu_qp_delta 28 is outside the valid range [-26, 25].",
            ),
            ("ffmpeg/video", "mpeg2video: ac-tex damaged at 4 12"),
            ("ffmpeg/video", "mpeg2video: slice mismatch"),
            ("ffmpeg/video", "h264: Reference 4 >= 4"),
            (
                "ffmpeg/video",
                "h264: cabac decode of qscale diff failed at 8 11",
            ),
            ("ffmpeg/video", "dnxhd: 3 lines with errors"),
            ("ffmpeg/video", "mjpeg: overread 8"),
            (
                "ffmpeg/audio",
                "aac: Input buffer exhausted before END element found",
            ),
            ("ffmpeg/audio", "ac3: error decoding the audio block"),
        ] {
            assert!(
                matches!(
                    classify_log(&line(LogLevel::Error, p, t)),
                    Some(Fault::Decode(_))
                ),
                "{t}"
            );
        }
    }

    #[test]
    fn decoder_lines_of_a_good_file_are_not_faults() {
        for (l, p, t) in [
            // A seek, or the start of a recording, between keyframes.
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: mmco: unref short failure",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: number of reference frames (0+4) exceeds max (3; probably corrupt input), discarding one",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: Missing reference picture, default is 65536",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: reference picture missing during reorder",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: co located POCs unavailable",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: non-existing PPS 0 referenced",
            ),
            (LogLevel::Error, "ffmpeg/video", "h264: no frame!"),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "hevc: Could not find ref with POC 41",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "hevc: Error constructing the frame RPS.",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "hevc: PPS id out of range: 0",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "mpeg2video: Invalid frame dimensions 0x0.",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "mpeg4: warning: first frame is no keyframe",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "vp9: Not all references are available",
            ),
            (LogLevel::Error, "ffmpeg/audio", "mp2: Header missing"),
            (LogLevel::Error, "ad", "Error decoding audio."),
            // Things a decoder says that are not damage.
            (
                LogLevel::Warn,
                "ffmpeg/video",
                "hevc: Skipping invalid undecodable NALU: 1",
            ),
            (
                LogLevel::Warn,
                "ffmpeg/audio",
                "aac: Gain control is not implemented.",
            ),
            // Hardware decode that does not start.
            (
                LogLevel::Error,
                "ffmpeg/video",
                "hevc: Failed setup for format videotoolbox_vld: hwaccel initialisation returned error.",
            ),
            (
                LogLevel::Error,
                "ffmpeg/video",
                "h264: Failed to create D3D11VA video decoder",
            ),
        ] {
            assert_eq!(classify_log(&line(l, p, t)), None, "{t}");
        }
    }

    #[test]
    fn tracker_counts_and_clears() {
        let mut t = FaultTracker::default();
        let ev = |p: &str, x: &str| Event::Log(line(LogLevel::Error, p, x));
        assert!(
            t.observe(&ev("ffmpeg/video", "h264: Error splitting the input"))
                .is_some()
        );
        assert!(
            t.observe(&ev("ffmpeg/demuxer", "mov: partial file"))
                .is_some()
        );
        assert!(t.observe(&Event::FileLoaded).is_none());
        assert_eq!((t.decode_errors, t.read_errors, t.total()), (1, 1, 2));
        t.clear();
        assert_eq!(t, FaultTracker::default());
    }

    #[test]
    fn shown_rate_is_the_target_without_drops() {
        let mut r = ShownRate::default();
        let mut last = None;
        for i in 0..=20 {
            last = r.update(f64::from(i) * 0.1, 0, Some(59.94), true);
        }
        assert_eq!(last, Some(59.94));
    }

    #[test]
    fn the_shown_rate_covers_the_last_second_only_late_in_a_play() {
        let (mut shown, mut meter) = (ShownRate::default(), RateMeter::default());
        // Updates at 10 a second, two hours in. 5 frames drop at once after 10 s.
        let at = |i: u32| 7200.0 + f64::from(i) * 0.1;
        for i in 0..=120 {
            let dropped = if i < 100 { 0 } else { 5 };
            let rate = shown.update(at(i), dropped, Some(25.0), true).unwrap();
            meter.update(
                at(i),
                Some(if i < 100 { 25.0 } else { 20.0 }),
                Some(25.0),
                true,
            );
            match i {
                100 => assert!((rate - 20.0).abs() < 0.6, "at the drop: {rate}"),
                0..100 | 112.. => assert_eq!(rate, 25.0, "update {i}"),
                _ => {}
            }
            if i == 105 {
                // Six updates at 20 and four or five at 25.
                let mean = meter.read().unwrap().measured;
                assert!((21.9..22.6).contains(&mean), "{mean}");
            }
        }
        // The last 2 s ran at 20: the 10 good seconds before them do not count.
        assert_eq!(meter.read().unwrap().measured, 20.0);
        for bad in [0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(shown.update(at(121), 5, Some(bad), true), None, "{bad}");
        }
        meter.update(at(121), Some(f64::NAN), Some(25.0), true);
        assert_eq!(meter.read(), None);
        // One drop in the first half second of a play is a rate of two a second.
        shown.update(0.0, 0, Some(25.0), true);
        assert_eq!(shown.update(0.5, 1, Some(25.0), true), Some(23.0));
    }

    #[test]
    fn a_seek_in_a_second_file_hides_none_of_its_later_drops() {
        let f = Fake::default();
        // mpv still counts the drops of the file before.
        f.set("frame-drop-count", "100");
        f.set("decoder-frame-drop-count", "40");
        let mut c = DropCounter::default();
        c.reset(&f);
        // 3 pictures and 4 decoder frames drop in the seek and just after it.
        f.set("frame-drop-count", "102");
        f.set("decoder-frame-drop-count", "43");
        c.track(&f, true, 10.0);
        f.set("frame-drop-count", "103");
        f.set("decoder-frame-drop-count", "44");
        c.track(&f, false, 10.1);
        c.track(&f, false, 10.1 + DROP_SETTLE_S + 0.1);
        f.set("frame-drop-count", "106");
        f.set("decoder-frame-drop-count", "46");
        let d = c.read(&f);
        assert_eq!((d.output, d.decoder), (3, 2));
    }

    #[test]
    fn shown_rate_subtracts_drops_per_second() {
        let mut r = ShownRate::default();
        let mut last = None;
        // 30 drops a second at 59.94 target.
        for i in 0..=20u32 {
            last = r.update(f64::from(i) * 0.1, u64::from(i) * 3, Some(59.94), true);
        }
        let shown = last.unwrap();
        assert!((shown - 29.94).abs() < 0.5, "{shown}");
    }

    #[test]
    fn shown_rate_feeds_a_slow_rate_meter() {
        let (mut r, mut m) = (ShownRate::default(), RateMeter::default());
        for i in 0..=30u32 {
            let now = f64::from(i) * 0.1;
            let shown = r.update(now, u64::from(i) * 2, Some(59.94), true);
            m.update(now, shown, Some(59.94), true);
        }
        let live = m.read().unwrap();
        assert!(live.slow);
        assert!(live.measured < 45.0, "{}", live.measured);
    }

    #[test]
    fn shown_rate_clears_when_not_playing() {
        let mut r = ShownRate::default();
        r.update(0.0, 0, Some(25.0), true);
        r.update(0.5, 10, Some(25.0), true);
        assert_eq!(r.update(0.6, 10, Some(25.0), false), None);
        assert_eq!(r.update(0.7, 10, Some(25.0), true), Some(25.0));
    }

    #[test]
    fn rate_meter_stays_neutral_while_the_player_keeps_up() {
        let mut m = RateMeter::default();
        for i in 0..40 {
            m.update(f64::from(i) * 0.1, Some(24.6), Some(25.0), true);
        }
        let r = m.read().unwrap();
        assert!((r.measured - 24.6).abs() < 1e-9);
        assert!(!r.slow, "1.6% under is inside the tolerance");
    }

    #[test]
    fn rate_meter_turns_slow_only_after_a_second_behind() {
        let mut m = RateMeter::default();
        m.update(0.0, Some(20.0), Some(25.0), true);
        m.update(1.0, Some(20.0), Some(25.0), true);
        assert!(!m.read().unwrap().slow, "exactly one second is not more");
        m.update(1.1, Some(20.0), Some(25.0), true);
        assert!(m.read().unwrap().slow);
        // One good second clears it.
        for i in 0..12 {
            m.update(1.2 + f64::from(i) * 0.1, Some(25.0), Some(25.0), true);
        }
        assert!(!m.read().unwrap().slow);
    }

    #[test]
    fn rate_meter_follows_the_speed_in_the_target() {
        let mut m = RateMeter::default();
        for i in 0..30 {
            m.update(f64::from(i) * 0.1, Some(25.0), Some(50.0), true);
        }
        assert!(m.read().unwrap().slow, "25 fps at 2x is behind");
    }

    #[test]
    fn rate_meter_forgets_when_paused_or_without_a_rate() {
        let mut m = RateMeter::default();
        m.update(0.0, Some(20.0), Some(25.0), true);
        m.update(2.0, Some(20.0), Some(25.0), true);
        assert!(m.read().unwrap().slow);
        m.update(2.1, Some(20.0), Some(25.0), false);
        assert_eq!(m.read(), None);
        m.update(2.2, Some(20.0), Some(25.0), true);
        assert!(!m.read().unwrap().slow, "the timer starts again");
        m.update(2.3, None, Some(25.0), true);
        assert_eq!(m.read(), None);
        m.update(2.4, Some(f64::NAN), Some(25.0), true);
        assert_eq!(m.read(), None);
    }
}
