use anyplay_probe::{ParseError, TrackKind, parse_ffprobe};

fn fixture(name: &str) -> anyplay_probe::MediaInfo {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    parse_ffprobe(&text).unwrap()
}

#[test]
fn parse_mov_prores_16ch() {
    let info = fixture("mov_prores_16ch");
    assert_eq!(
        info.container.format_name.as_deref(),
        Some("mov,mp4,m4a,3gp,3g2,mj2")
    );
    assert_eq!(info.container.duration_secs, Some(1.0));

    let video = info.video_tracks().next().unwrap();
    assert_eq!(video.codec_name.as_deref(), Some("prores"));
    assert_eq!(video.profile.as_deref(), Some("HQ"));
    assert_eq!(video.bit_depth, Some(10));
    let v = video.video().unwrap();
    assert_eq!((v.width, v.height), (Some(320), Some(180)));
    assert_eq!(v.pix_fmt.as_deref(), Some("yuv422p10le"));
    let rate = v.r_frame_rate.unwrap();
    assert_eq!((rate.num, rate.den), (25, 1));
    assert!(!v.vfr_likely);

    let audio_tracks: Vec<_> = info.audio_tracks().collect();
    assert_eq!(audio_tracks.len(), 1);
    let a = audio_tracks[0].audio().unwrap();
    assert_eq!(a.channels, 16);
    assert_eq!(a.channel_layout.as_deref(), Some("hexadecagonal"));
    assert_eq!(a.sample_rate, Some(48000));
    assert_eq!(audio_tracks[0].bit_depth, Some(24));
    assert_eq!(a.channel_numbers(), 1..17);
    assert_eq!(info.audio_channel_count(), 16);

    // The QuickTime timecode track is a data track.
    assert!(info.tracks.iter().any(|t| t.is_timecode_track()));
}

#[test]
fn parse_mxf_16_mono() {
    let info = fixture("mxf_16_mono");
    let audio: Vec<_> = info.audio_tracks().collect();
    assert_eq!(audio.len(), 16);
    for (i, t) in audio.iter().enumerate() {
        let a = t.audio().unwrap();
        assert_eq!(a.channels, 1);
        assert_eq!(a.first_channel, i as u32 + 1);
        assert_eq!(a.channel_numbers(), (i as u32 + 1)..(i as u32 + 2));
    }
    assert_eq!(info.audio_channel_count(), 16);
    // Side data that the model does not type is skipped, not an error.
    assert_eq!(info.video_tracks().count(), 1);
}

#[test]
fn parse_missing_fields_are_none() {
    let info = fixture("mkv_basic");
    assert_eq!(info.tracks.len(), 2);
    for t in &info.tracks {
        assert_eq!(
            t.bit_rate, None,
            "track {} must not invent a bit rate",
            t.index
        );
    }
    assert!(info.container.bit_rate.is_some());
    let a = info.audio_tracks().next().unwrap().audio().unwrap();
    assert_eq!(a.channels, 1);
    let v = info.video_tracks().next().unwrap().video().unwrap();
    assert_eq!(v.color_primaries, None);
    assert_eq!(v.color_space, None);
}

#[test]
fn parse_vfr_likely() {
    let vfr = fixture("vfr");
    assert!(
        vfr.video_tracks()
            .next()
            .unwrap()
            .video()
            .unwrap()
            .vfr_likely
    );
    let cfr = fixture("df");
    assert!(
        !cfr.video_tracks()
            .next()
            .unwrap()
            .video()
            .unwrap()
            .vfr_likely
    );
}

#[test]
fn parse_hdr_side_data() {
    let info = fixture("hdr_hevc");
    let v = info.video_tracks().next().unwrap().video().unwrap();
    assert_eq!(v.color_transfer.as_deref(), Some("smpte2084"));
    let m = v.mastering_display.unwrap();
    assert_eq!(m.red, (0.68, 0.32));
    assert_eq!(m.green, (0.265, 0.69));
    assert_eq!(m.blue, (0.15, 0.06));
    assert_eq!(m.white_point, (0.3127, 0.329));
    assert_eq!(m.min_luminance_nits, 0.0001);
    assert_eq!(m.max_luminance_nits, 1000.0);
    let c = v.content_light_level.unwrap();
    assert_eq!((c.max_cll_nits, c.max_fall_nits), (1000, 400));
    // A file without side data has none.
    assert!(
        fixture("df")
            .video_tracks()
            .next()
            .unwrap()
            .video()
            .unwrap()
            .mastering_display
            .is_none()
    );
}

