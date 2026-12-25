//! What the tabs, the top bar summary and the fact strip show, built from the header probe, the
//! values mpv reports after the first frame, and the two job results (SPEC 7.8, 7.9).

use anyplay_meters::parse::LoudnessSource;
use anyplay_meters::scan::LoudnessScan;
use anyplay_player::video_info::{LiveRate, VideoReport};
use anyplay_probe::{
    AudioItem, ColorOverrides, ColorReport, Container, CropRect, FrameRateType, Language,
    MediaInfo, PacketScan, Rational, TagSources, TimecodeRate, Track, TrackKind, VideoInfo,
    aspect_conflict, audio_items, bars, codec_short_name, color_report_with, is_rgb_matrix,
    start_timecode,
};
use anyplay_ui::labels;
use anyplay_ui::model::{
    ActiveTrack, AudioTab, AudioTrackInfo, ColorTab, FactCell, FactId, FactStrip, FactTag,
    FactValue, Field, FileTab, GraphSeries, Measured, MetaGroup, MetadataTab, Row, SourceLoudness,
    Tabs, TrackGroup, VideoTrack,
};

/// Everything the builders read. A part that is not known yet is `None`.
#[derive(Default)]
pub struct Facts<'a> {
    pub media: Option<&'a MediaInfo>,
    /// The header probe failed or timed out: its values are NOT IN HEADER, not empty.
    pub probe_failed: bool,
    pub report: Option<&'a VideoReport>,
    /// Frames mpv dropped since the last RESET.
    pub player_dropped_frames: u64,
    /// The measured display rate while the file plays forward.
    pub live_rate: Option<LiveRate>,
    pub scan: Option<&'a PacketScan>,
    /// The active picture area of ANALYZE, in frame pixels.
    pub crop: Option<CropRect>,
    pub loudness: Option<&'a LoudnessScan>,
    /// The monitor pair, for the caption of a pair source.
    pub pair: (u32, u32),
    /// Extension of the file, for a container whose brand says nothing.
    pub extension: Option<&'a str>,
    /// The active audio track: the AUDIO cell names it and the AUDIO tab latches it.
    pub active_track: Option<ActiveTrack>,
    /// The audio track that the loudness scan measured, for the names of its sources.
    pub analyzed_track: Option<ActiveTrack>,
    /// The color tags of the container and of the bitstream, when both were read.
    pub tag_sources: Option<&'a TagSources>,
    /// The operator's values over the color tags. `None` when the picture takes none, and the
    /// COLOR tab then has no menus.
    pub overrides: Option<ColorOverrides>,
}

fn header(v: Option<String>) -> Field {
    v.map_or(Field::NotInHeader, Field::Header)
}

/// A tag that the file may or may not carry: absent is NOT SET.
fn tag(tags: &anyplay_probe::Tags, keys: &[&str]) -> Field {
    keys.iter()
        .find_map(|k| tags.get(k))
        .map_or(Field::NotSet, |v| Field::Header(v.to_owned()))
}

