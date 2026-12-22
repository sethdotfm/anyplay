//! Caption tracks: the FORMAT table and the track list from the header probe or from mpv.

use serde_json::Value;

use crate::model::{MediaInfo, Track, TrackKind};

/// Every kind of caption track the player knows. A codec outside this table is NOT SUPPORTED.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptionFormat {
    Cea608,
    Cea708,
    Srt,
    MovText,
    Ass,
    WebVtt,
    Scc,
    DvdBitmap,
    PgsBitmap,
    DvbBitmap,
}

impl CaptionFormat {
    pub const ALL: [CaptionFormat; 10] = [
        CaptionFormat::Cea608,
        CaptionFormat::Cea708,
        CaptionFormat::Srt,
        CaptionFormat::MovText,
        CaptionFormat::Ass,
        CaptionFormat::WebVtt,
        CaptionFormat::Scc,
        CaptionFormat::DvdBitmap,
        CaptionFormat::PgsBitmap,
        CaptionFormat::DvbBitmap,
    ];

    /// The FORMAT value of the CAPTIONS section.
    pub fn label(self) -> &'static str {
        match self {
            CaptionFormat::Cea608 => "CEA-608",
            CaptionFormat::Cea708 => "CEA-708",
            CaptionFormat::Srt => "SRT",
            CaptionFormat::MovText => "MOV TEXT",
            CaptionFormat::Ass => "ASS",
            CaptionFormat::WebVtt => "WEBVTT",
            CaptionFormat::Scc => "SCC",
            CaptionFormat::DvdBitmap => "DVD BITMAP",
            CaptionFormat::PgsBitmap => "PGS BITMAP",
            CaptionFormat::DvbBitmap => "DVB BITMAP",
        }
    }

    /// The short name in the track heading (`SRT` in the heading of caption track 2).
    pub fn short(self) -> &'static str {
        match self {
            CaptionFormat::Cea608 => "CC",
            CaptionFormat::Cea708 => "708",
            CaptionFormat::Srt => "SRT",
            CaptionFormat::MovText => "MOV TEXT",
            CaptionFormat::Ass => "ASS",
            CaptionFormat::WebVtt => "VTT",
            CaptionFormat::Scc => "SCC",
            CaptionFormat::DvdBitmap => "DVD",
            CaptionFormat::PgsBitmap => "PGS",
            CaptionFormat::DvbBitmap => "DVB",
        }
    }

    /// Bitmap tracks are images: the style settings do not apply.
    pub fn is_bitmap(self) -> bool {
        matches!(
            self,
            CaptionFormat::DvdBitmap | CaptionFormat::PgsBitmap | CaptionFormat::DvbBitmap
        )
    }

    /// Embedded 608/708 keeps the positions of the stream unless POSITION overrides them.
    pub fn is_embedded(self) -> bool {
        matches!(self, CaptionFormat::Cea608 | CaptionFormat::Cea708)
    }

    /// From an FFmpeg or mpv codec name. ffprobe says `subrip`, mpv can say `srt`.
    pub fn from_codec(codec: &str) -> Option<CaptionFormat> {
        Some(match codec.to_ascii_lowercase().as_str() {
            "eia_608" | "cc_dec" => CaptionFormat::Cea608,
            "eia_708" | "cea_708" => CaptionFormat::Cea708,
            "subrip" | "srt" => CaptionFormat::Srt,
            "mov_text" => CaptionFormat::MovText,
            "ass" | "ssa" => CaptionFormat::Ass,
            "webvtt" | "vtt" => CaptionFormat::WebVtt,
            "scc" => CaptionFormat::Scc,
            "dvd_subtitle" | "dvdsub" => CaptionFormat::DvdBitmap,
            "hdmv_pgs_subtitle" | "pgssub" => CaptionFormat::PgsBitmap,
            "dvb_subtitle" | "dvbsub" => CaptionFormat::DvbBitmap,
            _ => return None,
        })
    }

    /// From a sidecar file extension. An SCC file decodes as 608, but its FORMAT is SCC.
    pub fn from_extension(ext: &str) -> Option<CaptionFormat> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "srt" => CaptionFormat::Srt,
            "vtt" => CaptionFormat::WebVtt,
            "ass" | "ssa" => CaptionFormat::Ass,
            "scc" => CaptionFormat::Scc,
            _ => return None,
        })
    }
}

