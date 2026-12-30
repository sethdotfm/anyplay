//! The live sources of the CAMERA panel (SPEC 7.11): what each one can do, and the rules that
//! keep a choice of size, frame rate and color to one that the device has. No drawing here.

use crate::labels;

/// The groups of the DEVICE list, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceKind {
    Camera,
    Card,
    Ndi,
}

impl SourceKind {
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::Camera => labels::CAMERA,
            SourceKind::Card => labels::CARD,
            SourceKind::Ndi => labels::NDI,
        }
    }
}

/// A pixel format. Declared best first: 4:2:2 keeps all the color lines of the signal, 4:2:0
/// keeps half, and RGB is a conversion that the device or the system made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Color {
    Uyvy,
    Yuyv,
    Yvyu,
    Nv12,
    Planar420,
    Bgra,
    Argb,
    Bgr24,
    Rgb24,
    Rgb565,
    Rgb555,
}

impl Color {
    /// For the live bar, which has one line for the whole mode.
    pub fn short(self) -> &'static str {
        match self {
            Color::Uyvy => labels::SHORT_UYVY,
            Color::Yuyv => labels::SHORT_YUYV,
            Color::Yvyu => labels::SHORT_YVYU,
            Color::Nv12 => labels::SHORT_NV12,
            Color::Planar420 => labels::SHORT_I420,
            Color::Bgra => labels::SHORT_BGRA,
            Color::Argb => labels::SHORT_ARGB,
            Color::Bgr24 => labels::SHORT_BGR24,
            Color::Rgb24 => labels::SHORT_RGB24,
            Color::Rgb565 => labels::SHORT_RGB565,
            Color::Rgb555 => labels::SHORT_RGB555,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Color::Uyvy => labels::COLOR_UYVY,
            Color::Yuyv => labels::COLOR_YUYV,
            Color::Yvyu => labels::COLOR_YVYU,
            Color::Nv12 => labels::COLOR_NV12,
            Color::Planar420 => labels::COLOR_PLANAR_420,
            Color::Bgra => labels::COLOR_BGRA,
            Color::Argb => labels::COLOR_ARGB,
            Color::Bgr24 => labels::COLOR_BGR24,
            Color::Rgb24 => labels::COLOR_RGB24,
            Color::Rgb565 => labels::COLOR_RGB565,
            Color::Rgb555 => labels::COLOR_RGB555,
        }
    }
}

