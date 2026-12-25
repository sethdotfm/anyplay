//! The colour tags that a file states two times: in the container and in the bitstream of the
//! codec. The header probe gives one value for each field, so a second small read of the first
//! picture keeps the two apart. It decodes one packet and nothing more.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use anyplay_jobs::{CancelToken, JobSpec, run_job};
use serde_json::Value;

use crate::{ColorField, MediaInfo, ParseError, ProbeError, TagValue, tag_value};

/// The four tags of one place, in ffprobe's spelling. `None` when that place has no tag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTags {
    pub primaries: Option<String>,
    pub transfer: Option<String>,
    pub matrix: Option<String>,
    pub range: Option<String>,
}

impl ColorTags {
    pub fn get(&self, field: ColorField) -> Option<&str> {
        match field {
            ColorField::Primaries => self.primaries.as_deref(),
            ColorField::Transfer => self.transfer.as_deref(),
            ColorField::Matrix => self.matrix.as_deref(),
            ColorField::Range => self.range.as_deref(),
        }
    }
}

/// Two tags of one field that disagree, as display names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagConflict {
    pub container: String,
    pub bitstream: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagSources {
    pub codec: Option<String>,
    pub container: ColorTags,
    /// Of the first picture. The decoder fills a field that the bitstream leaves out from the
    /// container, so such a field is equal in both and is no conflict.
    pub bitstream: ColorTags,
}

/// The fields that the decoder of `codec` reads from the bitstream. The rest it sets by
/// convention (ProRes is always limited), and a convention is not a tag.
fn bitstream_fields(codec: &str) -> &'static [ColorField] {
    use ColorField::*;
    match codec {
        "h264" | "hevc" | "av1" | "mpeg4" => &[Primaries, Transfer, Matrix, Range],
        "prores" | "mpeg2video" | "vc1" => &[Primaries, Transfer, Matrix],
        "vp9" => &[Matrix, Range],
        "dnxhd" => &[Matrix],
        _ => &[],
    }
}

/// Containers of FFmpeg's demuxers that can hold colour tags of their own.
const TAGGED_CONTAINERS: [&str; 4] = ["mov", "mp4", "matroska", "mxf"];

/// The file can hold two sets of tags, so the second read can find a conflict.
pub fn has_two_tag_places(info: &MediaInfo) -> bool {
    let container = info
        .container
        .format_name
        .as_deref()
        .is_some_and(|f| f.split(',').any(|n| TAGGED_CONTAINERS.contains(&n.trim())));
    container
        && info
            .picture_tracks()
            .next()
            .and_then(|t| t.codec_name.as_deref())
            .is_some_and(|c| !bitstream_fields(c).is_empty())
}

impl TagSources {
    /// The two values when both places have a tag and the tags disagree. The names decide, so
    /// `smpte170m` and `bt470bg`, which are the same matrix, agree.
    pub fn conflict(&self, field: ColorField) -> Option<TagConflict> {
        if !bitstream_fields(self.codec.as_deref()?).contains(&field) {
            return None;
        }
        let name = |t: &ColorTags| match tag_value(field, t.get(field)) {
            TagValue::Set { name, .. } => Some(name),
            TagValue::NotSet => None,
        };
        let (container, bitstream) = (name(&self.container)?, name(&self.bitstream)?);
        (container != bitstream).then_some(TagConflict {
            container,
            bitstream,
        })
    }

    pub fn any_conflict(&self) -> bool {
        ColorField::ALL.iter().any(|f| self.conflict(*f).is_some())
    }
}

