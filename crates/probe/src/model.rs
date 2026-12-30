//! Typed view of one `ffprobe -show_format -show_streams -show_chapters -of json` result.

/// A frame rate or aspect ratio. `den` is never zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rational {
    pub num: u32,
    pub den: u32,
}

impl Rational {
    pub fn as_f64(self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }

    /// Equal as fractions, so 50/2 equals 25/1.
    pub fn same_value(self, other: Rational) -> bool {
        u64::from(self.num) * u64::from(other.den) == u64::from(other.num) * u64::from(self.den)
    }
}

/// Key and value pairs in the order the file lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags(pub Vec<(String, String)>);

impl Tags {
    /// Looks a key up ignoring ASCII case, because MKV upper-cases keys that MOV writes in lower case.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
    Data,
    Attachment,
    Other(String),
}

/// Mastering display colour volume. Chromaticities are CIE 1931 xy, luminance is in cd/m2 (nits).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasteringDisplay {
    pub red: (f64, f64),
    pub green: (f64, f64),
    pub blue: (f64, f64),
    pub white_point: (f64, f64),
    pub min_luminance_nits: f64,
    pub max_luminance_nits: f64,
}

/// MaxCLL and MaxFALL in cd/m2 (nits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentLightLevel {
    pub max_cll_nits: u32,
    pub max_fall_nits: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SideData {
    MasteringDisplay(MasteringDisplay),
    ContentLightLevel(ContentLightLevel),
    /// Side data this model does not type, kept by its ffprobe name.
    Other(String),
}

/// One entry of a stream's `side_data_list`: its ffprobe name and every field as text, in file
/// order. The typed values above are read from the same entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideDataEntry {
    pub name: String,
    pub fields: Vec<(String, String)>,
}

/// A timecode track and its first timecode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimecodeTrack {
    pub track_index: u32,
    pub timecode: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sample_aspect_ratio: Option<Rational>,
    pub display_aspect_ratio: Option<Rational>,
    /// `r_frame_rate`, the lowest rate that fits every timestamp.
    pub r_frame_rate: Option<Rational>,
    pub avg_frame_rate: Option<Rational>,
    /// The two header rates differ, so the file is probably variable frame rate.
    pub vfr_likely: bool,
    pub pix_fmt: Option<String>,
    pub field_order: Option<String>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub mastering_display: Option<MasteringDisplay>,
    pub content_light_level: Option<ContentLightLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInfo {
    pub sample_rate: Option<u32>,
    pub channels: u32,
    /// `None` when the file gives no layout, which ffprobe shows by leaving the field out.
    pub channel_layout: Option<String>,
    /// Number of the first channel of this track across all audio tracks, counted from 1.
    pub first_channel: u32,
}