/// One thing that a device does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceMode {
    pub width: u32,
    pub height: u32,
    /// The exact rate that the device reports.
    pub fps: f64,
    /// `None` when the device does not report one.
    pub color: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Formats {
    /// The operator chooses. Empty when the device gives no list: it then opens as it likes.
    Modes(Vec<SourceMode>),
    /// The source sets its own size and rate, as an NDI sender does.
    FromSource,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioChoice {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// Stable across list reads, unlike the place in the list.
    pub id: String,
    pub kind: SourceKind,
    pub name: String,
    pub formats: Formats,
    /// The audio inputs that can go with this source.
    pub audio: Vec<AudioChoice>,
    /// The mode that the operator opened last on this source.
    pub last_mode: Option<SourceMode>,
    /// The audio input that goes with this source by default. `None` is NO AUDIO.
    pub default_audio: Option<String>,
    /// The name of the paired input while it is not in the list.
    pub missing_audio: Option<String>,
    /// Another application holds it.
    pub busy: bool,
    /// False for a source that is listed but cannot open.
    pub playable: bool,
}

impl Source {
    pub fn modes(&self) -> &[SourceMode] {
        match &self.formats {
            Formats::Modes(m) => m,
            Formats::FromSource => &[],
        }
    }
}

/// What the open session uses.
#[derive(Clone, Debug, PartialEq)]
pub struct InUse {
    pub id: String,
    pub name: String,
    pub mode: Option<SourceMode>,
    pub audio: Option<AudioChoice>,
    /// Size and rate as they arrive, for a source that sets its own.
    pub size: Option<String>,
    pub rate: Option<String>,
    /// False when the open failed, or the video did: OPEN then tries the same choice again.
    pub running: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    pub list: Vec<Source>,
    /// The source that opened last, which the panel starts on.
    pub last: Option<String>,
    pub in_use: Option<InUse>,
    pub camera_denied: bool,
    pub audio_denied: bool,
    /// The system gave no list, which is not the same as an empty one.
    pub list_failed: bool,
}

impl Sources {
    pub fn get(&self, id: &str) -> Option<&Source> {
        self.list.iter().find(|s| s.id == id)
    }

    /// Where the panel starts: the source in use, then the last one, then the first that opens.
    pub fn start(&self) -> Option<&Source> {
        let known = |id: Option<&str>| id.and_then(|id| self.get(id));
        known(self.in_use.as_ref().map(|u| u.id.as_str()))
            .or_else(|| known(self.last.as_deref()))
            .or_else(|| self.list.iter().find(|s| s.playable))
            .or_else(|| self.list.first())
    }
}

fn same_rate(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

fn size(m: &SourceMode) -> (u32, u32) {
    (m.width, m.height)
}

pub fn same_mode(a: &SourceMode, b: &SourceMode) -> bool {
    size(a) == size(b) && same_rate(a.fps, b.fps) && a.color == b.color
}

/// Best first, with no report last.
fn color_rank(color: Option<Color>) -> (bool, Option<Color>) {
    (color.is_none(), color)
}

pub fn color_label(color: Option<Color>) -> &'static str {
    color.map_or(labels::NOT_LISTED, Color::label)
}

/// "29.97", "30".
pub fn rate_number(fps: f64) -> String {
    if same_rate(fps, fps.round()) {
        format!("{}", fps.round() as i64)
    } else {
        let t = format!("{fps:.2}");
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

pub fn rate_label(fps: f64) -> String {
    labels::with_unit(rate_number(fps), labels::FPS)
}

pub fn size_label((width, height): (u32, u32)) -> String {
    labels::frame_size(width, height)
}

/// "16:9" for the shapes that have a usual name, "" for the rest.
pub fn aspect_label((width, height): (u32, u32)) -> &'static str {
    const SHAPES: [(f64, &str); 5] = [
        (16.0 / 9.0, "16:9"),
        (16.0 / 10.0, "16:10"),
        (4.0 / 3.0, "4:3"),
        (3.0 / 2.0, "3:2"),
        (1.0, "1:1"),
    ];
    let ratio = f64::from(width) / f64::from(height.max(1));
    SHAPES
        .iter()
        .find(|(r, _)| (ratio - r).abs() < 0.01)
        .map_or("", |(_, name)| name)
}

/// Every size, in the order of the device list.
pub fn sizes(modes: &[SourceMode]) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for m in modes {
        if !out.contains(&size(m)) {
            out.push(size(m));
        }
    }
    out
}

/// The rates at one size, highest first.
pub fn rates(modes: &[SourceMode], at: (u32, u32)) -> Vec<f64> {
    let mut out: Vec<f64> = modes
        .iter()
        .filter(|m| size(m) == at)
        .map(|m| m.fps)
        .collect();
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup_by(|a, b| same_rate(*a, *b));
    out
}

/// The color formats at one size and rate, best first.
pub fn colors(modes: &[SourceMode], at: (u32, u32), fps: f64) -> Vec<Option<Color>> {
    let mut out: Vec<Option<Color>> = modes
        .iter()
        .filter(|m| size(m) == at && same_rate(m.fps, fps))
        .map(|m| m.color)
        .collect();
    out.sort_by_key(|c| color_rank(*c));
    out.dedup();
    out
}

/// The best normal mode (SPEC 7.11). In this order: a video rate (23.98 to 60), a 16:9 picture
/// of 720 lines or more, the most pixels, the highest rate, the color format nearest the signal.
pub fn best(modes: &[SourceMode]) -> Option<SourceMode> {
    let key = |m: &SourceMode| {
        (
            (23.9..=60.5).contains(&m.fps),
            m.height >= 720 && aspect_label(size(m)) == "16:9",
            u64::from(m.width) * u64::from(m.height),
            (m.fps * 1000.0).round() as i64,
            std::cmp::Reverse(color_rank(m.color)),
        )
    };
    modes.iter().copied().max_by_key(key)
}

/// The mode of the device that is nearest to `want`: the same size if the device has it, else the
/// nearest number of pixels; then the nearest rate, the higher of two; then the same color, else
/// the best one.
pub fn nearest(modes: &[SourceMode], want: SourceMode) -> Option<SourceMode> {
    let pixels = |m: &SourceMode| i64::from(m.width) * i64::from(m.height);
    modes.iter().copied().min_by(|a, b| {
        let key = |m: &SourceMode| (size(m) != size(&want), (pixels(m) - pixels(&want)).abs());
        let other_color = |m: &SourceMode| (m.color != want.color, color_rank(m.color));
        key(a)
            .cmp(&key(b))
            .then_with(|| {
                (a.fps - want.fps)
                    .abs()
                    .total_cmp(&(b.fps - want.fps).abs())
            })
            .then_with(|| b.fps.total_cmp(&a.fps))
            .then_with(|| other_color(a).cmp(&other_color(b)))
    })
}

/// The mode to open with no choice made: the last one, or the nearest that is left of it, else
/// the best.
pub fn default_mode(modes: &[SourceMode], last: Option<SourceMode>) -> Option<SourceMode> {
    match last {
        Some(want) => nearest(modes, want),
        None => best(modes),
    }
}

/// One picker's new value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Size(u32, u32),
    Rate(f64),
    Color(Option<Color>),
}

