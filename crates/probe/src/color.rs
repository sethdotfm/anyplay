//! Colour tags, pixel formats and the file-versus-player merge behind the COLOR tab.

use crate::model::{ContentLightLevel, MasteringDisplay, VideoInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorField {
    Primaries,
    Transfer,
    Matrix,
    Range,
}

impl ColorField {
    pub const ALL: [ColorField; 4] = [
        ColorField::Primaries,
        ColorField::Transfer,
        ColorField::Matrix,
        ColorField::Range,
    ];

    /// The values that an operator can put over the tag, in mpv's spelling and in menu order.
    /// BT.601 primaries and the SDR curves other than BT.709 are left out: mpv does not convert
    /// them when the display has no profile, so the picture would stay the same.
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            ColorField::Primaries => &["bt.709", "bt.2020", "display-p3", "dci-p3"],
            ColorField::Transfer => &["bt.1886", "pq", "hlg"],
            ColorField::Matrix => &["bt.709", "bt.601", "bt.2020-ncl", "ycgco"],
            ColorField::Range => &["limited", "full"],
        }
    }
}

/// The values that the operator put over the tags for this source, in mpv's spelling. `None` is
/// AUTO: the tag of the file, or the value that the player assumes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ColorOverrides {
    pub primaries: Option<&'static str>,
    pub transfer: Option<&'static str>,
    pub matrix: Option<&'static str>,
    pub range: Option<&'static str>,
}

impl ColorOverrides {
    pub fn get(&self, field: ColorField) -> Option<&'static str> {
        match field {
            ColorField::Primaries => self.primaries,
            ColorField::Transfer => self.transfer,
            ColorField::Matrix => self.matrix,
            ColorField::Range => self.range,
        }
    }

    pub fn set(&mut self, field: ColorField, value: Option<&'static str>) {
        *match field {
            ColorField::Primaries => &mut self.primaries,
            ColorField::Transfer => &mut self.transfer,
            ColorField::Matrix => &mut self.matrix,
            ColorField::Range => &mut self.range,
        } = value;
    }

    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    /// What can apply to a picture with `matrix`. An RGB picture has no matrix and no limited
    /// range: mpv holds both at RGB and FULL.
    pub fn for_picture(mut self, matrix: Option<&str>) -> Self {
        if matrix.is_some_and(is_rgb_matrix) {
            self.matrix = None;
            self.range = None;
        }
        self
    }
}

/// The picture has RGB samples and no matrix. Takes ffprobe's name or mpv's.
pub fn is_rgb_matrix(raw: &str) -> bool {
    matches!(key(raw).as_str(), "gbr" | "rgb")
}

/// A tag as the file states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagValue {
    /// Absent, `unknown` or `unspecified`.
    NotSet,
    Set {
        raw: String,
        name: String,
    },
}

impl TagValue {
    pub fn is_set(&self) -> bool {
        matches!(self, TagValue::Set { .. })
    }
}

