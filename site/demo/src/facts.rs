//! What the synthetic file says about itself: the header rows, the captions and the results of
//! ANALYZE. The numbers agree with each other and with the pictures and levels.

use crate::audio::{self, CHANNELS, Scan};
use crate::transport::{DURATION, FPS};
use anyplay_ui::labels;
use anyplay_ui::model::{
    AudioTab, AudioTrackInfo, ColorTab, ColorTag, ColorTagRow, Cue, CueList, Cues, FactCell,
    FactId, FactStrip, FactTag, FactValue, Field, FileTab, Measured, MetaGroup, MetadataTab, Row,
    Tabs, VideoTab, VideoTrack,
};

pub const NAME: &str = "synthetic-test-picture.mov";
/// 01:00:00:00, in seconds.
pub const START_S: u64 = 3600;
const VIDEO_BPS: f64 = 122e6;
/// Six channels of 24 bit PCM at 48 kHz.
const AUDIO_BPS: f64 = 48_000.0 * 24.0 * CHANNELS as f64;

fn header(name: &'static str, value: impl Into<String>) -> Row {
    Row::new(name, Field::Header(value.into()))
}

fn measured(name: &'static str, value: impl Into<String>) -> Row {
    Row::new(name, Field::Measured(value.into()))
}

fn mbps(bps: f64) -> String {
    labels::with_unit(format!("{:.1}", bps / 1e6), labels::MBPS)
}

fn file_size() -> String {
    format!("{:.1} MB", (VIDEO_BPS + AUDIO_BPS) * DURATION / 8.0 / 1e6)
}

fn duration_text() -> String {
    anyplay_ui::clock::hms(DURATION as u64)
}

pub fn summary() -> String {
    ["MOV".to_owned(), duration_text(), file_size()].join(labels::SEPARATOR)
}

pub fn fact_strip() -> FactStrip {
    let cell = |id, value: String, tag: Option<&str>| FactCell {
        id,
        value: FactValue::Text(value),
        tags: tag.map(FactTag::new).into_iter().collect(),
    };
    let mut codec = cell(FactId::Codec, "ProRes 422 HQ".into(), None);
    codec.tags.extend(FactTag::cc(1));
    let audio = format!("{} 48 kHz 24 bit", labels::channel_count(CHANNELS as u32));
    FactStrip {
        cells: vec![
            codec,
            cell(FactId::FrameSize, "1920 \u{d7} 1080".into(), Some("16:9")),
            cell(
                FactId::FrameRate,
                labels::with_unit(FPS, labels::FPS),
                Some(labels::CFR),
            ),
            cell(FactId::Scan, labels::PROGRESSIVE.into(), None),
            cell(
                FactId::Color,
                format!("BT.709 LIMITED {}", labels::SDR),
                Some(labels::ASSUMED),
            ),
            cell(FactId::Audio, audio, None),
            cell(FactId::Duration, duration_text(), None),
            cell(FactId::BitRate, mbps(VIDEO_BPS + AUDIO_BPS), None),
        ],
    }
}

/// The cues of the one caption track, in seconds of play.
pub fn cues() -> Cues {
    let text = [
        "This picture, this sound and\nthese captions are synthetic.",
        "Channel 2 clips here.",
        "Channel 5 has no signal\nfrom here to 21 seconds.",
        "The next picture starts now.",
        "The scopes read the same pixels\nthat you see.",
        "The last picture has four ramps.",
        "Channel 2 clips again.",
        "The file ends here.",
    ];
    let start = [0.5, 6.0, 12.0, 20.0, 27.0, 40.0, 43.4, 56.0];
    let cues = start.into_iter().zip(text);
    Cues::new(
        cues.map(|(start, text)| Cue {
            start,
            end: start + 3.5,
            text: text.to_owned(),
        })
        .collect(),
    )
}

/// The results of ANALYZE over `from` to `to`, in seconds.
pub struct Results {
    pub scan: Scan,
    pub range: Option<(f64, f64)>,
    file: Measured,
}

