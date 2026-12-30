use serde_json::{Map, Value};

use crate::model::{
    AudioInfo, Chapter, Container, ContentLightLevel, MasteringDisplay, MediaInfo, Rational,
    SideData, SideDataEntry, Tags, Track, TrackDetail, TrackKind, VideoInfo,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The text is not JSON, or it stops early.
    Json(String),
    /// Valid JSON that has no `format` and no `streams`, so it is not ffprobe output.
    NotFfprobe,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Json(e) => write!(f, "ffprobe output is not valid JSON: {e}"),
            ParseError::NotFfprobe => write!(f, "JSON is not ffprobe output"),
        }
    }
}

impl std::error::Error for ParseError {}

pub fn parse_ffprobe(json: &str) -> Result<MediaInfo, ParseError> {
    let root: Value = serde_json::from_str(json).map_err(|e| ParseError::Json(e.to_string()))?;
    let obj = root.as_object().ok_or(ParseError::NotFfprobe)?;
    if !obj.contains_key("format") && !obj.contains_key("streams") {
        return Err(ParseError::NotFfprobe);
    }

    let container = obj
        .get("format")
        .and_then(Value::as_object)
        .map(parse_container)
        .unwrap_or_else(empty_container);

    let mut next_channel = 1;
    let tracks = array(obj, "streams")
        .filter_map(Value::as_object)
        .map(|s| parse_track(s, &mut next_channel))
        .collect();

    let chapters = array(obj, "chapters")
        .filter_map(Value::as_object)
        .map(parse_chapter)
        .collect();

    Ok(MediaInfo {
        container,
        tracks,
        chapters,
        raw_json: json.to_owned(),
    })
}

fn array<'a>(obj: &'a Map<String, Value>, key: &str) -> impl Iterator<Item = &'a Value> {
    obj.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn empty_container() -> Container {
    Container {
        format_name: None,
        format_long_name: None,
        duration_secs: None,
        start_time_secs: None,
        size_bytes: None,
        bit_rate: None,
        tags: Tags::default(),
        fields: Vec::new(),
    }
}

fn parse_container(f: &Map<String, Value>) -> Container {
    Container {
        format_name: string(f, "format_name"),
        format_long_name: string(f, "format_long_name"),
        duration_secs: float(f, "duration"),
        start_time_secs: float(f, "start_time"),
        size_bytes: uint(f, "size"),
        bit_rate: uint(f, "bit_rate"),
        tags: tags(f),
        fields: fields(f),
    }
}

fn parse_chapter(c: &Map<String, Value>) -> Chapter {
    Chapter {
        id: c.get("id").and_then(Value::as_i64),
        start_secs: float(c, "start_time"),
        end_secs: float(c, "end_time"),
        tags: tags(c),
        fields: fields(c),
    }
}

fn parse_track(s: &Map<String, Value>, next_channel: &mut u32) -> Track {
    let kind = match string(s, "codec_type").as_deref() {
        Some("video") => TrackKind::Video,
        Some("audio") => TrackKind::Audio,
        Some("subtitle") => TrackKind::Subtitle,
        Some("data") => TrackKind::Data,
        Some("attachment") => TrackKind::Attachment,
        Some(other) => TrackKind::Other(other.to_owned()),
        None => TrackKind::Other(String::new()),
    };

    let bit_depth = uint(s, "bits_per_raw_sample")
        .or_else(|| uint(s, "bits_per_sample"))
        .filter(|d| *d > 0)
        .and_then(|d| u32::try_from(d).ok());

    let detail = match kind {
        TrackKind::Video => TrackDetail::Video(Box::new(parse_video(s))),
        TrackKind::Audio => {
            let channels = uint(s, "channels")
                .and_then(|c| u32::try_from(c).ok())
                .unwrap_or(0);
            let first_channel = *next_channel;
            *next_channel += channels;
            TrackDetail::Audio(AudioInfo {
                sample_rate: uint(s, "sample_rate").and_then(|r| u32::try_from(r).ok()),
                channels,
                channel_layout: string(s, "channel_layout").filter(|l| !l.is_empty()),
                first_channel,
            })
        }
        _ => TrackDetail::Other,
    };

    Track {
        index: uint(s, "index")
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or(0),
        kind,
        codec_name: string(s, "codec_name"),
        codec_long_name: string(s, "codec_long_name"),
        codec_tag: string(s, "codec_tag_string").filter(|t| !t.starts_with("[0]")),
        profile: string(s, "profile"),
        level: s
            .get("level")
            .and_then(Value::as_i64)
            .filter(|l| *l >= 0)
            .and_then(|l| i32::try_from(l).ok()),
        bit_rate: uint(s, "bit_rate"),
        bit_depth,
        duration_secs: float(s, "duration"),
        start_time_secs: float(s, "start_time"),
        nb_frames: uint(s, "nb_frames"),
        tags: tags(s),
        disposition: disposition(s),
        side_data: side_data_entries(s),
        fields: fields(s),
        detail,
    }
}

