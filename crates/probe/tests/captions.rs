//! Caption tracks, the FORMAT table, the language table and the cue count of the packet scan.

use anyplay_jobs::CancelToken;
use anyplay_probe::{
    CaptionFormat, Language, PacketScanner, ScanKind, ToolSearch, caption_tracks,
    caption_tracks_from_mpv, language, parse_ffprobe, scan_packets,
};
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn caption_format_table_names_every_kind() {
    let labels: Vec<_> = CaptionFormat::ALL.iter().map(|f| f.label()).collect();
    assert_eq!(
        labels,
        [
            "CEA-608",
            "CEA-708",
            "SRT",
            "MOV TEXT",
            "ASS",
            "WEBVTT",
            "SCC",
            "DVD BITMAP",
            "PGS BITMAP",
            "DVB BITMAP"
        ]
    );
    for (codec, want) in [
        ("eia_608", CaptionFormat::Cea608),
        ("subrip", CaptionFormat::Srt),
        ("mov_text", CaptionFormat::MovText),
        ("ass", CaptionFormat::Ass),
        ("ssa", CaptionFormat::Ass),
        ("webvtt", CaptionFormat::WebVtt),
        ("dvd_subtitle", CaptionFormat::DvdBitmap),
        ("hdmv_pgs_subtitle", CaptionFormat::PgsBitmap),
        ("dvb_subtitle", CaptionFormat::DvbBitmap),
    ] {
        assert_eq!(CaptionFormat::from_codec(codec), Some(want), "{codec}");
    }
    assert_eq!(CaptionFormat::from_codec("dvb_teletext"), None);
    assert_eq!(
        CaptionFormat::from_extension("SCC"),
        Some(CaptionFormat::Scc)
    );
    let bitmaps: Vec<_> = CaptionFormat::ALL
        .into_iter()
        .filter(|f| f.is_bitmap())
        .collect();
    assert_eq!(
        bitmaps,
        [
            CaptionFormat::DvdBitmap,
            CaptionFormat::PgsBitmap,
            CaptionFormat::DvbBitmap
        ]
    );
}

fn named(code: &str, name: &'static str) -> Language {
    Language::Named {
        code: code.into(),
        name,
    }
}

#[test]
fn language_table_maps_639_2_codes_to_english_names() {
    assert_eq!(language(Some("eng")), named("eng", "English"));
    assert_eq!(language(Some("fra")), named("fra", "French"));
    // The bibliographic code names the same language.
    assert_eq!(language(Some("fre")), named("fre", "French"));
    assert_eq!(language(Some("ger")), named("ger", "German"));
    assert_eq!(language(Some("JPN")), named("JPN", "Japanese"));
}

#[test]
fn language_table_maps_639_1_and_region_codes() {
    assert_eq!(language(Some("en")), named("en", "English"));
    assert_eq!(language(Some("en-US")), named("en-US", "English"));
    assert_eq!(language(Some("pt_BR")), named("pt_BR", "Portuguese"));
    assert_eq!(language(Some("es-419")), named("es-419", "Spanish"));
}

#[test]
fn language_und_empty_and_missing_are_undefined() {
    for tag in [None, Some(""), Some("  "), Some("und"), Some("UND")] {
        assert_eq!(language(tag), Language::Undefined, "{tag:?}");
    }
}

#[test]
fn language_unknown_code_is_flagged() {
    assert_eq!(language(Some("qqq")), Language::UnknownCode("qqq".into()));
    assert_eq!(
        language(Some("xx-YY")),
        Language::UnknownCode("xx-YY".into())
    );
}

#[test]
fn language_zxx_is_a_value_not_a_caution() {
    assert_eq!(language(Some("zxx")), named("zxx", "No linguistic content"));
}

#[test]
fn probe_reads_default_and_forced_disposition() {
    let info = parse_ffprobe(&fixture("captions_two.json")).unwrap();
    let flags: Vec<_> = info
        .tracks
        .iter()
        .map(|t| (t.flags().default, t.flags().forced))
        .collect();
    assert_eq!(flags, [(false, false), (true, false), (false, true)]);
    // A track that lists no disposition has both flags off.
    let mut bare = info.tracks[1].clone();
    bare.disposition.clear();
    assert_eq!(bare.flags(), Default::default());
}

#[test]
fn caption_tracks_parse_from_ffprobe_json() {
    let info = parse_ffprobe(&fixture("captions_two.json")).unwrap();
    let tracks = caption_tracks(&info);
    assert_eq!(tracks.len(), 2);
    assert_eq!((tracks[0].id, tracks[0].stream), (1, Some(1)));
    assert_eq!(tracks[0].format, Some(CaptionFormat::Srt));
    assert_eq!(tracks[0].codec, "subrip");
    assert_eq!(tracks[0].language.as_deref(), Some("eng"));
    assert!(tracks[0].disposition.default && !tracks[0].disposition.forced);
    assert_eq!(tracks[1].id, 2);
    assert_eq!(tracks[1].language, None);
    assert!(tracks[1].disposition.forced);
    assert!(
        tracks
            .iter()
            .all(|t| t.sidecar.is_none() && t.channel.is_none())
    );
    // A file with no subtitle streams has no caption tracks.
    let plain = parse_ffprobe(&fixture("mkv_basic.json")).unwrap();
    assert!(caption_tracks(&plain).is_empty());
}