pub fn analyze(range: Option<(f64, f64)>) -> Results {
    let (from, to) = range.unwrap_or((0.0, DURATION));
    let seconds = (to - from).ceil().max(1.0) as usize;
    let video: Vec<f32> = (0..seconds)
        .map(|s| {
            let t = from + s as f64;
            // Each picture codes to its own rate.
            let scene = [-9.0, 7.0, 1.0][((t / 20.0) as usize).min(2)];
            (VIDEO_BPS / 1e6 + scene + 3.0 * (t * 1.9).sin()) as f32
        })
        .collect();
    let mean = video.iter().sum::<f32>() / video.len() as f32;
    let min = video.iter().copied().fold(f32::MAX, f32::min);
    let max = video.iter().copied().fold(0.0, f32::max);
    let rate = |v: f32| mbps(f64::from(v) * 1e6);
    let frames = ((to - from) * FPS).round();
    Results {
        scan: audio::scan(from, to),
        range,
        file: Measured {
            bit_rate_graph: vec![video, vec![(AUDIO_BPS / 1e6) as f32; seconds]],
            rows: vec![
                measured(labels::MIN, rate(min)),
                measured(labels::MEAN, rate(mean)),
                measured(labels::MAX, rate(max)),
                measured(labels::KEYFRAME_INTERVAL, "1 / 1 / 1 frames"),
                measured(labels::FRAME_COUNT, frames.to_string()),
            ],
        },
    }
}

fn file_rows() -> Vec<Row> {
    vec![
        header(labels::CONTAINER, "MOV"),
        header(labels::FILE_SIZE, file_size()),
        header(labels::DURATION, format!("{}.0", duration_text())),
        header(labels::BIT_RATE, mbps(VIDEO_BPS + AUDIO_BPS)),
        header(labels::START_TIMECODE, "01:00:00:00"),
        Row::new(labels::REEL_NAME, Field::NotSet),
        Row::new(labels::CREATION_TIME, Field::NotSet),
        header(labels::ENCODER, "synthetic"),
    ]
}

fn video_rows() -> Vec<Row> {
    vec![
        header(labels::CODEC, "Apple ProRes"),
        header(labels::PROFILE, "HQ"),
        Row::new(labels::LEVEL, Field::NotInHeader),
        header(labels::FRAME_SIZE, "1920 \u{d7} 1080"),
        header(labels::DISPLAY_ASPECT, "16:9"),
        header(labels::PIXEL_ASPECT, "1:1"),
        header(labels::FRAME_RATE, labels::with_unit(FPS, labels::FPS)),
        header(labels::SCAN, labels::PROGRESSIVE),
        header(labels::BIT_RATE, mbps(VIDEO_BPS)),
        header(labels::PIXEL_FORMAT, "yuv422p10le"),
    ]
}

fn audio_rows() -> Vec<Row> {
    vec![
        Row::new(labels::TRACK_TITLE, Field::None),
        header(labels::LANGUAGE, format!("eng{}English", labels::SEPARATOR)),
        header(labels::CODEC, "PCM signed 24-bit little-endian"),
        header(labels::SAMPLE_RATE, labels::with_unit(48_000, labels::HZ)),
        header(labels::BIT_DEPTH, labels::with_unit(24, labels::BIT)),
        header(labels::CHANNELS, CHANNELS.to_string()),
        header(labels::LAYOUT, "5.1"),
        header(labels::BIT_RATE, mbps(AUDIO_BPS)),
    ]
}

fn color_tags() -> Vec<ColorTagRow> {
    ColorTag::ALL
        .into_iter()
        .map(|tag| {
            let value = match tag {
                ColorTag::Range => "LIMITED",
                _ => "BT.709",
            };
            let assumed = tag == ColorTag::Matrix;
            let file = if assumed {
                Field::NotSet
            } else {
                Field::Header(value.into())
            };
            ColorTagRow {
                in_use: Some(value.into()),
                assumed,
                ..ColorTagRow::new(tag, file)
            }
        })
        .collect()
}