fn parse_video(s: &Map<String, Value>) -> VideoInfo {
    let r_frame_rate = rational(s, "r_frame_rate");
    let avg_frame_rate = rational(s, "avg_frame_rate");
    let vfr_likely = match (r_frame_rate, avg_frame_rate) {
        (Some(r), Some(avg)) => !r.same_value(avg),
        _ => false,
    };

    let mut mastering_display = None;
    let mut content_light_level = None;
    for sd in array(s, "side_data_list").filter_map(Value::as_object) {
        match parse_side_data(sd) {
            SideData::MasteringDisplay(m) => mastering_display = Some(m),
            SideData::ContentLightLevel(c) => content_light_level = Some(c),
            SideData::Other(_) => {}
        }
    }

    VideoInfo {
        width: uint(s, "width").and_then(|v| u32::try_from(v).ok()),
        height: uint(s, "height").and_then(|v| u32::try_from(v).ok()),
        sample_aspect_ratio: rational(s, "sample_aspect_ratio"),
        display_aspect_ratio: rational(s, "display_aspect_ratio"),
        r_frame_rate,
        avg_frame_rate,
        vfr_likely,
        pix_fmt: string(s, "pix_fmt"),
        field_order: string(s, "field_order"),
        color_range: string(s, "color_range"),
        color_space: string(s, "color_space"),
        color_transfer: string(s, "color_transfer"),
        color_primaries: string(s, "color_primaries"),
        mastering_display,
        content_light_level,
    }
}

fn parse_side_data(sd: &Map<String, Value>) -> SideData {
    let name = string(sd, "side_data_type").unwrap_or_default();
    match name.as_str() {
        "Mastering display metadata" => mastering_display(sd)
            .map(SideData::MasteringDisplay)
            .unwrap_or(SideData::Other(name)),
        "Content light level metadata" => {
            match (uint(sd, "max_content"), uint(sd, "max_average")) {
                (Some(cll), Some(fall)) => SideData::ContentLightLevel(ContentLightLevel {
                    max_cll_nits: u32::try_from(cll).unwrap_or(u32::MAX),
                    max_fall_nits: u32::try_from(fall).unwrap_or(u32::MAX),
                }),
                _ => SideData::Other(name),
            }
        }
        _ => SideData::Other(name),
    }
}

fn mastering_display(sd: &Map<String, Value>) -> Option<MasteringDisplay> {
    let xy = |x: &str, y: &str| Some((fraction(sd, x)?, fraction(sd, y)?));
    Some(MasteringDisplay {
        red: xy("red_x", "red_y")?,
        green: xy("green_x", "green_y")?,
        blue: xy("blue_x", "blue_y")?,
        white_point: xy("white_point_x", "white_point_y")?,
        min_luminance_nits: fraction(sd, "min_luminance")?,
        max_luminance_nits: fraction(sd, "max_luminance")?,
    })
}

/// ffprobe writes side data values as "num/den" strings.
fn fraction(m: &Map<String, Value>, key: &str) -> Option<f64> {
    match m.get(key)? {
        Value::String(s) => match s.split_once('/') {
            Some((n, d)) => {
                let (n, d): (f64, f64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
                (d != 0.0).then_some(n / d)
            }
            None => s.trim().parse().ok(),
        },
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// Every field that is not an object or a list, as text, in file order. Tags, disposition and
/// side data have their own readers.
fn fields(m: &Map<String, Value>) -> Vec<(String, String)> {
    m.iter()
        .filter(|(_, v)| !v.is_object() && !v.is_array() && !v.is_null())
        .map(|(k, v)| (k.clone(), scalar_text(v)))
        .collect()
}

fn scalar_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn disposition(s: &Map<String, Value>) -> Vec<(String, bool)> {
    s.get("disposition")
        .and_then(Value::as_object)
        .map(|d| {
            d.iter()
                .map(|(k, v)| (k.clone(), v.as_i64().is_some_and(|n| n != 0)))
                .collect()
        })
        .unwrap_or_default()
}

fn side_data_entries(s: &Map<String, Value>) -> Vec<SideDataEntry> {
    array(s, "side_data_list")
        .filter_map(Value::as_object)
        .map(|sd| SideDataEntry {
            name: string(sd, "side_data_type").unwrap_or_default(),
            fields: sd
                .iter()
                .filter(|(k, v)| k.as_str() != "side_data_type" && !v.is_object() && !v.is_array())
                .map(|(k, v)| (k.clone(), scalar_text(v)))
                .collect(),
        })
        .collect()
}

fn tags(m: &Map<String, Value>) -> Tags {
    let Some(t) = m.get("tags").and_then(Value::as_object) else {
        return Tags::default();
    };
    Tags(
        t.iter()
            .map(|(k, v)| {
                let v = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                (k.clone(), v)
            })
            .collect(),
    )
}

fn string(m: &Map<String, Value>, key: &str) -> Option<String> {
    match m.get(key)? {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// ffprobe writes most numbers as strings and some as JSON numbers.
fn uint(m: &Map<String, Value>, key: &str) -> Option<u64> {
    match m.get(key)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn float(m: &Map<String, Value>, key: &str) -> Option<f64> {
    let v = match m.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }?;
    v.is_finite().then_some(v)
}

/// "25/1" or "16:9". A zero denominator or zero numerator ("0/0", "0:1") means unknown.
fn rational(m: &Map<String, Value>, key: &str) -> Option<Rational> {
    let s = string(m, key)?;
    let (n, d) = s.split_once(['/', ':'])?;
    let (num, den): (u32, u32) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
    (num != 0 && den != 0).then_some(Rational { num, den })
}
