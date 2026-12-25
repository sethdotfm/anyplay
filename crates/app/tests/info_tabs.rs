//! The values that the FILE, VIDEO, AUDIO and COLOR tabs and the fact strip show for a file.

use anyplay_app::info::{self, Facts};
use anyplay_meters::parse::LoudnessSource;
use anyplay_meters::scan::{LoudnessScan, SourceScan};
use anyplay_player::video_info::{Decoder, VideoReport};
use anyplay_probe::{
    BitrateStats, ContentLightLevel, CropRect, FrameRateType, KeyframeInterval, MasteringDisplay,
    MediaInfo, PacketScan, PlayerColor, ScanKind, TrackScan, VideoScan, parse_ffprobe,
};
use anyplay_ui::labels;
use anyplay_ui::model::{ActiveTrack, FactId, FactStrip, FactValue, Field, Row, Tabs};

macro_rules! fixture {
    ($name:literal) => {
        parse_ffprobe(include_str!(concat!(
            "../../probe/tests/fixtures/",
            $name,
            ".json"
        )))
        .unwrap()
    };
}

fn text(rows: &[Row], name: &str) -> String {
    let row = rows.iter().find(|r| r.name == name);
    match &row.unwrap_or_else(|| panic!("no row {name}")).value {
        Field::Header(t) | Field::Measured(t) => t.clone(),
        other => format!("{other:?}"),
    }
}

fn tabs(media: &MediaInfo) -> Tabs {
    info::tabs(&Facts {
        media: Some(media),
        ..Facts::default()
    })
}

fn strip(media: &MediaInfo) -> FactStrip {
    info::fact_strip(&Facts {
        media: Some(media),
        ..Facts::default()
    })
}

fn cell(strip: &FactStrip, id: FactId) -> (String, Vec<String>) {
    let c = strip.cell(id);
    let value = match &c.value {
        FactValue::Text(t) => t.clone(),
        other => format!("{other:?}"),
    };
    (value, c.tags.iter().map(|t| t.text.clone()).collect())
}

/// A file with one stream and a container, both from JSON fields.
fn one(stream: &str, format: &str) -> MediaInfo {
    parse_ffprobe(&format!(
        r#"{{"streams":[{{"index":0,{stream}}}],"format":{{"format_name":"mov",{format}}}}}"#
    ))
    .unwrap()
}

fn video(fields: &str) -> MediaInfo {
    one(
        &format!(
            r#""codec_type":"video","codec_name":"h264","width":1920,"height":1080{}{fields}"#,
            if fields.is_empty() { "" } else { "," }
        ),
        r#""duration":"10.0""#,
    )
}

fn scan(kind: FrameRateType) -> PacketScan {
    PacketScan {
        tracks: vec![TrackScan {
            stream_index: 0,
            kind: ScanKind::Video,
            packets: 3,
            corrupt_packets: 0,
            bytes: 0,
            bits_per_second: vec![4_000_000, 6_500_000],
            bitrate: Some(BitrateStats {
                min_bps: 4.0e6,
                mean_bps: 5.2e6,
                max_bps: 6.5e6,
            }),
            video: Some(VideoScan {
                frame_count: 250,
                frame_times: Vec::new(),
                keyframes: 2,
                keyframe_interval: Some(KeyframeInterval {
                    min: 10,
                    usual: 12,
                    max: 15,
                }),
                frame_rate_type: Some(kind),
                untimed_frames: 0,
                gaps: Vec::new(),
            }),
            cues: None,
        }],
        bad_lines: 0,
        mean_bps: Some(5.2e6),
    }
}

fn report() -> VideoReport {
    VideoReport {
        color: PlayerColor::default(),
        mastering_display: None,
        content_light_level: None,
        tone_mapped: false,
        decoder: Decoder {
            name: "h264-videotoolbox".into(),
            hardware: true,
        },
        pixel_format: None,
        width: 1920,
        height: 1080,
    }
}