/// The default and forced flags of a track's disposition.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Disposition {
    pub default: bool,
    pub forced: bool,
}

impl Track {
    /// DEFAULT and FORCED from the disposition. A flag the file does not list is off.
    pub fn flags(&self) -> Disposition {
        let flag = |name: &str| self.disposition.iter().any(|(k, on)| k == name && *on);
        Disposition {
            default: flag("default"),
            forced: flag("forced"),
        }
    }
}

/// One caption track, from the header probe or from mpv's track list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionTrack {
    /// The ffprobe stream index, or mpv's `sid`.
    pub id: u32,
    /// The stream index in the file, for the packet scan. `None` for a sidecar or a 608 track.
    pub stream: Option<u32>,
    /// `None` for a codec the player cannot decode: NOT SUPPORTED.
    pub format: Option<CaptionFormat>,
    pub codec: String,
    /// The language tag as the file wrote it.
    pub language: Option<String>,
    pub title: Option<String>,
    pub disposition: Disposition,
    /// CC1 to CC4 for 608, SERVICE 1 to 6 for 708.
    pub channel: Option<String>,
    /// The file name of a sidecar track.
    pub sidecar: Option<String>,
    /// The full path of a sidecar track, to read its cues.
    pub path: Option<String>,
}

/// A 608 channel or 708 service named in a title, such as `CC3` or `Service 2`.
fn channel_in(title: Option<&str>, format: Option<CaptionFormat>) -> Option<String> {
    let t = title.unwrap_or("").to_ascii_uppercase();
    match format {
        Some(CaptionFormat::Cea608) => Some(
            ["CC1", "CC2", "CC3", "CC4"]
                .into_iter()
                .find(|c| t.contains(c))
                .unwrap_or("CC1")
                .to_owned(),
        ),
        Some(CaptionFormat::Cea708) => Some(
            (1..=6)
                .find(|n| t.contains(&format!("SERVICE {n}")))
                .map_or("SERVICE 1".to_owned(), |n| format!("SERVICE {n}")),
        ),
        _ => None,
    }
}

/// The subtitle tracks of the header probe. Embedded 608/708 is not here: the header cannot see
/// it, and it shows once mpv reports the track.
pub fn caption_tracks(info: &MediaInfo) -> Vec<CaptionTrack> {
    info.tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Subtitle)
        .map(|t| {
            let codec = t.codec_name.clone().unwrap_or_default();
            let format = CaptionFormat::from_codec(&codec);
            let title = t.tags.get("title").map(str::to_owned);
            CaptionTrack {
                id: t.index,
                stream: Some(t.index),
                format,
                channel: channel_in(title.as_deref(), format),
                codec,
                language: t.tags.get("language").map(str::to_owned),
                title,
                disposition: t.flags(),
                sidecar: None,
                path: None,
            }
        })
        .collect()
}

/// The `sub` entries of mpv's `track-list` property, as JSON text. Anything else gives none.
pub fn caption_tracks_from_mpv(json: &str) -> Vec<CaptionTrack> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|t| t.get("type").and_then(Value::as_str) == Some("sub"))
        .filter_map(|t| {
            let text = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
            let flag = |k: &str| t.get(k).and_then(Value::as_bool).unwrap_or(false);
            let id = u32::try_from(t.get("id")?.as_u64()?).ok()?;
            let codec = text("codec").unwrap_or_default();
            let path = flag("external")
                .then(|| text("external-filename"))
                .flatten();
            let sidecar = path
                .as_deref()
                .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p).to_owned());
            let by_ext = sidecar
                .as_deref()
                .and_then(|n| n.rsplit_once('.'))
                .and_then(|(_, e)| CaptionFormat::from_extension(e));
            let format = by_ext.or_else(|| CaptionFormat::from_codec(&codec));
            let title = text("title");
            let stream = t
                .get("ff-index")
                .and_then(Value::as_u64)
                .and_then(|i| u32::try_from(i).ok())
                .filter(|_| !flag("external") && codec != "eia_608");
            Some(CaptionTrack {
                id,
                stream,
                format,
                channel: channel_in(title.as_deref(), format),
                codec,
                language: text("lang"),
                title,
                disposition: Disposition {
                    default: flag("default"),
                    forced: flag("forced"),
                },
                sidecar,
                path,
            })
        })
        .collect()
}