/// Lower case letters and digits only, so ffprobe's `bt709` and mpv's `bt.709` meet.
fn key(raw: &str) -> String {
    raw.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_unset(raw: &str) -> bool {
    matches!(key(raw).as_str(), "" | "unknown" | "unspecified" | "auto")
}

/// Display name of a tag value. A value that is not in the table shows as its own upper-case text.
pub fn color_name(field: ColorField, raw: &str) -> String {
    let k = key(raw);
    let name = match (field, k.as_str()) {
        (ColorField::Primaries, "bt709") => "BT.709",
        (ColorField::Primaries, "smpte170m" | "bt601525") => "SMPTE 170M",
        (ColorField::Primaries, "bt470bg" | "bt601625") => "BT.470 BG",
        (ColorField::Primaries, "bt470m") => "BT.470 M",
        (ColorField::Primaries, "smpte240m") => "SMPTE 240M",
        (ColorField::Primaries, "bt2020") => "BT.2020",
        (ColorField::Primaries, "smpte428" | "xyz") => "SMPTE 428",
        (ColorField::Primaries, "smpte431" | "dcip3") => "DCI-P3",
        (ColorField::Primaries, "smpte432" | "displayp3") => "DISPLAY P3",
        (ColorField::Primaries, "film") => "FILM",

        // mpv names the transfer of BT.709 content "bt.1886", so the two must not look different.
        (ColorField::Transfer, "bt709" | "bt1886") => "BT.709",
        (ColorField::Transfer, "smpte170m") => "SMPTE 170M",
        (ColorField::Transfer, "smpte240m") => "SMPTE 240M",
        (ColorField::Transfer, "bt202010" | "bt202012") => "BT.2020",
        (ColorField::Transfer, "smpte2084" | "pq") => "PQ (SMPTE ST 2084)",
        (ColorField::Transfer, "aribstdb67" | "hlg") => "HLG (ARIB STD-B67)",
        (ColorField::Transfer, "iec6196621" | "srgb") => "SRGB",
        (ColorField::Transfer, "linear") => "LINEAR",
        (ColorField::Transfer, "gamma22" | "bt470m") => "GAMMA 2.2",
        (ColorField::Transfer, "gamma28" | "bt470bg") => "GAMMA 2.8",
        (ColorField::Transfer, "smpte428") => "SMPTE 428",

        (ColorField::Matrix, "bt709") => "BT.709",
        (ColorField::Matrix, "smpte170m" | "bt470bg" | "bt601") => "BT.601",
        (ColorField::Matrix, "smpte240m") => "SMPTE 240M",
        (ColorField::Matrix, "bt2020nc" | "bt2020ncl") => "BT.2020 NC",
        (ColorField::Matrix, "bt2020c" | "bt2020cl") => "BT.2020 C",
        (ColorField::Matrix, "gbr" | "rgb") => "RGB",
        (ColorField::Matrix, "fcc") => "FCC",
        (ColorField::Matrix, "ycgco") => "YCGCO",

        (ColorField::Range, "tv" | "limited" | "mpeg") => "LIMITED",
        (ColorField::Range, "pc" | "full" | "jpeg") => "FULL",
        _ => return raw.trim().to_ascii_uppercase(),
    };
    name.to_owned()
}

pub fn tag_value(field: ColorField, raw: Option<&str>) -> TagValue {
    match raw {
        Some(r) if !is_unset(r) => TagValue::Set {
            raw: r.to_owned(),
            name: color_name(field, r),
        },
        _ => TagValue::NotSet,
    }
}

/// One row of the COLOR tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorRow {
    pub field: ColorField,
    pub file: TagValue,
    /// What the player used, as a display name. `None` before the player reports.
    pub player: Option<String>,
    /// The file does not set the value and the player chose one. Not with an override.
    pub assumed: bool,
    /// The operator's value, as a display name.
    pub overridden: Option<String>,
}

impl ColorRow {
    /// What the picture has now: the operator's value, else the player's, else the tag.
    pub fn in_use(&self) -> Option<&str> {
        self.overridden
            .as_deref()
            .or(self.player.as_deref())
            .or(match &self.file {
                TagValue::Set { name, .. } => Some(name),
                TagValue::NotSet => None,
            })
    }
}

/// `player_raw` is the value mpv reports. It may use mpv's names or ffprobe's.
pub fn merge_row(field: ColorField, file_raw: Option<&str>, player_raw: Option<&str>) -> ColorRow {
    let file = tag_value(field, file_raw);
    let player = match tag_value(field, player_raw) {
        TagValue::Set { name, .. } => Some(name),
        TagValue::NotSet => None,
    };
    let assumed = !file.is_set() && player.is_some();
    ColorRow {
        field,
        file,
        player,
        assumed,
        overridden: None,
    }
}