pub fn bytes_text(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1000.0 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

pub fn bit_rate_text(bps: f64) -> String {
    if bps >= 1e6 {
        labels::with_unit(format!("{:.1}", bps / 1e6), labels::MBPS)
    } else {
        labels::with_unit(format!("{:.0}", bps / 1e3), labels::KBPS)
    }
}

pub fn duration_text(secs: f64) -> String {
    // Cut to a tenth. The small part keeps 10.1 from its float value of 10.0999.
    let tenths = (secs.max(0.0) * 10.0 + 1e-6) as u64;
    let whole = tenths / 10;
    format!(
        "{:02}:{:02}:{:02}.{}",
        whole / 3600,
        whole / 60 % 60,
        whole % 60,
        tenths % 10
    )
}

/// Frames per second over the whole file, from the times of the packet scan. Needs three timed frames.
fn measured_frame_rate(v: &anyplay_probe::VideoScan) -> Option<f64> {
    let (first, last) = (*v.frame_times.first()?, *v.frame_times.last()?);
    (v.frame_times.len() >= 3 && last > first)
        .then(|| (v.frame_times.len() - 1) as f64 / (last - first))
}

fn rate_text(r: Rational) -> String {
    rate_text_f64(r.as_f64())
}

fn rate_text_f64(v: f64) -> String {
    if (v - v.round()).abs() < 0.005 {
        labels::with_unit(v.round(), labels::FPS)
    } else {
        labels::with_unit(format!("{v:.2}"), labels::FPS)
    }
}

fn aspect_text(r: Rational) -> String {
    let (mut a, mut b) = (r.num, r.den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let g = a.max(1);
    format!("{}:{}", r.num / g, r.den / g)
}

pub fn container_text(c: &Container, extension: Option<&str>) -> Option<String> {
    c.display_name(extension)
}

/// Container, duration and size for the top bar.
pub fn summary(media: &MediaInfo, extension: Option<&str>) -> Option<String> {
    let parts: Vec<String> = [
        container_text(&media.container, extension),
        media
            .container
            .duration_secs
            .map(|d| duration_text(d).split('.').next().unwrap_or("").to_owned()),
        media.container.size_bytes.map(bytes_text),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(labels::SEPARATOR))
}

/// The start timecode text for the FILE tab.
fn start_tc_field(media: &MediaInfo) -> Field {
    match start_timecode(media) {
        Some(tc) => Field::Header(tc.to_string()),
        None => Field::NotSet,
    }
}

fn file_rows(media: Option<&MediaInfo>, failed: bool, extension: Option<&str>) -> Vec<Row> {
    let names = [
        labels::CONTAINER,
        labels::FILE_SIZE,
        labels::DURATION,
        labels::BIT_RATE,
        labels::START_TIMECODE,
        labels::REEL_NAME,
        labels::CREATION_TIME,
        labels::ENCODER,
    ];
    let Some(m) = media else {
        return if failed {
            names
                .iter()
                .map(|n| Row::new(n, Field::NotInHeader))
                .collect()
        } else {
            Vec::new()
        };
    };
    let c = &m.container;
    let reel = |t: &anyplay_probe::Tags| tag(t, &["reel_name", "reel", "com.apple.proapps.reel"]);
    let reel_field = match reel(&c.tags) {
        Field::NotSet => m
            .tracks
            .iter()
            .map(|t| reel(&t.tags))
            .find(|f| *f != Field::NotSet)
            .unwrap_or(Field::NotSet),
        f => f,
    };
    vec![
        Row::new(labels::CONTAINER, header(container_text(c, extension))),
        Row::new(labels::FILE_SIZE, header(c.size_bytes.map(bytes_text))),
        Row::new(labels::DURATION, header(c.duration_secs.map(duration_text))),
        Row::new(
            labels::BIT_RATE,
            header(c.bit_rate.map(|b| bit_rate_text(b as f64))),
        ),
        Row::new(labels::START_TIMECODE, start_tc_field(m)),
        Row::new(labels::REEL_NAME, reel_field),
        Row::new(labels::CREATION_TIME, tag(&c.tags, &["creation_time"])),
        Row::new(labels::ENCODER, tag(&c.tags, &["encoder"])),
    ]
}

/// MIN, MEAN, MAX, keyframe interval and frame count of the first video track, and the graph.
fn measured(media: Option<&MediaInfo>, scan: &PacketScan) -> Measured {
    let mut graph = Vec::new();
    let mut rows = Vec::new();
    // The graph has one line for each track, in file order. The numbers are for the first picture.
    let order: Vec<u32> = match media {
        Some(m) => m.tracks.iter().map(|t| t.index).collect(),
        None => scan.tracks.iter().map(|t| t.stream_index).collect(),
    };
    for index in order {
        if let Some(t) = scan.track(index)
            && !t.bits_per_second.is_empty()
        {
            graph.push(
                t.bits_per_second
                    .iter()
                    .map(|b| *b as f32 / 1e6)
                    .collect::<Vec<f32>>(),
            );
        }
    }
    let main = scan
        .video_tracks()
        .next()
        .or_else(|| scan.tracks.iter().find(|t| t.bitrate.is_some()));
    if let Some(t) = main {
        if let Some(b) = t.bitrate {
            rows.push(Row::new(
                labels::MIN,
                Field::Measured(bit_rate_text(b.min_bps)),
            ));
            rows.push(Row::new(
                labels::MEAN,
                Field::Measured(bit_rate_text(b.mean_bps)),
            ));
            rows.push(Row::new(
                labels::MAX,
                Field::Measured(bit_rate_text(b.max_bps)),
            ));
        }
        if let Some(v) = &t.video {
            if let Some(k) = v.keyframe_interval {
                rows.push(Row::new(
                    labels::KEYFRAME_INTERVAL,
                    Field::Measured(format!("{} / {} / {} frames", k.min, k.usual, k.max)),
                ));
            }
            rows.push(Row::new(
                labels::FRAME_COUNT,
                Field::Measured(v.frame_count.to_string()),
            ));
        }
    }
    Measured {
        bit_rate_graph: graph,
        rows,
    }
}

/// PROGRESSIVE, or INTERLACED with the field order. A header with no field order is progressive.
fn scan_field(v: &anyplay_probe::VideoInfo) -> Field {
    match v.field_order.as_deref() {
        None | Some("progressive") => Field::Header(labels::PROGRESSIVE.to_owned()),
        Some("unknown") => Field::NotInHeader,
        // The second letter is the display order, for two fields in one frame (ProRes in MOV).
        Some("tt" | "tb") => Field::Header(format!("{} {}", labels::INTERLACED, labels::TFF)),
        Some("bb" | "bt") => Field::Header(format!("{} {}", labels::INTERLACED, labels::BFF)),
        Some(order) => Field::Header(format!("{} {}", labels::INTERLACED, order.to_uppercase())),
    }
}

/// The active picture and the bars around it, from the crop step of ANALYZE.
fn active_picture_rows(width: u32, height: u32, crop: CropRect) -> [Row; 2] {
    let b = bars(width, height, crop);
    let sides: Vec<String> = [
        (labels::TOP, b.top),
        (labels::BOTTOM, b.bottom),
        (labels::SIDE_LEFT, b.left),
        (labels::SIDE_RIGHT, b.right),
    ]
    .into_iter()
    .filter(|(_, px)| *px > 0)
    .map(|(name, px)| format!("{name} {px}"))
    .collect();
    let bars_value = if b.is_none() {
        Field::None
    } else {
        Field::Measured(sides.join(" "))
    };
    [
        Row::new(
            labels::ACTIVE_PICTURE,
            Field::Measured(format!("{} \u{d7} {}", crop.width, crop.height)),
        ),
        Row::new(labels::BARS, bars_value),
    ]
}

fn video_track(t: &Track, scan: Option<&PacketScan>, crop: Option<CropRect>) -> Option<VideoTrack> {
    let v = t.video()?;
    let size = match (v.width, v.height) {
        (Some(w), Some(h)) => Field::Header(format!("{w} \u{d7} {h}")),
        _ => Field::NotInHeader,
    };
    let scan_text = scan_field(v);
    let mut rows = vec![
        Row::new(
            labels::CODEC,
            header(t.codec_long_name.clone().or(t.codec_name.clone())),
        ),
        Row::new(labels::PROFILE, header(t.profile.clone())),
        Row::new(
            labels::LEVEL,
            header(t.level.filter(|l| *l > 0).map(|l| l.to_string())),
        ),
        Row::new(labels::FRAME_SIZE, size),
        Row::new(
            labels::DISPLAY_ASPECT,
            header(v.display_aspect_ratio.map(aspect_text)),
        ),
        Row::new(
            labels::PIXEL_ASPECT,
            header(v.sample_aspect_ratio.map(aspect_text)),
        ),
        Row::new(
            labels::FRAME_RATE,
            header(v.avg_frame_rate.or(v.r_frame_rate).map(rate_text)),
        ),
        Row::new(labels::SCAN, scan_text),
        Row::new(
            labels::BIT_RATE,
            header(t.bit_rate.map(|b| bit_rate_text(b as f64))),
        ),
        Row::new(labels::PIXEL_FORMAT, header(v.pix_fmt.clone())),
    ];
    // The header DAR and the frame size with the SAR disagree: one caution row says so.
    if aspect_conflict(v) {
        rows.push(Row::new(
            labels::CHECK,
            Field::Header(labels::ASPECT_CONFLICT.to_owned()),
        ));
    }
    if let (Some(c), Some(w), Some(h)) = (crop, v.width, v.height) {
        rows.extend(active_picture_rows(w, h, c));
    }
    let measured_type = scan
        .and_then(|s| s.track(t.index))
        .and_then(|s| s.video.as_ref())
        .and_then(|v| v.frame_rate_type);
    let frame_rate_type = match measured_type {
        Some(FrameRateType::Constant) => Field::Measured(labels::CFR.to_owned()),
        Some(FrameRateType::Variable) => Field::Measured(labels::VFR.to_owned()),
        None if v.vfr_likely => Field::Header(labels::VFR_LIKELY.to_owned()),
        None => Field::Header(labels::CFR.to_owned()),
    };
    Some(VideoTrack {
        rows,
        frame_rate_type,
    })
}

/// LANGUAGE: `eng | English`, the caution word UNDEFINED, or an unknown code (the tab adds UNKNOWN CODE).
fn language_text(t: &Track) -> String {
    match t.language() {
        Language::Named { code, name } => format!("{code}{}{name}", labels::SEPARATOR),
        Language::Undefined => labels::UNDEFINED.to_owned(),
        Language::UnknownCode(code) => code,
    }
}

fn yes_no(on: bool) -> Field {
    Field::Header(if on { labels::YES } else { labels::NO }.to_owned())
}

fn audio_rows(t: &Track) -> Vec<Row> {
    let a = t.audio();
    let flags = t.flags();
    vec![
        // No title is a fact about the file, shown as a grey dash.
        Row::new(
            labels::TRACK_TITLE,
            t.title()
                .map_or(Field::None, |v| Field::Header(v.to_owned())),
        ),
        Row::new(labels::LANGUAGE, Field::Header(language_text(t))),
        Row::new(
            labels::CODEC,
            header(t.codec_long_name.clone().or(t.codec_name.clone())),
        ),
        Row::new(
            labels::SAMPLE_RATE,
            header(
                a.and_then(|a| a.sample_rate)
                    .map(|r| labels::with_unit(r, labels::HZ)),
            ),
        ),
        Row::new(
            labels::BIT_DEPTH,
            header(
                t.bit_depth
                    .filter(|b| *b > 0)
                    .map(|b| labels::with_unit(b, labels::BIT)),
            ),
        ),
        Row::new(labels::CHANNELS, header(a.map(|a| a.channels.to_string()))),
        Row::new(
            labels::LAYOUT,
            header(a.and_then(|a| a.channel_layout.clone())),
        ),
        Row::new(
            labels::BIT_RATE,
            header(t.bit_rate.map(|b| bit_rate_text(b as f64))),
        ),
        Row::new(labels::DEFAULT, yes_no(flags.default)),
        Row::new(labels::FORCED, yes_no(flags.forced)),
    ]
}

/// "48 kHz", with one decimal when the rate is not whole kHz.
fn khz_text(hz: u32) -> String {
    let k = f64::from(hz) / 1000.0;
    if (k - k.round()).abs() < 0.005 {
        labels::with_unit(k.round(), labels::KHZ)
    } else {
        labels::with_unit(format!("{k:.1}"), labels::KHZ)
    }
}

/// The heading, group row value and language flag of each audio track.
fn track_info(tracks: &[&Track]) -> Vec<AudioTrackInfo> {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let layout = t.audio().map_or_else(String::new, |a| {
                labels::layout_name(
                    a.channel_layout.as_deref().unwrap_or(""),
                    a.channels as usize,
                )
            });
            let language = match t.language() {
                Language::Named { code, .. } | Language::UnknownCode(code) => code,
                Language::Undefined => labels::UNDEFINED.to_owned(),
            };
            AudioTrackInfo {
                heading: labels::track_head(i + 1, crate::audio_track::track_name(t).as_deref()),
                summary: format!("{layout}{}{language}", labels::SEPARATOR),
                unknown_code: matches!(t.language(), Language::UnknownCode(_)),
            }
        })
        .collect()
}