fn color_rows() -> Vec<Row> {
    vec![
        header(labels::PIXEL_FORMAT, "yuv422p10le"),
        header(labels::BIT_DEPTH, labels::with_unit(10, labels::BIT)),
        header(labels::CHROMA_SUBSAMPLING, "4:2:2"),
        Row::new(labels::MASTERING_DISPLAY, Field::None),
        Row::new(labels::MAX_CLL, Field::None),
        Row::new(labels::MAX_FALL, Field::None),
    ]
}

fn metadata() -> MetadataTab {
    let group = |section: &str, name: &str, tags: &[(&str, &str)]| MetaGroup {
        section: section.to_owned(),
        name: name.to_owned(),
        tags: tags
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    };
    let groups = vec![
        group(
            labels::META_FORMAT,
            "",
            &[
                ("format_name", "mov,mp4,m4a,3gp,3g2,mj2"),
                ("duration", "60.000000"),
            ],
        ),
        group(
            labels::META_FORMAT,
            labels::META_TAGS,
            &[
                ("major_brand", "qt  "),
                ("encoder", "synthetic"),
                ("comment", "This file does not exist. The demo makes it."),
            ],
        ),
        group(
            &labels::track(1, labels::TAB_VIDEO),
            "",
            &[
                ("codec_name", "prores"),
                ("codec_tag_string", "apch"),
                ("width", "1920"),
                ("height", "1080"),
                ("r_frame_rate", "25/1"),
                ("color_primaries", "bt709"),
                ("color_transfer", "bt709"),
            ],
        ),
        group(
            &labels::track(1, labels::TAB_VIDEO),
            labels::META_TAGS,
            &[("timecode", "01:00:00:00")],
        ),
        group(
            &labels::track(2, labels::TAB_AUDIO),
            "",
            &[
                ("codec_name", "pcm_s24le"),
                ("sample_rate", "48000"),
                ("channels", "6"),
                ("channel_layout", "5.1"),
            ],
        ),
    ];
    // Every value above is plain text, so quotes are the only escape that the JSON needs.
    let body: Vec<String> = groups
        .iter()
        .flat_map(|g| &g.tags)
        .map(|(k, v)| format!("  \"{k}\": \"{v}\""))
        .collect();
    MetadataTab {
        raw_json: format!("{{\n{}\n}}", body.join(",\n")),
        groups,
    }
}

pub fn tabs(results: Option<&Results>, cues: &Cues) -> Tabs {
    let mut audio = AudioTab {
        tracks: vec![audio_rows()],
        track_info: vec![AudioTrackInfo {
            heading: labels::track_head(1, None),
            summary: format!("5.1{}eng", labels::SEPARATOR),
            unknown_code: false,
        }],
        ..AudioTab::default()
    };
    if let Some(r) = results {
        audio.peak_series = r.scan.peaks.clone();
        audio.momentary_series = vec![r.scan.momentary.clone()];
        audio.channel_peaks = r.scan.channel_peaks.clone();
        audio.sources = vec![r.scan.source.clone()];
    }
    Tabs {
        file: FileTab {
            rows: file_rows(),
            photo: Vec::new(),
            measured: results.map(|r| r.file.clone()),
        },
        video: VideoTab {
            tracks: vec![VideoTrack {
                rows: video_rows(),
                frame_rate_type: match results {
                    Some(_) => Field::Measured(labels::CFR.into()),
                    None => Field::Header(labels::CFR.into()),
                },
            }],
            file_missing_frames: results.map(|_| 0),
            ..VideoTab::default()
        },
        audio,
        color: ColorTab {
            tags: color_tags(),
            rows: color_rows(),
            ..ColorTab::default()
        },
        metadata: metadata(),
        captions: CueList::Ready(cues.clone()),
    }
}