#[test]
fn file_tab_gives_size_rate_and_length_in_decimal_units() {
    let rows = |format: &str| tabs(&one(r#""codec_type":"video""#, format)).file.rows;
    let long = rows(r#""duration":"93784.56","size":"1010000","bit_rate":"640000""#);
    // Over a day: the hours do not start again at 0.
    assert_eq!(text(&long, labels::DURATION), "26:03:04.5");
    assert_eq!(text(&long, labels::FILE_SIZE), "1.0 MB");
    assert_eq!(text(&long, labels::BIT_RATE), "640 kb/s");
    let small = rows(r#""size":"1010","bit_rate":"5250000""#);
    assert_eq!(text(&small, labels::FILE_SIZE), "1.0 KB");
    assert_eq!(text(&small, labels::BIT_RATE), "5.2 Mb/s");
    assert_eq!(text(&small, labels::DURATION), "NotInHeader");
}

#[test]
fn file_tab_gives_the_tags_of_the_container_and_the_tracks() {
    let rows = |stream: &str, format: &str| {
        tabs(&one(
            &format!(r#""codec_type":"video","avg_frame_rate":"25/1"{stream}"#),
            &format!(r#""duration":"1.0"{format}"#),
        ))
        .file
        .rows
    };
    let r = rows(
        "",
        r#","tags":{"reel_name":"A001","creation_time":"2026-12-16T10:00:00Z","encoder":"Lavf","timecode":"01:02:03:04"}"#,
    );
    assert_eq!(text(&r, labels::REEL_NAME), "A001");
    assert_eq!(text(&r, labels::CREATION_TIME), "2026-12-16T10:00:00Z");
    assert_eq!(text(&r, labels::ENCODER), "Lavf");
    assert_eq!(text(&r, labels::START_TIMECODE), "01:02:03:04");
    // The reel of a track counts when the container names none.
    let r = rows(r#","tags":{"reel_name":"B002"}"#, "");
    assert_eq!(text(&r, labels::REEL_NAME), "B002");
    let r = rows("", "");
    for name in [
        labels::REEL_NAME,
        labels::CREATION_TIME,
        labels::ENCODER,
        labels::START_TIMECODE,
    ] {
        assert_eq!(text(&r, name), "NotSet", "{name}");
    }
}

#[test]
fn file_tab_gives_the_measured_bit_rate_and_keyframes() {
    let (media, scan) = (video(""), scan(FrameRateType::Constant));
    let facts = Facts {
        media: Some(&media),
        scan: Some(&scan),
        ..Facts::default()
    };
    let m = info::tabs(&facts).file.measured.unwrap();
    assert_eq!(text(&m.rows, labels::MIN), "4.0 Mb/s");
    assert_eq!(text(&m.rows, labels::MEAN), "5.2 Mb/s");
    assert_eq!(text(&m.rows, labels::MAX), "6.5 Mb/s");
    assert_eq!(
        text(&m.rows, labels::KEYFRAME_INTERVAL),
        "10 / 12 / 15 frames"
    );
    assert_eq!(text(&m.rows, labels::FRAME_COUNT), "250");
    // Mb/s for each second.
    assert_eq!(m.bit_rate_graph, [[4.0, 6.5]]);
    // The header gives no rate, so the strip shows the measured mean.
    let (rate, _) = cell(&info::fact_strip(&facts), FactId::BitRate);
    assert_eq!(rate, "5.2 Mb/s");
}

#[test]
fn the_measured_bit_rate_of_the_strip_is_the_one_of_the_file() {
    let (media, mut scan) = (video(""), scan(FrameRateType::Constant));
    let mut sound = scan.tracks[0].clone();
    sound.stream_index = 1;
    sound.bitrate = Some(BitrateStats {
        min_bps: 1.5e6,
        mean_bps: 1.5e6,
        max_bps: 1.5e6,
    });
    scan.tracks.push(sound);
    // The sound is shorter than the picture, so the file has less than the sum.
    scan.mean_bps = Some(5.4e6);
    let facts = Facts {
        media: Some(&media),
        scan: Some(&scan),
        ..Facts::default()
    };
    let (rate, _) = cell(&info::fact_strip(&facts), FactId::BitRate);
    assert_eq!(rate, "5.4 Mb/s");
}

#[test]
fn scan_type_names_the_field_order() {
    let interlaced = |order| format!("{} {order}", labels::INTERLACED);
    for (json, want) in [
        ("", labels::PROGRESSIVE.to_owned()),
        (r#""field_order":"progressive""#, labels::PROGRESSIVE.into()),
        (r#""field_order":"tt""#, interlaced(labels::TFF)),
        (r#""field_order":"bb""#, interlaced(labels::BFF)),
        (r#""field_order":"tb""#, interlaced(labels::TFF)),
        (r#""field_order":"bt""#, interlaced(labels::BFF)),
        (r#""field_order":"unknown""#, "NotInHeader".into()),
    ] {
        let m = video(json);
        assert_eq!(text(&tabs(&m).video.tracks[0].rows, labels::SCAN), want);
        assert_eq!(cell(&strip(&m), FactId::Scan).0, want, "{json}");
    }
}

#[test]
fn a_wrong_display_aspect_is_a_conflict_in_the_tab_and_the_strip() {
    let bad = fixture!("bad_dar");
    let rows = &tabs(&bad).video.tracks[0].rows;
    assert_eq!(text(rows, labels::CHECK), labels::ASPECT_CONFLICT);
    assert_eq!(
        cell(&strip(&bad), FactId::FrameSize),
        ("1920\u{d7}1080".into(), vec![labels::CONFLICT.into()])
    );
    let good = video(r#""display_aspect_ratio":"32:18","sample_aspect_ratio":"1:1""#);
    let rows = &tabs(&good).video.tracks[0].rows;
    assert!(rows.iter().all(|r| r.name != labels::CHECK));
    assert_eq!(text(rows, labels::DISPLAY_ASPECT), "16:9");
    assert_eq!(cell(&strip(&good), FactId::FrameSize).1, ["16:9"]);
}

#[test]
fn active_picture_names_the_bar_on_each_side() {
    let media = video("");
    let rows = |crop| {
        let t = info::tabs(&Facts {
            media: Some(&media),
            crop: Some(crop),
            ..Facts::default()
        });
        let rows = &t.video.tracks[0].rows;
        (text(rows, labels::ACTIVE_PICTURE), text(rows, labels::BARS))
    };
    let crop = |width, height, x, y| CropRect {
        width,
        height,
        x,
        y,
    };
    let (size, bars) = rows(crop(1900, 1000, 5, 30));
    assert_eq!(size, "1900 \u{d7} 1000");
    let want = format!(
        "{} 30 {} 50 {} 5 {} 15",
        labels::TOP,
        labels::BOTTOM,
        labels::SIDE_LEFT,
        labels::SIDE_RIGHT
    );
    assert_eq!(bars, want);
    assert_eq!(rows(crop(1920, 1080, 0, 0)).1, "None");
}

#[test]
fn a_variable_frame_rate_shows_in_the_tab_and_the_strip() {
    let media = video(r#""r_frame_rate":"30/1","avg_frame_rate":"200/19""#);
    let shown = |scan: Option<&PacketScan>| {
        let facts = Facts {
            media: Some(&media),
            scan,
            ..Facts::default()
        };
        (
            info::tabs(&facts).video.tracks[0].frame_rate_type.clone(),
            cell(&info::fact_strip(&facts), FactId::FrameRate),
            info::vfr(Some(&media), scan),
        )
    };
    let (tab, (rate, tags), vfr) = shown(None);
    assert_eq!(tab, Field::Header(labels::VFR_LIKELY.into()));
    assert_eq!(rate, "10.53 fps");
    assert_eq!(tags, [labels::VFR_LIKELY]);
    assert!(vfr);
    let (tab, (_, tags), vfr) = shown(Some(&scan(FrameRateType::Variable)));
    assert_eq!(tab, Field::Measured(labels::VFR.into()));
    assert_eq!(tags, [labels::VFR]);
    assert!(vfr);
    // The measured fact wins over the guess from the header.
    let (tab, (_, tags), vfr) = shown(Some(&scan(FrameRateType::Constant)));
    assert_eq!(tab, Field::Measured(labels::CFR.into()));
    assert!(tags.is_empty() && !vfr);
}

#[test]
fn a_rate_close_to_a_whole_number_keeps_its_decimals() {
    for (rate, want) in [
        ("2499/100", "24.99 fps"),
        ("30000/1001", "29.97 fps"),
        ("25/1", "25 fps"),
    ] {
        let m = video(&format!(r#""avg_frame_rate":"{rate}""#));
        assert_eq!(
            text(&tabs(&m).video.tracks[0].rows, labels::FRAME_RATE),
            want
        );
    }
}

#[test]
fn duration_is_a_non_drop_timecode_at_the_rate_of_the_file() {
    let at = |rate: &str, secs: &str| {
        let m = one(
            &format!(
                r#""codec_type":"video","codec_name":"h264","width":16,"height":16,"avg_frame_rate":"{rate}""#
            ),
            &format!(r#""duration":"{secs}""#),
        );
        cell(&strip(&m), FactId::Duration).0
    };
    // 119.99 s is 2999.75 frames, and the nearest frame counts.
    assert_eq!(at("25/1", "119.99"), "00:02:00:00");
    // 60.06 s is 1800 frames of 29.97: a drop-frame count would read 00:01:00;02.
    assert_eq!(at("30000/1001", "60.06"), "00:01:00:00");
    let sound = one(
        r#""codec_type":"audio","codec_name":"pcm_s16le","channels":2"#,
        r#""duration":"61.5""#,
    );
    assert_eq!(cell(&strip(&sound), FactId::Duration).0, "00:01:01.5");
}

#[test]
fn audio_tab_gives_rate_and_flags() {
    let m = one(
        r#""codec_type":"audio","codec_name":"pcm_s16le","channels":2,"sample_rate":"44100",
        "disposition":{"default":1,"forced":0}"#,
        r#""duration":"1.0""#,
    );
    let rows = &tabs(&m).audio.tracks[0];
    assert_eq!(text(rows, labels::SAMPLE_RATE), "44100 Hz");
    assert_eq!(text(rows, labels::DEFAULT), labels::YES);
    assert_eq!(text(rows, labels::FORCED), labels::NO);
    assert_eq!(cell(&strip(&m), FactId::Audio).0, "2 CH 44.1 kHz");
}

#[test]
fn the_audio_cell_takes_the_rate_of_the_active_track() {
    let media = parse_ffprobe(
        r#"{"streams":[
        {"index":0,"codec_type":"audio","codec_name":"aac","channels":2,"sample_rate":"48000"},
        {"index":1,"codec_type":"audio","codec_name":"aac","channels":1,"sample_rate":"32000"}],
        "format":{"format_name":"mov"}}"#,
    )
    .unwrap();
    let strip = info::fact_strip(&Facts {
        media: Some(&media),
        active_track: Some(ActiveTrack::Track(2)),
        ..Facts::default()
    });
    let (value, _) = cell(&strip, FactId::Audio);
    assert!(value.ends_with("1 CH 32 kHz"), "{value}");
}

#[test]
fn loudness_sources_keep_each_reading_and_the_track_that_was_scanned() {
    let stream = |i: u32, ch: u32, layout: &str| {
        format!(
            r#"{{"index":{i},"codec_type":"audio","codec_name":"pcm_s16le","channels":{ch},"channel_layout":"{layout}"}}"#
        )
    };
    let media = parse_ffprobe(&format!(
        r#"{{"streams":[{},{}],"format":{{"format_name":"mov"}}}}"#,
        stream(0, 2, "stereo"),
        stream(1, 6, "5.1")
    ))
    .unwrap();
    let source = |range_lu| SourceScan {
        source: LoudnessSource::Track(0),
        integrated_lufs: -23.5,
        range_lu,
        true_peak_dbtp: -1.5,
    };
    let loudness = LoudnessScan {
        channels: Vec::new(),
        sources: vec![source(6.0), source(f32::NAN)],
        clips: Vec::new(),
        clips_truncated: false,
        channels_not_shown: 0,
        series: Default::default(),
    };
    let shown = info::tabs(&Facts {
        media: Some(&media),
        loudness: Some(&loudness),
        analyzed_track: Some(ActiveTrack::Track(2)),
        ..Facts::default()
    })
    .audio
    .sources;
    assert_eq!(shown[0].source, labels::track(2, "5.1"));
    assert_eq!(shown[0].integrated_lufs, Some(-23.5));
    assert_eq!(shown[0].loudness_range_lu, Some(6.0));
    assert_eq!(shown[0].true_peak_dbtp, Some(-1.5));
    // A reading that is not a number is no reading.
    assert_eq!(shown[1].loudness_range_lu, None);
}

#[test]
fn color_tab_gives_the_hdr_side_data_of_the_header() {
    let rows = tabs(&fixture!("hdr_hevc")).color.rows;
    let gap = "  \u{2009}  ";
    assert_eq!(
        text(&rows, labels::MASTERING_DISPLAY),
        [
            "R 0.680 0.320",
            "G 0.265 0.690",
            "B 0.150 0.060",
            "WP 0.3127 0.3290",
            "0.0001\u{2013}1000 nits",
        ]
        .join(gap)
    );
    assert_eq!(text(&rows, labels::MAX_CLL), "1000 nits");
    assert_eq!(text(&rows, labels::MAX_FALL), "400 nits");
    let failed = info::tabs(&Facts {
        probe_failed: true,
        ..Facts::default()
    });
    assert_eq!(failed.color.rows.len(), 4);
    assert!(
        failed
            .color
            .rows
            .iter()
            .all(|r| r.value == Field::NotInHeader)
    );
}

#[test]
fn side_data_of_the_first_frame_fills_a_header_that_lacks_it() {
    let media = video(r#""color_transfer":"smpte2084","color_primaries":"bt2020""#);
    let player = VideoReport {
        mastering_display: Some(MasteringDisplay {
            red: (0.68, 0.32),
            green: (0.265, 0.69),
            blue: (0.15, 0.06),
            white_point: (0.3127, 0.329),
            min_luminance_nits: 0.005,
            max_luminance_nits: 600.0,
        }),
        content_light_level: Some(ContentLightLevel {
            max_cll_nits: 900,
            max_fall_nits: 300,
        }),
        ..report()
    };
    let facts = Facts {
        media: Some(&media),
        report: Some(&player),
        ..Facts::default()
    };
    let t = info::tabs(&facts);
    let mastering = text(&t.color.rows, labels::MASTERING_DISPLAY);
    assert!(mastering.ends_with("0.0050\u{2013}600 nits"), "{mastering}");
    assert_eq!(text(&t.color.rows, labels::MAX_CLL), "900 nits");
    assert_eq!(text(&t.color.rows, labels::MAX_FALL), "300 nits");
    assert_eq!(
        t.video.hardware_decoder.as_deref(),
        Some("h264-videotoolbox")
    );
    // PQ is shown through a tone map, and the strip says so.
    let (color, tags) = cell(&info::fact_strip(&facts), FactId::Color);
    assert_eq!(color, "BT.2020 HDR");
    assert!(
        tags.contains(&labels::HDR_TONE_MAPPED.to_owned()),
        "{tags:?}"
    );
}

#[test]
fn a_high_bit_rate_shows_whole_megabits_in_the_strip() {
    for (bps, want) in [("184400000", "184 Mb/s"), ("99400000", "99.4 Mb/s")] {
        let m = one(
            r#""codec_type":"video","codec_name":"prores""#,
            &format!(r#""bit_rate":"{bps}""#),
        );
        assert_eq!(cell(&strip(&m), FactId::BitRate).0, want);
    }
}