/// Runs of like mono tracks: `TRACKS 1 TO 16 | 16 x MONO PCM 24 bit 48 kHz`.
fn track_groups(tracks: &[&Track]) -> Vec<TrackGroup> {
    audio_items(tracks)
        .into_iter()
        .filter_map(|item| match item {
            AudioItem::Group { first, last } => {
                let t = tracks[first];
                let facts: Vec<String> = [
                    codec_short_name(t),
                    t.audio().and_then(|a| a.sample_rate).map(khz_text),
                ]
                .into_iter()
                .flatten()
                .collect();
                Some(TrackGroup {
                    first,
                    last,
                    heading: labels::track_group_head(first + 1, last + 1, &facts.join(" ")),
                })
            }
            AudioItem::Track(_) => None,
        })
        .collect()
}

/// A source of the loudness scan, named like the live loudness cells.
fn source_name(
    source: LoudnessSource,
    media: Option<&MediaInfo>,
    pair: (u32, u32),
    analyzed: Option<ActiveTrack>,
) -> String {
    match source {
        LoudnessSource::Track(i) => {
            // A scan of one track numbers its only source 0.
            let i = match analyzed {
                Some(ActiveTrack::Track(n)) => n as u32 - 1 + u32::from(i),
                // The scan left out the tracks with no channels (`measure::audio_tracks`).
                _ => media
                    .and_then(|m| crate::measure::audio_tracks(m).get(usize::from(i)).copied())
                    .map_or(u32::from(i), |t| t.aid - 1),
            };
            let audio = media
                .and_then(|m| m.audio_tracks().nth(i as usize))
                .and_then(Track::audio);
            let name = audio.map_or_else(
                || labels::layout_name("", 0),
                |a| {
                    let layout = a.channel_layout.as_deref().unwrap_or("");
                    labels::layout_name(layout, a.channels as usize)
                },
            );
            labels::track(i as usize + 1, &name)
        }
        LoudnessSource::Pair => format!("CH {}+{}", pair.0, pair.1),
    }
}