/// PQ and HLG are shown tone-mapped to SDR.
pub fn is_hdr_transfer(raw: &str) -> bool {
    matches!(key(raw).as_str(), "smpte2084" | "pq" | "aribstdb67" | "hlg")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subsampling {
    Yuv410,
    Yuv411,
    Yuv420,
    Yuv422,
    Yuv440,
    Yuv444,
    /// Red, green and blue (or planar GBR) at full resolution.
    Rgb,
    Gray,
}

impl Subsampling {
    pub fn label(self) -> &'static str {
        match self {
            Subsampling::Yuv410 => "4:1:0",
            Subsampling::Yuv411 => "4:1:1",
            Subsampling::Yuv420 => "4:2:0",
            Subsampling::Yuv422 => "4:2:2",
            Subsampling::Yuv440 => "4:4:0",
            Subsampling::Yuv444 => "4:4:4",
            Subsampling::Rgb => "RGB",
            Subsampling::Gray => "GRAY",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelFormat {
    /// Bits for each component.
    pub bit_depth: u8,
    pub subsampling: Subsampling,
}

/// Depth and subsampling from an ffmpeg pixel format name. `None` for a name this table lacks.
pub fn pix_fmt_info(name: &str) -> Option<PixelFormat> {
    let n = name.trim().to_ascii_lowercase();
    let n = n
        .strip_suffix("le")
        .or_else(|| n.strip_suffix("be"))
        .unwrap_or(&n);
    let fixed = |bit_depth, subsampling| {
        Some(PixelFormat {
            bit_depth,
            subsampling,
        })
    };

    match n {
        "nv12" | "nv21" => return fixed(8, Subsampling::Yuv420),
        "nv16" => return fixed(8, Subsampling::Yuv422),
        "nv24" | "nv42" => return fixed(8, Subsampling::Yuv444),
        "nv20" => return fixed(10, Subsampling::Yuv422),
        "p010" => return fixed(10, Subsampling::Yuv420),
        "p012" => return fixed(12, Subsampling::Yuv420),
        "p016" => return fixed(16, Subsampling::Yuv420),
        "p210" => return fixed(10, Subsampling::Yuv422),
        "p212" => return fixed(12, Subsampling::Yuv422),
        "p216" => return fixed(16, Subsampling::Yuv422),
        "p410" => return fixed(10, Subsampling::Yuv444),
        "p412" => return fixed(12, Subsampling::Yuv444),
        "p416" => return fixed(16, Subsampling::Yuv444),
        "uyvy422" | "yuyv422" | "yvyu422" => return fixed(8, Subsampling::Yuv422),
        "uyyvyy411" => return fixed(8, Subsampling::Yuv411),
        "y210" => return fixed(10, Subsampling::Yuv422),
        "y212" => return fixed(12, Subsampling::Yuv422),
        "v210" => return fixed(10, Subsampling::Yuv422),
        "xv30" => return fixed(10, Subsampling::Yuv444),
        "rgb24" | "bgr24" | "argb" | "abgr" | "rgba" | "bgra" | "0rgb" | "rgb0" | "0bgr"
        | "bgr0" => return fixed(8, Subsampling::Rgb),
        "rgb48" | "bgr48" | "rgba64" | "bgra64" => return fixed(16, Subsampling::Rgb),
        "x2rgb10" | "x2bgr10" => return fixed(10, Subsampling::Rgb),
        "ya8" => return fixed(8, Subsampling::Gray),
        "ya16" => return fixed(16, Subsampling::Gray),
        _ => {}
    }

    if let Some(rest) = n.strip_prefix("gray") {
        return fixed(depth_digits(rest)?, Subsampling::Gray);
    }
    // gbrp, gbrp10, gbrap12, gbrpf32 (float is not an integer depth, so it stays unknown).
    if let Some(rest) = n.strip_prefix("gbr") {
        let rest = rest.strip_prefix("ap").or_else(|| rest.strip_prefix('p'))?;
        return fixed(depth_digits(rest)?, Subsampling::Rgb);
    }
    // yuv420p, yuvj420p, yuva444p12, yuv422p10
    let rest = n.strip_prefix("yuv")?;
    let rest = rest
        .strip_prefix('j')
        .or_else(|| rest.strip_prefix('a'))
        .unwrap_or(rest);
    let (chroma, rest) = rest.split_at_checked(3)?;
    let subsampling = match chroma {
        "410" => Subsampling::Yuv410,
        "411" => Subsampling::Yuv411,
        "420" => Subsampling::Yuv420,
        "422" => Subsampling::Yuv422,
        "440" => Subsampling::Yuv440,
        "444" => Subsampling::Yuv444,
        _ => return None,
    };
    let rest = rest.strip_prefix('p')?;
    fixed(depth_digits(rest)?, subsampling)
}

/// An empty string means the default of 8 bits.
fn depth_digits(rest: &str) -> Option<u8> {
    if rest.is_empty() {
        return Some(8);
    }
    rest.parse().ok().filter(|d| (8..=16).contains(d))
}

/// The values mpv reports after the first frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerColor {
    pub primaries: Option<String>,
    pub transfer: Option<String>,
    pub matrix: Option<String>,
    pub range: Option<String>,
}

/// Everything the COLOR tab shows from the header probe, merged with the player's values.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorReport {
    pub primaries: ColorRow,
    pub transfer: ColorRow,
    pub matrix: ColorRow,
    pub range: ColorRow,
    pub pix_fmt: Option<String>,
    pub bit_depth: Option<u8>,
    pub subsampling: Option<Subsampling>,
    pub mastering_display: Option<MasteringDisplay>,
    pub content_light_level: Option<ContentLightLevel>,
    /// The transfer in use is PQ or HLG. The override wins, then the file's tag, then the
    /// player's value.
    pub tone_mapped: bool,
}

impl ColorReport {
    pub fn rows(&self) -> [&ColorRow; 4] {
        [&self.primaries, &self.transfer, &self.matrix, &self.range]
    }

    /// Any of the four tags is assumed.
    pub fn any_assumed(&self) -> bool {
        self.rows().iter().any(|r| r.assumed)
    }

    pub fn any_overridden(&self) -> bool {
        self.rows().iter().any(|r| r.overridden.is_some())
    }
}

pub fn color_report(video: &VideoInfo, player: &PlayerColor) -> ColorReport {
    color_report_with(video, player, &ColorOverrides::default())
}

/// `player` has the values before the overrides, so the report can always say what AUTO gives.
pub fn color_report_with(
    video: &VideoInfo,
    player: &PlayerColor,
    overrides: &ColorOverrides,
) -> ColorReport {
    let overrides =
        overrides.for_picture(player.matrix.as_deref().or(video.color_space.as_deref()));
    let row = |field, file: &Option<String>, player: &Option<String>| {
        let mut r = merge_row(field, file.as_deref(), player.as_deref());
        r.overridden = overrides.get(field).map(|v| color_name(field, v));
        r.assumed &= r.overridden.is_none();
        r
    };
    let transfer = row(
        ColorField::Transfer,
        &video.color_transfer,
        &player.transfer,
    );
    let transfer_in_use = overrides
        .transfer
        .or(match (&transfer.file, &player.transfer) {
            (TagValue::Set { raw, .. }, _) => Some(raw.as_str()),
            (TagValue::NotSet, p) => p.as_deref(),
        });
    let tone_mapped = transfer_in_use.is_some_and(is_hdr_transfer);
    let info = video.pix_fmt.as_deref().and_then(pix_fmt_info);

    ColorReport {
        primaries: row(
            ColorField::Primaries,
            &video.color_primaries,
            &player.primaries,
        ),
        transfer,
        matrix: row(ColorField::Matrix, &video.color_space, &player.matrix),
        range: row(ColorField::Range, &video.color_range, &player.range),
        pix_fmt: video.pix_fmt.clone(),
        bit_depth: info.map(|i| i.bit_depth),
        subsampling: info.map(|i| i.subsampling),
        mastering_display: video.mastering_display,
        content_light_level: video.content_light_level,
        tone_mapped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_ffprobe;

    fn name(field: ColorField, raw: &str) -> String {
        color_name(field, raw)
    }

    #[test]
    fn color_names() {
        use ColorField::*;
        let table = [
            (Primaries, "bt709", "BT.709"),
            (Primaries, "smpte170m", "SMPTE 170M"),
            (Primaries, "bt470bg", "BT.470 BG"),
            (Primaries, "bt2020", "BT.2020"),
            (Transfer, "bt709", "BT.709"),
            (Transfer, "smpte170m", "SMPTE 170M"),
            (Transfer, "smpte2084", "PQ (SMPTE ST 2084)"),
            (Transfer, "arib-std-b67", "HLG (ARIB STD-B67)"),
            (Matrix, "bt709", "BT.709"),
            (Matrix, "smpte170m", "BT.601"),
            (Matrix, "bt470bg", "BT.601"),
            (Matrix, "bt2020nc", "BT.2020 NC"),
            (Range, "tv", "LIMITED"),
            (Range, "pc", "FULL"),
            (Primaries, "bt470m", "BT.470 M"),
            (Primaries, "smpte240m", "SMPTE 240M"),
            (Primaries, "smpte428", "SMPTE 428"),
            (Primaries, "smpte431", "DCI-P3"),
            (Primaries, "smpte432", "DISPLAY P3"),
            (Primaries, "film", "FILM"),
            (Transfer, "bt470m", "GAMMA 2.2"),
            (Transfer, "bt470bg", "GAMMA 2.8"),
            (Transfer, "smpte240m", "SMPTE 240M"),
            (Transfer, "linear", "LINEAR"),
            (Transfer, "iec61966-2-1", "SRGB"),
            (Transfer, "bt2020-10", "BT.2020"),
            (Transfer, "bt2020-12", "BT.2020"),
            (Transfer, "smpte428", "SMPTE 428"),
            (Matrix, "gbr", "RGB"),
            (Matrix, "fcc", "FCC"),
            (Matrix, "smpte240m", "SMPTE 240M"),
            (Matrix, "ycgco", "YCGCO"),
            (Matrix, "bt2020c", "BT.2020 C"),
        ];
        for (field, raw, expect) in table {
            assert_eq!(name(field, raw), expect, "{field:?} {raw}");
            assert_eq!(
                tag_value(field, Some(raw)),
                TagValue::Set {
                    raw: raw.into(),
                    name: expect.into()
                }
            );
        }
        // mpv spells the same values differently.
        assert_eq!(name(Transfer, "pq"), "PQ (SMPTE ST 2084)");
        assert_eq!(name(Transfer, "hlg"), "HLG (ARIB STD-B67)");
        assert_eq!(name(Primaries, "bt.709"), "BT.709");
        assert_eq!(name(Matrix, "bt.2020-ncl"), "BT.2020 NC");
        assert_eq!(name(Range, "limited"), "LIMITED");
        assert_eq!(name(Range, "full"), "FULL");
        assert_eq!(name(Primaries, "bt.601-525"), "SMPTE 170M");
        assert_eq!(name(Primaries, "bt.601-625"), "BT.470 BG");
        assert_eq!(name(Primaries, "display-p3"), "DISPLAY P3");
        assert_eq!(name(Transfer, "gamma2.2"), "GAMMA 2.2");
        assert_eq!(name(Transfer, "gamma2.8"), "GAMMA 2.8");
        assert_eq!(name(Transfer, "srgb"), "SRGB");
        assert_eq!(name(Matrix, "bt.601"), "BT.601");
        assert_eq!(name(Matrix, "rgb"), "RGB");
        assert_eq!(name(Matrix, "bt.2020-cl"), "BT.2020 C");
        // A value outside the table shows as itself.
        assert_eq!(name(Primaries, "weird-thing"), "WEIRD-THING");
    }

    #[test]
    fn mpv_bt1886_is_the_bt709_transfer() {
        use ColorField::*;
        assert_eq!(name(Transfer, "bt.1886"), "BT.709");
        // A bt709-tagged file with mpv's "bt.1886" shows the same name in both columns.
        let r = merge_row(Transfer, Some("bt709"), Some("bt.1886"));
        assert_eq!(r.player.as_deref(), Some("BT.709"));
        assert!(matches!(&r.file, TagValue::Set { name, .. } if name == "BT.709"));
        assert!(!r.assumed);
        // Untagged file: the player's value is assumed, under the same name.
        let r = merge_row(Transfer, None, Some("bt.1886"));
        assert!(r.assumed);
        assert_eq!(r.player.as_deref(), Some("BT.709"));
        // Other fields are unchanged.
        assert_eq!(name(Primaries, "bt.1886"), "BT.1886");
    }

    #[test]
    fn color_unspecified_is_not_set() {
        for field in [
            ColorField::Primaries,
            ColorField::Transfer,
            ColorField::Matrix,
            ColorField::Range,
        ] {
            for raw in [
                None,
                Some("unknown"),
                Some("unspecified"),
                Some("Unspecified"),
                Some(""),
                Some(" "),
            ] {
                assert_eq!(tag_value(field, raw), TagValue::NotSet, "{field:?} {raw:?}");
            }
        }
    }

    #[test]
    fn color_assumed_when_not_set() {
        use ColorField::*;
        let r = merge_row(Matrix, Some("unknown"), Some("bt709"));
        assert_eq!(r.file, TagValue::NotSet);
        assert_eq!(r.player.as_deref(), Some("BT.709"));
        assert!(r.assumed);
        assert!(merge_row(Matrix, None, Some("bt.709")).assumed);

        // A set file value is never assumed, even if the player uses another one.
        let r = merge_row(Matrix, Some("bt470bg"), Some("bt709"));
        assert!(r.file.is_set());
        assert_eq!(r.player.as_deref(), Some("BT.709"));
        assert!(!r.assumed);

        // Nothing to assume yet before the player reports.
        let r = merge_row(Range, None, None);
        assert!(!r.assumed);
        assert_eq!(r.player, None);
        assert!(!merge_row(Range, None, Some("auto")).assumed);
    }

    #[test]
    fn pix_fmt_depth_and_subsampling() {
        use Subsampling::*;
        let table = [
            ("yuv420p", 8, Yuv420),
            ("yuv422p10le", 10, Yuv422),
            ("yuv444p12le", 12, Yuv444),
            ("nv12", 8, Yuv420),
            ("p010le", 10, Yuv420),
            ("uyvy422", 8, Yuv422),
            ("gbrp10le", 10, Rgb),
            ("yuvj420p", 8, Yuv420),
            ("yuva444p10le", 10, Yuv444),
            ("yuv420p10be", 10, Yuv420),
            ("gbrp", 8, Rgb),
            ("gbrap12le", 12, Rgb),
            ("rgb24", 8, Rgb),
            ("rgb48le", 16, Rgb),
            ("gray", 8, Gray),
            ("gray12le", 12, Gray),
            ("yuv411p", 8, Yuv411),
            ("v210", 10, Yuv422),
            ("nv21", 8, Yuv420),
            ("nv16", 8, Yuv422),
            ("nv20le", 10, Yuv422),
            ("nv24", 8, Yuv444),
            ("p012le", 12, Yuv420),
            ("p016le", 16, Yuv420),
            ("p210le", 10, Yuv422),
            ("p212le", 12, Yuv422),
            ("p216le", 16, Yuv422),
            ("p410le", 10, Yuv444),
            ("p412le", 12, Yuv444),
            ("p416le", 16, Yuv444),
            ("y210le", 10, Yuv422),
            ("y212le", 12, Yuv422),
            ("xv30le", 10, Yuv444),
            ("yuyv422", 8, Yuv422),
            ("uyyvyy411", 8, Yuv411),
            ("yuv410p", 8, Yuv410),
            ("yuv440p", 8, Yuv440),
            ("bgra", 8, Rgb),
            ("rgba64le", 16, Rgb),
            ("x2rgb10le", 10, Rgb),
            ("ya8", 8, Gray),
            ("ya16le", 16, Gray),
        ];
        for (fmt, depth, sub) in table {
            let info = pix_fmt_info(fmt).unwrap_or_else(|| panic!("{fmt}"));
            assert_eq!((info.bit_depth, info.subsampling), (depth, sub), "{fmt}");
        }
        let labels = [
            (Yuv410, "4:1:0"),
            (Yuv411, "4:1:1"),
            (Yuv420, "4:2:0"),
            (Yuv422, "4:2:2"),
            (Yuv440, "4:4:0"),
            (Yuv444, "4:4:4"),
            (Rgb, "RGB"),
            (Gray, "GRAY"),
        ];
        for (sub, label) in labels {
            assert_eq!(sub.label(), label);
        }
        for bad in [
            "",
            "yuv",
            "yuv420",
            "yuv999p",
            "yuv420p99",
            "gbrpf32le",
            "nonsense",
            "pal8",
        ] {
            assert_eq!(pix_fmt_info(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn each_color_row_shows_its_own_tag() {
        // Eight different values, so a row that reads another field cannot pass.
        let json = r#"{"streams":[{"index":0,"codec_type":"video",
            "color_primaries":"smpte432","color_transfer":"smpte2084",
            "color_space":"bt2020nc","color_range":"tv"}],"format":{}}"#;
        let info = parse_ffprobe(json).unwrap();
        let video = info.video_tracks().next().unwrap().video().unwrap();
        let player = PlayerColor {
            primaries: Some("bt.601-525".into()),
            transfer: Some("hlg".into()),
            matrix: Some("bt.709".into()),
            range: Some("full".into()),
        };
        let r = color_report(video, &player);
        let rows: Vec<_> = r
            .rows()
            .iter()
            .map(|row| {
                let TagValue::Set { name, .. } = &row.file else {
                    panic!("{row:?}")
                };
                (row.field, name.clone(), row.player.clone().unwrap())
            })
            .collect();
        let want = [
            (ColorField::Primaries, "DISPLAY P3", "SMPTE 170M"),
            (
                ColorField::Transfer,
                "PQ (SMPTE ST 2084)",
                "HLG (ARIB STD-B67)",
            ),
            (ColorField::Matrix, "BT.2020 NC", "BT.709"),
            (ColorField::Range, "LIMITED", "FULL"),
        ]
        .map(|(f, a, b)| (f, a.to_owned(), b.to_owned()));
        assert_eq!(rows, want);
    }

    #[test]
    fn hdr_detected() {
        for raw in ["smpte2084", "arib-std-b67", "pq", "hlg"] {
            assert!(is_hdr_transfer(raw), "{raw}");
        }
        for raw in ["bt709", "smpte170m", "unknown", "iec61966-2-1", ""] {
            assert!(!is_hdr_transfer(raw), "{raw}");
        }

        let fx = |name: &str| {
            let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
            let info = parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap();
            info.video_tracks().next().unwrap().video().unwrap().clone()
        };
        let hdr = color_report(&fx("hdr_hevc"), &PlayerColor::default());
        assert!(hdr.tone_mapped);
        assert!(!hdr.any_assumed());
        assert_eq!(
            hdr.transfer.file,
            TagValue::Set {
                raw: "smpte2084".into(),
                name: "PQ (SMPTE ST 2084)".into()
            }
        );
        assert_eq!(
            hdr.matrix.file,
            TagValue::Set {
                raw: "bt2020nc".into(),
                name: "BT.2020 NC".into()
            }
        );
        assert_eq!(
            (hdr.bit_depth, hdr.subsampling),
            (Some(10), Some(Subsampling::Yuv420))
        );
        assert!(hdr.mastering_display.is_some() && hdr.content_light_level.is_some());

        // No tags in the file: the player's PQ still marks the picture as tone-mapped, and every row is assumed.
        let plain = fx("mkv_basic");
        let player = PlayerColor {
            primaries: Some("bt.709".into()),
            transfer: Some("pq".into()),
            matrix: Some("bt.709".into()),
            range: Some("limited".into()),
        };
        let r = color_report(&plain, &player);
        assert!(r.tone_mapped);
        // The MKV fixture tags only the range.
        assert!(
            [&r.primaries, &r.transfer, &r.matrix]
                .iter()
                .all(|row| row.assumed)
        );
        assert!(r.range.file.is_set() && !r.range.assumed);
        let sdr = color_report(
            &plain,
            &PlayerColor {
                transfer: Some("bt.1886".into()),
                ..player
            },
        );
        assert!(!sdr.tone_mapped);
        assert!(!color_report(&plain, &PlayerColor::default()).any_assumed());
        // The file's tag wins over the player's value.
        let tagged = color_report(
            &fx("hdr_hevc"),
            &PlayerColor {
                transfer: Some("bt709".into()),
                ..Default::default()
            },
        );
        assert!(tagged.tone_mapped);
    }

    #[test]
    fn an_override_is_the_value_in_use_and_never_the_file_tag() {
        let video = VideoInfo {
            color_transfer: Some("bt709".into()),
            color_primaries: Some("bt709".into()),
            ..Default::default()
        };
        let player = PlayerColor {
            primaries: Some("bt.709".into()),
            transfer: Some("bt.1886".into()),
            matrix: Some("bt.709".into()),
            range: Some("limited".into()),
        };
        let mut o = ColorOverrides::default();
        assert!(!o.any());
        o.set(ColorField::Transfer, Some("pq"));
        o.set(ColorField::Matrix, Some("bt.601"));
        assert!(o.any());
        let r = color_report_with(&video, &player, &o);
        assert!(r.any_overridden() && r.tone_mapped);
        assert!(matches!(&r.transfer.file, TagValue::Set { name, .. } if name == "BT.709"));
        assert_eq!(r.transfer.in_use(), Some("PQ (SMPTE ST 2084)"));
        assert_eq!(r.matrix.file, TagValue::NotSet);
        assert_eq!(r.matrix.in_use(), Some("BT.601"));
        // The operator chose it, so nothing is assumed there. The range still is.
        assert!(!r.matrix.assumed && r.range.assumed);
        assert_eq!(r.primaries.in_use(), Some("BT.709"));
        // The other way: SDR over an HDR tag is not tone-mapped.
        let hdr = VideoInfo {
            color_transfer: Some("smpte2084".into()),
            ..video
        };
        o.set(ColorField::Transfer, Some("bt.1886"));
        assert!(!color_report_with(&hdr, &player, &o).tone_mapped);
        assert!(color_report(&hdr, &player).tone_mapped);
    }

    #[test]
    fn an_rgb_picture_takes_no_matrix_and_no_range() {
        let o = ColorOverrides {
            primaries: Some("bt.2020"),
            transfer: Some("pq"),
            matrix: Some("bt.601"),
            range: Some("limited"),
        };
        for rgb in ["gbr", "rgb"] {
            let got = o.for_picture(Some(rgb));
            assert_eq!((got.matrix, got.range), (None, None));
            assert_eq!((got.primaries, got.transfer), (o.primaries, o.transfer));
        }
        assert_eq!(o.for_picture(Some("bt.709")), o);
        assert_eq!(o.for_picture(None), o);
    }

    #[test]
    fn each_choice_has_its_own_name() {
        for field in ColorField::ALL {
            let names: Vec<_> = field
                .choices()
                .iter()
                .map(|c| color_name(field, c))
                .collect();
            let unique: std::collections::BTreeSet<_> = names.iter().collect();
            assert_eq!(unique.len(), names.len(), "{names:?}");
            // A name from the table, not mpv's own word in capitals.
            assert!(names.iter().all(|n| !n.contains("NCL")), "{names:?}");
        }
    }
}