impl AudioInfo {
    /// Global channel numbers of this track, counted from 1.
    pub fn channel_numbers(&self) -> std::ops::Range<u32> {
        self.first_channel..self.first_channel + self.channels
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrackDetail {
    Video(Box<VideoInfo>),
    Audio(AudioInfo),
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub index: u32,
    pub kind: TrackKind,
    pub codec_name: Option<String>,
    pub codec_long_name: Option<String>,
    pub codec_tag: Option<String>,
    pub profile: Option<String>,
    pub level: Option<i32>,
    /// `None` when the header has no value. Never zero as a stand-in.
    pub bit_rate: Option<u64>,
    /// Bit depth from the codec parameters (`bits_per_raw_sample` or, for audio, `bits_per_sample`).
    pub bit_depth: Option<u32>,
    pub duration_secs: Option<f64>,
    /// First presentation time, in the container's own times.
    pub start_time_secs: Option<f64>,
    pub nb_frames: Option<u64>,
    pub tags: Tags,
    /// Every flag of the stream's `disposition`, set or not, in file order.
    pub disposition: Vec<(String, bool)>,
    pub side_data: Vec<SideDataEntry>,
    /// Every plain field of the stream that ffprobe wrote (not tags, disposition or side data),
    /// as text, in file order.
    pub fields: Vec<(String, String)>,
    pub detail: TrackDetail,
}

impl Track {
    pub fn video(&self) -> Option<&VideoInfo> {
        match &self.detail {
            TrackDetail::Video(v) => Some(v),
            _ => None,
        }
    }

    pub fn audio(&self) -> Option<&AudioInfo> {
        match &self.detail {
            TrackDetail::Audio(a) => Some(a),
            _ => None,
        }
    }

    /// QuickTime and MXF timecode tracks show up as data tracks with the `tmcd` tag.
    pub fn is_timecode_track(&self) -> bool {
        self.kind == TrackKind::Data
            && (self.codec_tag.as_deref() == Some("tmcd") || self.tags.get("timecode").is_some())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub format_name: Option<String>,
    pub format_long_name: Option<String>,
    pub duration_secs: Option<f64>,
    pub start_time_secs: Option<f64>,
    pub size_bytes: Option<u64>,
    pub bit_rate: Option<u64>,
    pub tags: Tags,
    /// Every plain field of `format` as text, in file order.
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub id: Option<i64>,
    pub start_secs: Option<f64>,
    pub end_secs: Option<f64>,
    pub tags: Tags,
    /// Every plain field of the chapter as text, in file order.
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub container: Container,
    pub tracks: Vec<Track>,
    pub chapters: Vec<Chapter>,
    /// The text ffprobe wrote, for COPY AS JSON.
    pub raw_json: String,
}

impl MediaInfo {
    /// The video tracks without cover art and thumbnails.
    pub fn picture_tracks(&self) -> impl Iterator<Item = &Track> {
        self.video_tracks().filter(|t| {
            !t.disposition
                .iter()
                .any(|(k, on)| k == "attached_pic" && *on)
        })
    }

    pub fn video_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.kind == TrackKind::Video)
    }

    pub fn audio_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.kind == TrackKind::Audio)
    }

    /// The timecode tracks, in track order.
    pub fn timecode_tracks(&self) -> Vec<TimecodeTrack> {
        self.tracks
            .iter()
            .filter(|t| t.is_timecode_track())
            .map(|t| TimecodeTrack {
                track_index: t.index,
                timecode: t.tags.get("timecode").map(str::to_owned),
            })
            .collect()
    }

    /// Channels across all audio tracks.
    pub fn audio_channel_count(&self) -> u32 {
        self.audio_tracks()
            .filter_map(Track::audio)
            .map(|a| a.channels)
            .sum()
    }
}

impl Container {
    /// The name for the FILE tab and the top bar. ffprobe gives one format name for the whole
    /// ISO family (`mov,mp4,m4a,3gp,3g2,mj2`), so the major brand decides, then the extension.
    pub fn display_name(&self, extension: Option<&str>) -> Option<String> {
        let names = self.format_name.as_deref().unwrap_or("");
        if names.split(',').any(|n| n == "mov") {
            let brand = self
                .tags
                .get("major_brand")
                .map(|b| b.trim().to_ascii_lowercase());
            let by_brand = brand.as_deref().and_then(iso_brand_name);
            let ext = extension.map(str::to_ascii_lowercase);
            let by_ext = ext.as_deref().and_then(iso_extension_name);
            // A brand that is not in the table is no evidence, so the extension speaks.
            return Some(match by_brand.or(by_ext) {
                Some(name) => name.to_owned(),
                None => self
                    .format_long_name
                    .clone()
                    .unwrap_or_else(|| "MP4".to_owned()),
            });
        }
        self.format_long_name
            .clone()
            .or_else(|| self.format_name.as_ref().map(|n| n.to_uppercase()))
    }
}

fn iso_brand_name(brand: &str) -> Option<&'static str> {
    Some(match brand {
        "qt" => "QuickTime / MOV",
        "m4a" | "m4b" | "m4p" => "M4A",
        b if b.starts_with("3gp") => "3GP",
        b if b.starts_with("3g2") => "3GPP2",
        "mj2s" | "mjp2" => "MJ2",
        "isom" | "mp41" | "mp42" | "avc1" | "iso2" | "iso3" | "iso4" | "iso5" | "iso6" | "iso7"
        | "iso8" | "iso9" | "isoa" | "dash" | "mmp4" | "f4v" | "m4v" | "msnv" | "ndas" => "MP4",
        _ => return None,
    })
}

fn iso_extension_name(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mov" | "qt" => "QuickTime / MOV",
        "mp4" | "m4v" | "f4v" => "MP4",
        "m4a" | "m4b" => "M4A",
        "3gp" => "3GP",
        "3g2" => "3GPP2",
        "mj2" => "MJ2",
        _ => return None,
    })
}