#[test]
fn parse_keeps_every_tag() {
    let mxf = fixture("mxf_16_mono");
    let raw: serde_json::Value = serde_json::from_str(&mxf.raw_json).unwrap();
    let expect = |v: &serde_json::Value| -> Vec<(String, String)> {
        v.get("tags")
            .and_then(|t| t.as_object())
            .map(|o| {
                o.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(mxf.container.tags.0, expect(&raw["format"]));
    assert!(!mxf.container.tags.is_empty());
    for (t, rt) in mxf.tracks.iter().zip(raw["streams"].as_array().unwrap()) {
        assert_eq!(t.tags.0, expect(rt));
    }

    // Order is the file's order, not sorted: major_brand comes before title.
    let mov = fixture("mov_prores_16ch");
    let keys: Vec<_> = mov.container.tags.iter().map(|(k, _)| k).collect();
    assert_eq!(
        keys,
        [
            "major_brand",
            "minor_version",
            "compatible_brands",
            "title",
            "encoder"
        ]
    );

    let mkv = fixture("mkv_basic");
    assert_eq!(mkv.chapters.len(), 2);
    assert_eq!(mkv.chapters[1].tags.get("title"), Some("Main"));
    assert_eq!(mkv.chapters[1].start_secs, Some(0.5));
    // MKV upper-cases keys.
    assert_eq!(
        mkv.tracks[0]
            .tags
            .get("encoder")
            .map(|e| e.starts_with("Lavc")),
        Some(true)
    );
    assert_eq!(mkv.container.tags.get("title"), Some("MKV T"));
}

#[test]
fn parse_rejects_garbage() {
    let good = std::fs::read_to_string(format!(
        "{}/tests/fixtures/mkv_basic.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    for cut in [1, good.len() / 3, good.len() - 5] {
        assert!(
            matches!(parse_ffprobe(&good[..cut]), Err(ParseError::Json(_))),
            "cut at {cut}"
        );
    }
    for bad in [
        "",
        "not json",
        "\u{0}\u{1}",
        "null",
        "[]",
        "42",
        "{}",
        r#"{"x":1}"#,
    ] {
        assert!(parse_ffprobe(bad).is_err(), "{bad:?}");
    }
    assert_eq!(parse_ffprobe("{}"), Err(ParseError::NotFfprobe));
}

#[test]
fn parse_tolerates_odd_values() {
    let info = parse_ffprobe(
        r#"{"streams":[{"index":0,"codec_type":"video","r_frame_rate":"0/0","avg_frame_rate":"30/0",
        "bit_rate":"N/A","level":-99,"width":"x"},{"codec_type":"weird"},{"codec_type":"audio","channels":2}]}"#,
    )
    .unwrap();
    let v = &info.tracks[0];
    assert_eq!(v.bit_rate, None);
    assert_eq!(v.level, None);
    let vi = v.video().unwrap();
    assert_eq!(
        (vi.r_frame_rate, vi.avg_frame_rate, vi.width),
        (None, None, None)
    );
    assert!(!vi.vfr_likely);
    assert_eq!(info.tracks[1].kind, TrackKind::Other("weird".into()));
    assert_eq!(info.tracks[2].audio().unwrap().first_channel, 1);
    assert!(info.tracks[2].audio().unwrap().channel_layout.is_none());
}

fn pairs<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

#[test]
fn probe_reads_side_data_and_disposition() {
    let info = fixture("rotated_chapters");
    let video = &info.tracks[0];
    // Every side data entry is kept by its ffprobe name, with every field, in file order.
    let names: Vec<_> = video.side_data.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Display Matrix", "Content light level metadata"]);
    assert_eq!(pairs(&video.side_data[0].fields, "rotation"), Some("-90"));
    assert!(
        pairs(&video.side_data[0].fields, "displaymatrix").is_some_and(|m| m.contains("65536")),
        "the matrix text is kept"
    );
    assert_eq!(
        pairs(&video.side_data[1].fields, "max_content"),
        Some("900")
    );
    // Disposition keeps every flag, set or not, in file order.
    assert_eq!(
        video.disposition,
        [
            ("default".to_owned(), true),
            ("dub".to_owned(), false),
            ("forced".to_owned(), false),
            ("attached_pic".to_owned(), false)
        ]
    );
    // A track with none has empty lists, not a made-up flag.
    assert!(info.tracks[2].side_data.is_empty());
    // Plain stream fields that no model field names are kept too.
    assert_eq!(pairs(&video.fields, "time_base"), Some("1/15360"));
    assert_eq!(pairs(&info.container.fields, "probe_score"), Some("100"));
    assert_eq!(pairs(&info.container.fields, "nb_streams"), Some("3"));
    // Tags are a group of their own, not a field.
    assert!(pairs(&video.fields, "tags").is_none());
    assert!(pairs(&video.fields, "disposition").is_none());
}

#[test]
fn probe_reads_chapters() {
    let info = fixture("rotated_chapters");
    assert_eq!(info.chapters.len(), 2);
    let first = &info.chapters[0];
    assert_eq!(first.id, Some(7));
    assert_eq!(first.start_secs, Some(0.0));
    assert_eq!(first.end_secs, Some(2.5));
    assert_eq!(first.tags.get("title"), Some("Cold open"));
    assert_eq!(pairs(&first.fields, "time_base"), Some("1/1000"));
    assert_eq!(pairs(&first.fields, "end"), Some("2500"));
    // A chapter with no title still shows, with its times.
    let second = &info.chapters[1];
    assert!(second.tags.is_empty());
    assert_eq!((second.start_secs, second.end_secs), (Some(2.5), Some(9.0)));
    // No chapters is an empty list.
    assert!(fixture("df").chapters.is_empty());
}

#[test]
fn probe_reads_timecode_tracks() {
    let info = fixture("rotated_chapters");
    let tracks = info.timecode_tracks();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].track_index, 1);
    assert_eq!(tracks[0].timecode.as_deref(), Some("10:00:00;00"));
    // The MOV with a video timecode tag and a tmcd track gives the tmcd track.
    let mov = fixture("mov_prores_16ch");
    let tracks = mov.timecode_tracks();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].track_index, 2);
    assert_eq!(tracks[0].timecode.as_deref(), Some("01:00:00:00"));
    // No timecode track, none listed.
    assert!(fixture("mkv_basic").timecode_tracks().is_empty());
}