fn finite(v: f32) -> Option<f32> {
    v.is_finite().then_some(v)
}

fn audio_tab(f: &Facts) -> AudioTab {
    let mut tab = AudioTab::default();
    if let Some(m) = f.media {
        let tracks: Vec<&Track> = m.audio_tracks().collect();
        tab.tracks = tracks.iter().map(|t| audio_rows(t)).collect();
        tab.track_info = track_info(&tracks);
        tab.groups = track_groups(&tracks);
    }
    if let Some(l) = f.loudness {
        tab.channel_peaks = l
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| (i + 1, c.peak_db, c.has_signal))
            .collect();
        let line = |name: String, s: &anyplay_meters::scan::Series| GraphSeries {
            name,
            start_s: s.start_s,
            step_s: s.step_s,
            values: s.values.clone(),
        };
        tab.peak_series = l
            .series
            .peaks
            .iter()
            .enumerate()
            .map(|(i, s)| line(labels::ch(i + 1), s))
            .collect();
        tab.momentary_series = l
            .series
            .momentary
            .iter()
            .map(|(source, s)| line(source_name(*source, f.media, f.pair, f.analyzed_track), s))
            .collect();
        tab.sources = l
            .sources
            .iter()
            .map(|s| SourceLoudness {
                source: source_name(s.source, f.media, f.pair, f.analyzed_track),
                integrated_lufs: anyplay_meters::parse::integrated_reading(s.integrated_lufs),
                loudness_range_lu: finite(s.range_lu),
                true_peak_dbtp: finite(s.true_peak_dbtp),
            })
            .collect();
    }
    tab
}