#[test]
fn caption_tracks_parse_from_mpv_track_list() {
    let tracks = caption_tracks_from_mpv(&fixture("mpv_track_list_captions.json"));
    assert_eq!(tracks.len(), 3, "video and audio entries are left out");
    let cc = &tracks[0];
    assert_eq!((cc.id, cc.format), (1, Some(CaptionFormat::Cea608)));
    assert_eq!(cc.channel.as_deref(), Some("CC3"));
    assert_eq!(cc.sidecar, None);
    let scc = &tracks[1];
    assert_eq!(scc.format, Some(CaptionFormat::Scc), "the sidecar names it");
    assert_eq!(scc.sidecar.as_deref(), Some("captions_scc.scc"));
    assert_eq!(scc.language.as_deref(), Some("eng"));
    assert!(scc.disposition.forced);
    let teletext = &tracks[2];
    assert_eq!(teletext.format, None, "NOT SUPPORTED");
    assert_eq!(teletext.codec, "dvb_teletext");
    assert_eq!(teletext.stream, Some(3));
    assert_eq!((cc.stream, scc.stream), (None, None));
    assert!(teletext.disposition.default);
    assert!(caption_tracks_from_mpv("not json").is_empty());
}

#[test]
fn packet_scan_counts_cues_with_first_and_last_time() {
    let mut s = PacketScanner::new(0, Some(6.0));
    for line in fixture("packets_captions.csv").lines() {
        s.push_line(line);
    }
    let scan = s.finish();
    for index in [1, 2] {
        let t = scan.track(index).unwrap();
        assert_eq!(t.kind, ScanKind::Subtitle);
        let cues = t.cues.unwrap();
        assert_eq!(cues.count, 3);
        assert_eq!(cues.first_secs, Some(0.5));
        assert_eq!(cues.last_secs, Some(4.0));
    }
    assert!(scan.track(0).unwrap().cues.is_none());
}

#[test]
fn packet_scan_skips_empty_mov_text_samples() {
    let mut s = PacketScanner::new(0, Some(6.0));
    for (t, size) in [
        (0.0, 2),
        (0.5, 11),
        (1.5, 2),
        (2.0, 12),
        (3.0, 2),
        (4.0, 11),
    ] {
        s.push_line(&format!("subtitle,1,{t:.6},{t:.6},0.500000,{size},100,K__"));
    }
    let cues = s.finish().track(1).unwrap().cues.unwrap();
    assert_eq!(cues.count, 3);
    assert_eq!(cues.first_secs, Some(0.5));
    assert_eq!(cues.last_secs, Some(4.0));
}

#[test]
fn packet_scan_counts_short_captions() {
    // "Hello there", "No" and "OK". ffprobe prints the codec of each track after the packets.
    let packets = [(0.5, 11), (2.0, 2), (4.0, 2)];
    let cues = |codec: &str| {
        let mut s = PacketScanner::new(0, Some(6.0));
        for (t, size) in packets {
            s.push_line(&format!("subtitle,1,{t:.6},{t:.6},0.500000,{size},100,K__"));
        }
        s.push_line("0,h264");
        s.push_line("2");
        s.push_line(&format!("1,{codec}"));
        let scan = s.finish();
        assert_eq!(scan.bad_lines, 0);
        scan.track(1).unwrap().cues.unwrap()
    };
    let srt = cues("subrip");
    assert_eq!((srt.count, srt.last_secs), (3, Some(4.0)));
    // In mov_text the same size is the gap between two cues.
    assert_eq!(cues("mov_text").count, 1);
}

fn ffprobe() -> PathBuf {
    if let Some(p) = std::env::var_os("ANYPLAY_REF_FFPROBE") {
        return p.into();
    }
    ToolSearch {
        path_var: std::env::var_os("PATH"),
        ..ToolSearch::default()
    }
    .locate()
    .expect("install FFmpeg or set ANYPLAY_REF_FFPROBE")
}

fn media(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media`",
        p.display()
    );
    p
}

fn cues_of(name: &str, index: u32) -> anyplay_probe::CueScan {
    let scan = scan_packets(
        &ffprobe(),
        &media(name),
        Some(6.0),
        &CancelToken::new(),
        |_| {},
    )
    .unwrap();
    let t = scan.track(index).expect("caption track in the scan");
    assert_eq!(t.kind, ScanKind::Subtitle);
    t.cues.unwrap()
}

#[test]
#[ignore = "long"]
fn analyze_counts_cues_and_gives_first_and_last_time() {
    for name in ["captions_srt.mkv", "captions_movtext.mp4"] {
        let cues = cues_of(name, 1);
        assert_eq!(cues.count, 3, "{name}");
        assert_eq!(cues.first_secs, Some(0.5), "{name}");
        assert_eq!(cues.last_secs, Some(4.0), "{name}");
    }
}

#[test]
#[ignore = "long"]
fn empty_caption_track_counts_zero_cues() {
    // A track with no packets is missing from the scan; the CAPTIONS section counts it as 0.
    let scan = scan_packets(
        &ffprobe(),
        &media("captions_empty.mkv"),
        Some(6.0),
        &CancelToken::new(),
        |_| {},
    )
    .unwrap();
    assert!(scan.track(0).is_some());
    let cues = scan.track(1).and_then(|t| t.cues);
    assert_eq!(cues.map_or(0, |c| c.count), 0);
    assert!(cues.is_none_or(|c| c.first_secs.is_none() && c.last_secs.is_none()));
}