#[test]
fn probe_reads_mastering_display_and_content_light() {
    let info = fixture("hdr_hevc");
    let video = &info.tracks[0];
    // The typed values stay, and the same side data is also in the raw list with its fields.
    let v = video.video().unwrap();
    assert!(v.mastering_display.is_some() && v.content_light_level.is_some());
    let mastering = video
        .side_data
        .iter()
        .find(|s| s.name == "Mastering display metadata")
        .expect("mastering display in the list");
    assert!(pairs(&mastering.fields, "red_x").is_some());
    assert_eq!(
        pairs(&mastering.fields, "max_luminance"),
        Some("10000000/10000")
    );
    let light = video
        .side_data
        .iter()
        .find(|s| s.name == "Content light level metadata")
        .expect("content light in the list");
    assert_eq!(pairs(&light.fields, "max_content"), Some("1000"));
    assert_eq!(pairs(&light.fields, "max_average"), Some("400"));
}

#[test]
fn parse_reads_the_facts_of_the_video_track() {
    let video = |name: &str| fixture(name).video_tracks().next().unwrap().clone();
    let hdr = video("hdr_hevc");
    let v = hdr.video().unwrap();
    assert_eq!(v.color_primaries.as_deref(), Some("bt2020"));
    assert_eq!(v.color_space.as_deref(), Some("bt2020nc"));
    assert_eq!(v.color_range.as_deref(), Some("tv"));
    assert_eq!(hdr.bit_rate, Some(190_440));
    // The average rate of a VFR file is not its nominal rate.
    let vfr = video("vfr");
    let v = vfr.video().unwrap();
    let rate = |r: Option<anyplay_probe::Rational>| r.map(|r| (r.num, r.den));
    assert_eq!(rate(v.avg_frame_rate), Some((200, 19)));
    assert_eq!(rate(v.r_frame_rate), Some((30, 1)));
}

#[test]
fn parse_reads_the_container_start_time() {
    let json = r#"{"streams":[],"format":{"start_time":"3600.040000"}}"#;
    let info = parse_ffprobe(json).unwrap();
    assert_eq!(info.container.start_time_secs, Some(3600.04));
}