fn nits(v: f64) -> String {
    if v >= 10.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.4}")
    }
}

fn mastering_text(m: &anyplay_probe::MasteringDisplay) -> String {
    format!(
        "R {:.3} {:.3}  \u{2009}  G {:.3} {:.3}  \u{2009}  B {:.3} {:.3}  \u{2009}  WP {:.4} {:.4}  \u{2009}  {}\u{2013}{} nits",
        m.red.0,
        m.red.1,
        m.green.0,
        m.green.1,
        m.blue.0,
        m.blue.1,
        m.white_point.0,
        m.white_point.1,
        nits(m.min_luminance_nits),
        nits(m.max_luminance_nits)
    )
}

/// The color report: the file's tags against what mpv used, with the operator's values over them.
/// `None` without a video track.
pub fn color(f: &Facts) -> Option<ColorReport> {
    let none = VideoInfo::default();
    let video = match f.media {
        Some(m) => m.video_tracks().find_map(Track::video)?,
        // A header that did not read still leaves what mpv decided.
        None if f.probe_failed => &none,
        None => return None,
    };
    let player = f.report.map(|r| r.color.clone()).unwrap_or_default();
    let overrides = f.overrides.unwrap_or_default();
    let mut c = color_report_with(video, &player, &overrides);
    // The first decoded frame carries side data that the header may lack.
    if c.mastering_display.is_none() {
        c.mastering_display = f.report.and_then(|r| r.mastering_display);
    }
    if c.content_light_level.is_none() {
        c.content_light_level = f.report.and_then(|r| r.content_light_level);
    }
    if let Some(r) = f.report
        && c.transfer.overridden.is_none()
    {
        let conflict = f
            .tag_sources
            .is_some_and(|s| s.conflict(anyplay_probe::ColorField::Transfer).is_some());
        // Of two tags that disagree, only the player says which one the picture has.
        c.tone_mapped = r.tone_mapped || (c.tone_mapped && !conflict);
    }
    if f.media.is_none() {
        // Nobody read the header, so nothing says that the file leaves a tag out.
        for r in [
            &mut c.primaries,
            &mut c.transfer,
            &mut c.matrix,
            &mut c.range,
        ] {
            r.assumed = false;
        }
    }
    Some(c)
}

fn color_tab(f: &Facts) -> ColorTab {
    let mut tab = ColorTab::default();
    let Some(c) = color(f) else {
        return tab;
    };
    let matrix = f.report.and_then(|r| r.color.matrix.as_deref());
    let rgb = matrix.is_some_and(is_rgb_matrix);
    tab.tags = crate::color::tag_rows(&c, f.tag_sources, f.overrides, rgb);
    tab.tone_mapped = c.tone_mapped;
    if f.media.is_none() {
        for row in &mut tab.tags {
            row.file = Field::NotInHeader;
        }
        return tab;
    }
    let pix = c.pix_fmt.clone();
    tab.rows.push(Row::new(labels::PIXEL_FORMAT, header(pix)));
    tab.rows.push(Row::new(
        labels::BIT_DEPTH,
        header(c.bit_depth.map(|b| labels::with_unit(b, labels::BIT))),
    ));
    tab.rows.push(Row::new(
        labels::CHROMA_SUBSAMPLING,
        header(c.subsampling.map(|s| s.label().to_owned())),
    ));
    tab.rows.push(Row::new(
        labels::MASTERING_DISPLAY,
        c.mastering_display
            .as_ref()
            .map_or(Field::None, |m| Field::Header(mastering_text(m))),
    ));
    let cll = c.content_light_level;
    tab.rows.push(Row::new(
        labels::MAX_CLL,
        cll.map_or(Field::None, |l| {
            Field::Header(format!("{} nits", l.max_cll_nits))
        }),
    ));
    tab.rows.push(Row::new(
        labels::MAX_FALL,
        cll.map_or(Field::None, |l| {
            Field::Header(format!("{} nits", l.max_fall_nits))
        }),
    ));
    tab
}

fn tag_list(tags: &anyplay_probe::Tags) -> Vec<(String, String)> {
    tags.iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

fn pairs(fields: &[(String, String)]) -> Vec<(String, String)> {
    fields.to_vec()
}

/// The key of a side data row: the ffprobe name in snake case, so that FIND can match its letters.
fn side_data_key(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "_")
}