/// `current` with one value changed. The new value stands. The pickers after it keep theirs when
/// the device has that combination, and else take the nearest one.
pub fn apply(modes: &[SourceMode], current: SourceMode, change: Change) -> SourceMode {
    let keep: Vec<SourceMode> = modes
        .iter()
        .copied()
        .filter(|m| match change {
            Change::Size(w, h) => size(m) == (w, h),
            Change::Rate(fps) => size(m) == size(&current) && same_rate(m.fps, fps),
            Change::Color(c) => {
                size(m) == size(&current) && same_rate(m.fps, current.fps) && m.color == c
            }
        })
        .collect();
    nearest(&keep, current).unwrap_or(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, fps: f64, color: Color) -> SourceMode {
        SourceMode {
            width,
            height,
            fps,
            color: Some(color),
        }
    }

    /// A webcam with a slow 4:3 still size, a 1080p set and a fast small size.
    fn webcam() -> Vec<SourceMode> {
        vec![
            mode(2592, 1944, 5.0, Color::Yuyv),
            mode(1920, 1080, 30.0, Color::Nv12),
            mode(1920, 1080, 30.0, Color::Uyvy),
            mode(1920, 1080, 29.97, Color::Nv12),
            mode(1920, 1440, 30.0, Color::Nv12),
            mode(1280, 720, 60.0, Color::Nv12),
            mode(1280, 720, 30.0, Color::Uyvy),
            mode(640, 480, 120.0, Color::Nv12),
        ]
    }

    #[test]
    fn best_mode_is_video_rate_then_hd_then_pixels_rate_color() {
        assert_eq!(best(&webcam()), Some(mode(1920, 1080, 30.0, Color::Uyvy)));
        // With no 16:9 HD picture, the largest at a video rate.
        let square = [
            mode(640, 480, 30.0, Color::Nv12),
            mode(1600, 1200, 30.0, Color::Nv12),
            mode(2592, 1944, 5.0, Color::Nv12),
        ];
        assert_eq!(best(&square), Some(mode(1600, 1200, 30.0, Color::Nv12)));
        // A device with only slow or fast rates still has a best mode.
        let slow = [
            mode(640, 480, 5.0, Color::Nv12),
            mode(1280, 960, 5.0, Color::Nv12),
        ];
        assert_eq!(best(&slow), Some(slow[1]));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn default_mode_is_the_last_one_or_the_nearest_to_it() {
        let m = webcam();
        let last = mode(1280, 720, 30.0, Color::Uyvy);
        assert_eq!(default_mode(&m, Some(last)), Some(last));
        // The rate is gone: the same size, the nearest rate.
        assert_eq!(
            default_mode(&m, Some(mode(1280, 720, 50.0, Color::Nv12))),
            Some(mode(1280, 720, 60.0, Color::Nv12))
        );
        // The size is gone: the nearest number of pixels.
        assert_eq!(
            default_mode(&m, Some(mode(1280, 800, 30.0, Color::Nv12))),
            Some(mode(1280, 720, 30.0, Color::Uyvy))
        );
        assert_eq!(default_mode(&m, None), best(&m));
    }

    #[test]
    fn each_picker_offers_only_what_the_ones_before_it_allow() {
        let m = webcam();
        assert_eq!(
            sizes(&m),
            [
                (2592, 1944),
                (1920, 1080),
                (1920, 1440),
                (1280, 720),
                (640, 480)
            ]
        );
        assert_eq!(rates(&m, (1920, 1080)), [30.0, 29.97]);
        assert_eq!(rates(&m, (640, 480)), [120.0]);
        assert_eq!(
            colors(&m, (1920, 1080), 30.0),
            [Some(Color::Uyvy), Some(Color::Nv12)]
        );
        assert_eq!(colors(&m, (1920, 1080), 29.97), [Some(Color::Nv12)]);
    }

    #[test]
    fn a_change_keeps_the_other_values_when_the_device_has_them() {
        let m = webcam();
        let now = mode(1920, 1080, 30.0, Color::Uyvy);
        assert_eq!(
            apply(&m, now, Change::Size(1280, 720)),
            mode(1280, 720, 30.0, Color::Uyvy)
        );
    }

    #[test]
    fn a_change_moves_the_others_to_the_nearest_mode_that_exists() {
        let m = webcam();
        let now = mode(1920, 1080, 30.0, Color::Uyvy);
        assert_eq!(
            apply(&m, now, Change::Size(640, 480)),
            mode(640, 480, 120.0, Color::Nv12)
        );
        assert_eq!(
            apply(&m, now, Change::Rate(29.97)),
            mode(1920, 1080, 29.97, Color::Nv12)
        );
        assert_eq!(
            apply(
                &m,
                mode(1280, 720, 60.0, Color::Nv12),
                Change::Size(1920, 1080)
            ),
            mode(1920, 1080, 30.0, Color::Nv12)
        );
        // Every answer is a mode of the device.
        for at in sizes(&m) {
            let next = apply(&m, now, Change::Size(at.0, at.1));
            assert!(m.iter().any(|x| same_mode(x, &next)), "{next:?}");
        }
    }

    #[test]
    fn rates_and_shapes_read_well() {
        assert_eq!(rate_number(30.0), "30");
        assert_eq!(rate_number(29.970030), "29.97");
        assert_eq!(rate_number(59.940060), "59.94");
        assert_eq!(rate_number(23.976), "23.98");
        assert_eq!(aspect_label((1366, 768)), "16:9");
        assert_eq!(aspect_label((1552, 1552)), "1:1");
        assert_eq!(aspect_label((2048, 858)), "");
    }

    #[test]
    fn the_panel_starts_on_the_source_in_use_then_the_last_one() {
        let source = |id: &str, playable| Source {
            id: id.into(),
            kind: SourceKind::Camera,
            name: id.into(),
            formats: Formats::Modes(Vec::new()),
            audio: Vec::new(),
            last_mode: None,
            default_audio: None,
            missing_audio: None,
            busy: false,
            playable,
        };
        let mut s = Sources {
            list: vec![source("card", false), source("a", true), source("b", true)],
            ..Sources::default()
        };
        assert_eq!(s.start().unwrap().id, "a");
        s.last = Some("b".into());
        assert_eq!(s.start().unwrap().id, "b");
        s.last = Some("gone".into());
        assert_eq!(s.start().unwrap().id, "a");
    }
}