/// Reads the output of `read_tag_sources`: the stream has the container's tags, because nothing
/// has decoded it, and the frame has those of the bitstream. `None` when no picture decoded.
pub fn parse_tag_sources(json: &str) -> Result<Option<TagSources>, ParseError> {
    let root: Value = serde_json::from_str(json).map_err(|e| ParseError::Json(e.to_string()))?;
    let first = |key: &str| root.get(key).and_then(|v| v.get(0));
    let (Some(stream), Some(frame)) = (first("streams"), first("frames")) else {
        return Ok(None);
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let tags = |v: &Value| ColorTags {
        primaries: text(v, "color_primaries"),
        transfer: text(v, "color_transfer"),
        matrix: text(v, "color_space"),
        range: text(v, "color_range"),
    };
    Ok(Some(TagSources {
        codec: text(stream, "codec_name"),
        container: tags(stream),
        bitstream: tags(frame),
    }))
}

/// Reads the header and the first video packet, and no more of the file.
pub fn read_tag_sources(
    ffprobe: &Path,
    file: &Path,
    timeout: Duration,
    cancel: &CancelToken,
) -> Result<Option<TagSources>, ProbeError> {
    const TAGS: &str = "color_range,color_space,color_transfer,color_primaries";
    let mut args: Vec<OsString> = [
        "-v",
        "error",
        // Without it ffprobe can decode first and put a tag of the bitstream in the stream entry.
        "-nofind_stream_info",
        "-select_streams",
        "V:0",
        "-read_intervals",
        "%+#1",
        "-show_entries",
    ]
    .map(OsString::from)
    .into();
    args.push(format!("stream=codec_name,{TAGS}:frame={TAGS}").into());
    args.extend(["-of", "json", "-i"].map(OsString::from));
    args.push(file.as_os_str().to_owned());
    let spec = JobSpec::new(ffprobe, args).timeout(timeout);
    let mut json = String::new();
    let result = run_job(&spec, cancel, |line| {
        json.push_str(line);
        json.push('\n');
    })
    .map_err(|e| ProbeError::Spawn(e.to_string()))?;
    if result.timed_out {
        return Err(ProbeError::Timeout(timeout));
    }
    if result.cancelled {
        return Err(ProbeError::Cancelled);
    }
    if !result.status.success() {
        return Err(ProbeError::Failed {
            code: result.status.code(),
            stderr: result.last_stderr,
        });
    }
    parse_tag_sources(&json).map_err(ProbeError::Parse)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(codec: &str, container: [&str; 4], bitstream: [&str; 4]) -> TagSources {
        let tags = |[p, t, m, r]: [&str; 4]| {
            let set = |v: &str| (!v.is_empty()).then(|| v.to_owned());
            ColorTags {
                primaries: set(p),
                transfer: set(t),
                matrix: set(m),
                range: set(r),
            }
        };
        TagSources {
            codec: Some(codec.into()),
            container: tags(container),
            bitstream: tags(bitstream),
        }
    }

    const HD: [&str; 4] = ["bt709", "bt709", "bt709", "tv"];
    const UHD: [&str; 4] = ["bt2020", "smpte2084", "bt2020nc", "pc"];

    #[test]
    fn tags_that_disagree_are_a_conflict_with_both_values() {
        let s = sources("h264", UHD, HD);
        let got: Vec<_> = ColorField::ALL
            .iter()
            .map(|f| {
                let c = s.conflict(*f).unwrap();
                (c.container, c.bitstream)
            })
            .collect();
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            got,
            [
                pair("BT.2020", "BT.709"),
                pair("PQ (SMPTE ST 2084)", "BT.709"),
                pair("BT.2020 NC", "BT.709"),
                pair("FULL", "LIMITED"),
            ]
        );
        assert!(!sources("h264", HD, HD).any_conflict());
    }

    #[test]
    fn a_tag_in_one_place_only_is_no_conflict() {
        assert!(!sources("h264", ["", "unknown", "", ""], HD).any_conflict());
        assert!(!sources("h264", HD, ["", "", "unspecified", ""]).any_conflict());
        // Two names of one matrix.
        let s = sources("hevc", ["", "", "smpte170m", ""], ["", "", "bt470bg", ""]);
        assert!(!s.any_conflict());
    }

    #[test]
    fn a_value_that_the_decoder_sets_by_convention_is_no_tag() {
        let full = ["bt709", "bt709", "bt709", "pc"];
        for codec in ["prores", "mpeg2video", "vc1"] {
            assert!(!sources(codec, full, HD).any_conflict(), "{codec}");
            assert!(sources(codec, UHD, HD).any_conflict(), "{codec}");
        }
        let dnx = sources("dnxhd", UHD, HD);
        assert!(dnx.conflict(ColorField::Matrix).is_some());
        assert_eq!(dnx.conflict(ColorField::Primaries), None);
        assert_eq!(dnx.conflict(ColorField::Range), None);
        for codec in ["mjpeg", "notchlc", "qtrle"] {
            assert!(!sources(codec, UHD, HD).any_conflict(), "{codec}");
        }
    }

    #[test]
    fn the_stream_is_the_container_and_the_frame_is_the_bitstream() {
        let json = r#"{"frames":[{"color_range":"tv","color_space":"bt709"}],"programs":[],
            "streams":[{"codec_name":"h264","color_range":"tv","color_space":"bt2020nc"}]}"#;
        let s = parse_tag_sources(json).unwrap().unwrap();
        assert_eq!(s.container.matrix.as_deref(), Some("bt2020nc"));
        assert_eq!(s.bitstream.matrix.as_deref(), Some("bt709"));
        assert_eq!(s.container.primaries, None);
        assert!(s.conflict(ColorField::Matrix).is_some());
        // The first packet gave no picture.
        let none = r#"{"frames":[],"streams":[{"codec_name":"h264"}]}"#;
        assert_eq!(parse_tag_sources(none).unwrap(), None);
        assert!(parse_tag_sources("{").is_err());
    }
}