/// One section, with its groups in order: the plain fields (no heading), then each named group.
/// A group with no rows is left out.
fn section(groups: &mut Vec<MetaGroup>, name: &str, parts: Vec<(&str, Vec<(String, String)>)>) {
    for (group, tags) in parts {
        if !tags.is_empty() {
            groups.push(MetaGroup {
                section: name.to_owned(),
                name: group.to_owned(),
                tags,
            });
        }
    }
}

/// Everything that ffprobe reports: the format, each track with its disposition, side data and
/// tags, the timecode tracks and the chapters.
pub fn metadata_tab(media: &MediaInfo) -> MetadataTab {
    let mut groups = Vec::new();
    section(
        &mut groups,
        labels::META_FORMAT,
        vec![
            ("", pairs(&media.container.fields)),
            (labels::META_TAGS, tag_list(&media.container.tags)),
        ],
    );
    for (i, t) in media.tracks.iter().enumerate() {
        let kind = match t.kind {
            TrackKind::Video => labels::TAB_VIDEO,
            TrackKind::Audio => labels::TAB_AUDIO,
            _ => "",
        };
        let flags = t
            .disposition
            .iter()
            .map(|(k, on)| (k.clone(), u8::from(*on).to_string()))
            .collect();
        let side_data = t
            .side_data
            .iter()
            .map(|s| {
                let value = s
                    .fields
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                (side_data_key(&s.name), value)
            })
            .collect();
        section(
            &mut groups,
            &labels::track(i + 1, kind),
            vec![
                ("", pairs(&t.fields)),
                (labels::META_TAGS, tag_list(&t.tags)),
                (labels::META_DISPOSITION, flags),
                (labels::META_SIDE_DATA, side_data),
            ],
        );
    }
    let timecodes = media
        .timecode_tracks()
        .into_iter()
        .filter_map(|t| {
            t.timecode
                .map(|tc| (format!("track {}", t.track_index + 1), tc))
        })
        .collect();
    section(&mut groups, labels::TIMECODE, vec![("", timecodes)]);
    for (i, c) in media.chapters.iter().enumerate() {
        section(
            &mut groups,
            &labels::chapter(i + 1),
            vec![
                ("", pairs(&c.fields)),
                (labels::META_TAGS, tag_list(&c.tags)),
            ],
        );
    }
    MetadataTab {
        groups,
        raw_json: media.raw_json.clone(),
    }
}

pub fn tabs(f: &Facts) -> Tabs {
    let mut tabs = Tabs {
        file: FileTab {
            rows: file_rows(f.media, f.probe_failed, f.extension),
            measured: f.scan.map(|s| measured(f.media, s)),
            photo: Vec::new(),
        },
        audio: audio_tab(f),
        color: color_tab(f),
        ..Tabs::default()
    };
    if let Some(m) = f.media {
        tabs.video.tracks = m
            .video_tracks()
            .filter_map(|t| {
                // The step measures the first picture only.
                let measured = m.picture_tracks().next().map(|p| p.index) == Some(t.index);
                video_track(t, f.scan, f.crop.filter(|_| measured))
            })
            .collect();
        tabs.metadata = metadata_tab(m);
    }
    tabs.video.player_dropped_frames = f.player_dropped_frames;
    tabs.video.file_missing_frames = f.scan.map(|s| {
        s.video_tracks()
            .filter_map(|t| t.video.as_ref())
            .map(anyplay_probe::VideoScan::missing_frames)
            .sum()
    });
    if let Some(r) = f.report
        && r.decoder.hardware
    {
        tabs.video.hardware_decoder = Some(r.decoder.name.clone());
    }
    tabs
}

/// The display aspect after the frame size, or CONFLICT when the header's two values differ.
fn dar_tag(video: Option<&anyplay_probe::VideoInfo>) -> Vec<FactTag> {
    let Some(v) = video else { return Vec::new() };
    if aspect_conflict(v) {
        return vec![FactTag::new(labels::CONFLICT)];
    }
    v.display_aspect_ratio
        .map(|d| vec![FactTag::new(&aspect_text(d))])
        .unwrap_or_default()
}

fn fact(id: FactId, value: Option<String>, tags: Vec<FactTag>) -> FactCell {
    FactCell {
        id,
        value: value.map_or(FactValue::NotInHeader, FactValue::Text),
        tags,
    }
}

fn field_text(f: Field) -> Option<String> {
    match f {
        Field::Header(t) | Field::Measured(t) => Some(t),
        _ => None,
    }
}

/// "BT.709 LIMITED SDR": primaries, range, then SDR or HDR, as the picture has them. A tag says
/// when a value is not the file's own: ASSUMED, CONFLICT or OVERRIDE. `None` when the header and
/// the player give neither.
fn color_cell(f: &Facts) -> FactCell {
    let Some(c) = color(f) else {
        return fact(FactId::Color, None, Vec::new());
    };
    let conflict = f.tag_sources.is_some_and(TagSources::any_conflict);
    let name = |row: &anyplay_probe::ColorRow| row.in_use().map(str::to_owned);
    let mut parts: Vec<String> = [&c.primaries, &c.range]
        .into_iter()
        .filter_map(name)
        .collect();
    let value = (!parts.is_empty()).then(|| {
        parts.push(
            if c.tone_mapped {
                labels::HDR
            } else {
                labels::SDR
            }
            .to_owned(),
        );
        parts.join(" ")
    });
    fact(FactId::Color, value, crate::color::cell_tags(&c, conflict))
}

/// "16 CH 48 kHz 24 bit": channels of all tracks, the rate and depth of the first. NO AUDIO is a
/// fact about the file. With two or more tracks the tag says how many, and the value names the
/// active track and drops the depth to fit the cell: `T2 | 2 CH 48 kHz`, `ALL | 16 CH 48 kHz`.
fn audio_cell(media: &MediaInfo, active: Option<ActiveTrack>) -> FactCell {
    let tracks: Vec<&Track> = media.audio_tracks().collect();
    let Some(first) = tracks.first() else {
        return fact(FactId::Audio, Some(labels::NO_AUDIO.to_owned()), Vec::new());
    };
    let several = tracks.len() >= 2;
    let shown: Vec<&Track> = match active {
        Some(ActiveTrack::Track(n)) if several && n >= 1 && n <= tracks.len() => {
            vec![tracks[n - 1]]
        }
        _ => tracks.clone(),
    };
    let lead = shown.first().copied().unwrap_or(first);
    let channels: u32 = shown
        .iter()
        .filter_map(|t| t.audio())
        .map(|a| a.channels)
        .sum();
    let khz = lead.audio().and_then(|a| a.sample_rate).map(khz_text);
    let depth = lead
        .bit_depth
        .filter(|b| *b > 0 && !several)
        .map(|b| labels::with_unit(b, labels::BIT));
    let parts: Vec<String> = [
        (channels > 0).then(|| labels::channel_count(channels)),
        khz,
        depth,
    ]
    .into_iter()
    .flatten()
    .collect();
    let value = (!parts.is_empty()).then(|| parts.join(" "));
    if !several {
        return fact(FactId::Audio, value, Vec::new());
    }
    let name = match active {
        Some(ActiveTrack::Track(n)) => labels::fact_track(n),
        _ => labels::FACT_ALL.to_owned(),
    };
    let value = value.map(|v| format!("{name}{}{v}", labels::SEPARATOR));
    fact(
        FactId::Audio,
        value,
        vec![FactTag::new(&labels::track_count(tracks.len()))],
    )
}

fn duration_cell(media: &MediaInfo) -> FactCell {
    let secs = media.container.duration_secs;
    let rate = media
        .picture_tracks()
        .find_map(Track::video)
        .and_then(|v| v.avg_frame_rate.or(v.r_frame_rate))
        .and_then(TimecodeRate::new);
    let text = secs
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| match rate {
            Some(r) => {
                let frames = (s * r.rate().as_f64()).round() as u64;
                let days = frames / r.frames_per_day(false);
                let mut tc = r.frame_to_timecode(frames, false);
                // A length does not wrap at 24 hours, as a time of day does.
                tc.hours += (days * 24) as u32;
                tc.to_string()
            }
            None => duration_text(s),
        });
    fact(FactId::Duration, text, Vec::new())
}

/// The strip of a file (SPEC 7.9). Before the header probe returns every cell has no header and
/// shows grey "--"; when the probe failed each shows amber "--".
pub fn fact_strip(f: &Facts) -> FactStrip {
    let Some(media) = f.media else {
        let value = if f.probe_failed {
            FactValue::NotInHeader
        } else {
            FactValue::NoHeader
        };
        // An override shows with no header too, so its press for AUTO is always there.
        let overridden = f.overrides.is_some_and(|o| o.any()).then(|| color_cell(f));
        return FactStrip {
            cells: FactId::ALL
                .into_iter()
                .map(|id| match &overridden {
                    Some(cell) if id == FactId::Color => cell.clone(),
                    _ => FactCell {
                        id,
                        value: value.clone(),
                        tags: Vec::new(),
                    },
                })
                .collect(),
        };
    };
    let track = media.picture_tracks().next();
    let video = track.and_then(Track::video);
    let measured_type = f
        .scan
        .zip(track)
        .and_then(|(s, t)| s.track(t.index))
        .and_then(|s| s.video.as_ref())
        .and_then(|v| v.frame_rate_type);
    let rate_tags = match measured_type {
        Some(FrameRateType::Variable) => vec![FactTag::new(labels::VFR)],
        Some(FrameRateType::Constant) => Vec::new(),
        None if video.is_some_and(|v| v.vfr_likely) => vec![FactTag::new(labels::VFR_LIKELY)],
        None => Vec::new(),
    };
    // The header's rate, or the mean of the packet scan when the header gives none.
    let bit_rate = media
        .container
        .bit_rate
        .map(|b| b as f64)
        .or_else(|| {
            f.scan
                .and_then(|s| s.tracks.iter().find_map(|t| t.bitrate))
                .map(|b| b.mean_bps)
        })
        .map(fact_bit_rate);
    if let Some(still) = media.still_image() {
        return still_strip(media, &still, f);
    }
    let scan = video.map(scan_field).and_then(field_text);
    let measured_rate = f
        .scan
        .zip(track)
        .and_then(|(s, t)| s.track(t.index))
        .and_then(|s| s.video.as_ref())
        .and_then(measured_frame_rate);
    let nominal_rate = measured_rate.map(rate_text_f64).or_else(|| {
        video
            .and_then(|v| v.avg_frame_rate.or(v.r_frame_rate))
            .map(rate_text)
    });
    let (rate_cell_value, rate_tags) = rate_cell(nominal_rate, f.live_rate, rate_tags);
    FactStrip {
        cells: vec![
            fact(FactId::Codec, track.and_then(codec_short_name), Vec::new()),
            fact(
                FactId::FrameSize,
                video
                    .and_then(|v| v.width.zip(v.height))
                    .map(|(w, h)| format!("{w}\u{d7}{h}")),
                dar_tag(video),
            ),
            FactCell {
                id: FactId::FrameRate,
                value: rate_cell_value,
                tags: rate_tags,
            },
            fact(FactId::Scan, scan, Vec::new()),
            color_cell(f),
            audio_cell(media, f.active_track),
            duration_cell(media),
            fact(FactId::BitRate, bit_rate, Vec::new()),
        ],
    }
}

/// The FRAME RATE value: the nominal rate alone, or with the measured rate and SLOW while playing.
fn rate_cell(
    nominal: Option<String>,
    live: Option<LiveRate>,
    mut tags: Vec<FactTag>,
) -> (FactValue, Vec<FactTag>) {
    let Some(nominal) = nominal else {
        return (FactValue::NotInHeader, tags);
    };
    let Some(live) = live else {
        return (FactValue::Text(nominal), tags);
    };
    if live.slow {
        tags.push(FactTag::new(labels::SLOW));
    }
    let value = FactValue::Rate {
        nominal,
        measured: format!("{:.1}", live.measured),
        slow: live.slow,
    };
    (value, tags)
}

/// The strip of a still image: size, format and color tags. It has no rate, scan, length or bit
/// rate, so those cells show grey dashes and the length cell says STILL.
fn still_strip(media: &MediaInfo, still: &anyplay_probe::StillImage, f: &Facts) -> FactStrip {
    let none = |id| FactCell {
        id,
        value: FactValue::NoHeader,
        tags: Vec::new(),
    };
    FactStrip {
        cells: vec![
            fact(
                FactId::Codec,
                media.video_tracks().next().and_then(codec_short_name),
                Vec::new(),
            ),
            fact(
                FactId::FrameSize,
                Some(format!("{}\u{d7}{}", still.width, still.height)),
                Vec::new(),
            ),
            none(FactId::FrameRate),
            none(FactId::Scan),
            color_cell(f),
            audio_cell(media, None),
            fact(FactId::Duration, Some(labels::STILL.to_owned()), Vec::new()),
            none(FactId::BitRate),
        ],
    }
}

/// "184 Mb/s": whole megabits from 100 up, so the cell keeps its 104 px.
fn fact_bit_rate(bps: f64) -> String {
    if bps >= 100e6 {
        labels::with_unit(format!("{:.0}", bps / 1e6), labels::MBPS)
    } else {
        bit_rate_text(bps)
    }
}

/// The strip of a camera: the mode gives the picture, the rest has no header.
pub fn live_fact_strip(mode: Option<anyplay_capture::Mode>) -> FactStrip {
    let Some(m) = mode else {
        return FactStrip::default();
    };
    let rate = if (m.fps - m.fps.round()).abs() < 0.005 {
        labels::with_unit(m.fps.round(), labels::FPS)
    } else {
        labels::with_unit(format!("{:.2}", m.fps), labels::FPS)
    };
    let text = |id, t: String| FactCell {
        id,
        value: FactValue::Text(t),
        tags: Vec::new(),
    };
    FactStrip {
        cells: vec![
            text(FactId::FrameSize, format!("{}\u{d7}{}", m.width, m.height)),
            text(FactId::FrameRate, rate),
        ],
    }
}

/// The VFR fact for the timecode readout: the header's guess, then the measured fact.
pub fn vfr(media: Option<&MediaInfo>, scan: Option<&PacketScan>) -> bool {
    if let Some(s) = scan
        && let Some(v) = s.video_tracks().next().and_then(|t| t.video.as_ref())
        && let Some(t) = v.frame_rate_type
    {
        return t == FrameRateType::Variable;
    }
    media
        .and_then(|m| m.picture_tracks().find_map(Track::video))
        .is_some_and(|v| v.vfr_likely)
}
