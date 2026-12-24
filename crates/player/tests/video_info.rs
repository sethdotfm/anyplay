//! Video values and faults from real mpv and the generated media.

mod common;

use anyplay_player::video_info::{PropertySource, apply_display_settings, read_decoder};
use anyplay_player::{
    Core, DisplaySettings, DropCounter, Event, FaultTracker, VideoReport, read_video_info,
};
use anyplay_probe::{ColorReport, MediaInfo, TagValue, color_report, probe_header};
use common::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn probe(name: &str) -> MediaInfo {
    let ffprobe = anyplay_probe::ToolSearch::from_process(None)
        .locate()
        .expect("ffprobe: run `cargo xtask deps`");
    probe_header(&ffprobe, &media(name)).unwrap()
}

/// Draws until mpv reports the first frame.
fn first_frame(h: &mut sw::Harness) -> VideoReport {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        h.service();
        while h.core.next_event(Duration::ZERO).is_some() {}
        if let Some(r) = read_video_info(&h.core) {
            return r;
        }
        assert!(Instant::now() < end, "no first frame in 5 s");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn report(name: &str) -> (VideoReport, ColorReport) {
    let mut h = sw::Harness::open(name);
    let r = first_frame(&mut h);
    let info = probe(name);
    let video = info.video_tracks().next().unwrap().video().unwrap().clone();
    let colors = color_report(&video, &r.color);
    (r, colors)
}

#[test]
#[ignore = "long"]
fn icc_option_reaches_mpv() {
    let _g = serial();
    let h = sw::Harness::open("h264_709.mp4");
    assert_eq!(
        h.core.property_string("icc-profile-auto").as_deref(),
        Some("no")
    );
    apply_display_settings(
        &h.core,
        &DisplaySettings {
            hwdec: false,
            icc_profile: true,
        },
    )
    .unwrap();
    assert_eq!(
        h.core.property_string("icc-profile-auto").as_deref(),
        Some("yes")
    );
}

#[test]
#[ignore = "long"]
fn untagged_file_reports_used_values() {
    let _g = serial();
    let (r, colors) = report("h264_untagged.mp4");
    // What mpv picked for a file with no tags: BT.601 matrix, BT.709 primaries, limited range.
    assert_eq!(r.color.matrix.as_deref(), Some("bt.601"));
    assert_eq!(r.color.primaries.as_deref(), Some("bt.709"));
    assert_eq!(r.color.range.as_deref(), Some("limited"));
    assert!(r.color.transfer.is_some());
    for row in colors.rows() {
        assert!(!row.file.is_set(), "{:?}", row.field);
        assert!(row.player.is_some(), "{:?}", row.field);
        assert!(row.assumed, "{:?} is ASSUMED", row.field);
    }
    assert!(colors.any_assumed());
    assert_eq!(colors.matrix.player.as_deref(), Some("BT.601"));
    assert_eq!(colors.primaries.player.as_deref(), Some("BT.709"));
    assert_eq!(colors.range.player.as_deref(), Some("LIMITED"));
    assert!(!r.tone_mapped);
}

#[test]
#[ignore = "long"]
fn tagged_file_matches_tags() {
    let _g = serial();
    let (r, colors) = report("h264_709.mp4");
    assert_eq!(colors.primaries.player.as_deref(), Some("BT.709"));
    assert_eq!(colors.matrix.player.as_deref(), Some("BT.709"));
    assert_eq!(colors.range.player.as_deref(), Some("LIMITED"));
    // The tag itself, in ffprobe's word: the readout shows it next to what mpv used.
    assert_eq!(
        colors.range.file,
        TagValue::Set {
            raw: "tv".into(),
            name: "LIMITED".into()
        }
    );
    assert_eq!(r.color.transfer.as_deref(), Some("bt.1886"));
    assert!(!colors.any_assumed(), "{colors:?}");
    assert!(
        colors
            .rows()
            .iter()
            .all(|row| row.file.is_set() && row.player.is_some())
    );
    assert!(!r.tone_mapped && !colors.tone_mapped);
    assert_eq!((r.width, r.height), (320, 180));
    assert_eq!(r.pixel_format.as_deref(), Some("yuv420p"));
}

#[test]
#[ignore = "long"]
fn wrong_tags_are_reported_as_tagged() {
    let _g = serial();
    // BT.601 content tagged BT.2020: the player follows the tag, so the picture is wrong and the
    // readout says why.
    let (r, colors) = report("h264_wrong_tags.mov");
    assert_eq!(r.color.primaries.as_deref(), Some("bt.2020"));
    assert_eq!(r.color.matrix.as_deref(), Some("bt.2020-ncl"));
    assert!(!colors.any_assumed());
}

#[test]
#[ignore = "long"]
fn hdr10_values_from_first_frame() {
    let _g = serial();
    let (r, colors) = report("hevc10_hdr10.mkv");
    let m = manifest();
    let want = &m["files"]["hevc10_hdr10.mkv"]["video_expected"];
    let cll = r.content_light_level.expect("MaxCLL");
    assert_eq!(
        f64::from(cll.max_cll_nits),
        want["max_cll"].as_f64().unwrap()
    );
    assert_eq!(
        f64::from(cll.max_fall_nits),
        want["max_fall"].as_f64().unwrap()
    );
    assert_eq!(want["mastering_display"], true);
    let md = r.mastering_display.expect("mastering display");
    // The same values as the manifest records from the stream (ffprobe fractions).
    let side = m["files"]["hevc10_hdr10.mkv"]["video"]["side_data"]
        .as_array()
        .unwrap();
    let md_json = side
        .iter()
        .find(|d| d["side_data_type"] == "Mastering display metadata")
        .unwrap();
    let frac = |k: &str| {
        let (n, d) = md_json[k].as_str().unwrap().split_once('/').unwrap();
        n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap()
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    assert!(
        near(md.red.0, frac("red_x")) && near(md.red.1, frac("red_y")),
        "{md:?}"
    );
    assert!(
        near(md.green.0, frac("green_x")) && near(md.green.1, frac("green_y")),
        "{md:?}"
    );
    assert!(
        near(md.blue.0, frac("blue_x")) && near(md.blue.1, frac("blue_y")),
        "{md:?}"
    );
    assert!(
        near(md.white_point.0, frac("white_point_x"))
            && near(md.white_point.1, frac("white_point_y"))
    );
    assert!((md.max_luminance_nits - frac("max_luminance")).abs() < 0.5);
    assert!((md.min_luminance_nits - frac("min_luminance")).abs() < 1e-4);
    assert!(r.tone_mapped && colors.tone_mapped);
    assert_eq!(r.color.transfer.as_deref(), Some("pq"));
    assert_eq!(r.color.primaries.as_deref(), Some("bt.2020"));
}

#[test]
#[ignore = "long"]
fn hlg_is_tone_mapped_without_static_metadata() {
    let _g = serial();
    let (r, colors) = report("hevc_hlg.mov");
    assert!(r.tone_mapped && colors.tone_mapped);
    assert_eq!(r.mastering_display, None);
    assert_eq!(r.content_light_level, None);
}

/// A copy of a media file with bursts of 16 other bytes in the middle 60 % of it.
fn damaged(name: &str) -> std::path::PathBuf {
    let mut bytes = std::fs::read(media(name)).unwrap();
    let (from, span) = (bytes.len() / 5, bytes.len() * 3 / 5);
    // A fixed sequence, so each run has the same damage.
    let mut x: u64 = 7;
    let mut next = || {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (x >> 33) as usize
    };
    for _ in 0..40 {
        let at = from + next() % span;
        for b in &mut bytes[at..at + 16] {
            *b = next() as u8;
        }
    }
    let path = std::env::temp_dir().join(format!("anyplay-damaged-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Plays to the end at 8x, drawing as the window does, and feeds every event to a tracker.
fn play_to_end(name: &str) -> (FaultTracker, sw::Harness) {
    let mut h = sw::Harness::open(name);
    h.core
        .observe("eof-reached", anyplay_player::ObserveFormat::Flag)
        .unwrap();
    h.core.set_property("speed", "8").unwrap();
    h.core.set_property("pause", "no").unwrap();
    let mut tracker = FaultTracker::default();
    let end = Instant::now() + Duration::from_secs(15);
    let mut eof = false;
    while !eof && Instant::now() < end {
        h.service();
        if let Some(ev) = h.core.next_event(Duration::from_millis(10)) {
            tracker.observe(&ev);
            eof = matches!(&ev, Event::Property { name, value } if name == "eof-reached" && value.as_bool() == Some(true));
        }
    }
    assert!(eof, "{name} did not reach its end");
    // The last log lines can trail the end-of-file flag.
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        if let Some(ev) = h.core.next_event(Duration::from_millis(10)) {
            tracker.observe(&ev);
        }
    }
    (tracker, h)
}

#[test]
#[ignore = "long"]
fn truncated_file_reports_decode_error() {
    let _g = serial();
    let (tracker, h) = play_to_end("truncated.mp4");
    assert!(tracker.total() > 0, "no fault reported: {tracker:?}");
    // The cut packet is a read fault, and the half picture in it is a decode fault.
    assert!(
        tracker.read_errors > 0 && tracker.decode_errors > 0,
        "{tracker:?}"
    );
    // The core is still destroyable: render context first, then the core, quickly.
    let sw::Harness { rc, core, .. } = h;
    drop(rc);
    let took = core.destroy().unwrap();
    assert!(took < Duration::from_millis(500), "{took:?}");
}

#[test]
#[ignore = "long"]
fn damaged_prores_reports_decode_errors() {
    let _g = serial();
    let path = damaged("prores_hq.mov");
    let (tracker, _h) = play_to_end(path.to_str().unwrap());
    let _ = std::fs::remove_file(&path);
    // 40 places over 45 frames: one or two lines would mean that most of them are lost.
    assert!(tracker.decode_errors >= 15, "{tracker:?}");
}

/// A seek starts the decoder between keyframes. What it then says is not a fault of the file.
#[test]
#[ignore = "long"]
fn seeks_in_a_good_file_report_no_fault() {
    let _g = serial();
    for name in [
        "mpeg2.ts",
        "mpeg2.mpg",
        "scrub_hd_gop250.mp4",
        "hevc10.mkv",
        "prores_hq.mov",
    ] {
        let mut h = sw::Harness::open(name);
        first_frame(&mut h);
        let length = h.core.property_f64("duration").unwrap();
        let mut tracker = FaultTracker::default();
        for part in [0.6, 0.2, 0.9, 0.45, 0.75, 0.1] {
            h.core
                .command(&["seek", &format!("{:.3}", length * part), "absolute+exact"])
                .unwrap();
            let end = Instant::now() + Duration::from_secs(10);
            let mut landed = false;
            while !landed {
                assert!(Instant::now() < end, "{name}: no picture after the seek");
                h.service();
                if let Some(ev) = h.core.next_event(Duration::from_millis(10)) {
                    tracker.observe(&ev);
                    landed = matches!(ev, Event::PlaybackRestart);
                }
            }
        }
        assert_eq!(tracker, FaultTracker::default(), "{name}");
    }
}

#[test]
#[ignore = "long"]
fn clean_file_reports_no_fault() {
    let _g = serial();
    let (tracker, _h) = play_to_end("h264_709.mp4");
    assert_eq!(tracker, FaultTracker::default());
}

#[test]
#[ignore = "long"]
#[cfg(target_os = "macos")]
fn hwdec_option_applies() {
    let _g = serial();
    let mut on = sw::Harness::open_with(
        "h264_709.mp4",
        anyplay_player::Options {
            hwdec: true,
            ..anyplay_player::Options::headless()
        },
    );
    first_frame(&mut on);
    let d = read_decoder(&on.core);
    assert!(d.hardware && d.name.contains("videotoolbox"), "{d:?}");
    drop(on);

    let mut off = sw::Harness::open("h264_709.mp4");
    first_frame(&mut off);
    let d = read_decoder(&off.core);
    assert!(!d.hardware && !d.name.contains("videotoolbox"), "{d:?}");
    assert!(!d.name.is_empty());

    // The setting also applies to a file that is already open.
    apply_display_settings(
        &off.core,
        &DisplaySettings {
            hwdec: true,
            icc_profile: false,
        },
    )
    .unwrap();
    off.core.command(&["seek", "1", "absolute+exact"]).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while !read_decoder(&off.core).hardware && Instant::now() < end {
        off.service();
        while off.core.next_event(Duration::ZERO).is_some() {}
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(read_decoder(&off.core).name.contains("videotoolbox"));
}

#[test]
#[ignore = "long"]
fn dropped_frame_counter_reads_mpv() {
    let _g = serial();
    let mut h = sw::Harness::open("h264_709.mp4");
    first_frame(&mut h);
    let mut c = DropCounter::default();
    c.reset(&h.core);
    assert_eq!(c.read(&h.core).total(), 0);
    // mpv's own counters exist and never read lower than the baseline.
    assert!(h.core.property_i64("frame-drop-count").is_some());
    assert!(h.core.property_i64("decoder-frame-drop-count").is_some());
    // Nobody draws the pictures of this play, so mpv drops them.
    h.core.set_property("pause", "no").unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while c.read(&h.core).output == 0 {
        assert!(Instant::now() < end, "no drop counted");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Reads from the core, and notes the name of each value that it has.
struct Noted<'a>(&'a Core, RefCell<BTreeSet<String>>);

impl Noted<'_> {
    fn note<T>(&self, name: &str, value: Option<T>) -> Option<T> {
        if value.is_some() {
            self.1.borrow_mut().insert(name.to_owned());
        }
        value
    }
}

impl PropertySource for Noted<'_> {
    fn prop_string(&self, name: &str) -> Option<String> {
        self.note(name, self.0.property_string(name))
    }
    fn prop_f64(&self, name: &str) -> Option<f64> {
        self.note(name, self.0.property_f64(name))
    }
    fn prop_i64(&self, name: &str) -> Option<i64> {
        self.note(name, self.0.property_i64(name))
    }
}

/// The window reads only watched values. One that nobody watches stays empty for ever.
#[test]
#[ignore = "long"]
fn every_value_of_the_readouts_is_watched() {
    let _g = serial();
    let mut h = sw::Harness::open("hevc10_hdr10.mkv");
    anyplay_player::watch_for_display(&h.core);
    first_frame(&mut h);
    let noted = Noted(&h.core, RefCell::default());
    read_video_info(&noted).expect("report");
    read_decoder(&noted);
    DropCounter::default().read(&noted);
    let names = noted.1.into_inner();
    assert!(names.contains("frame-drop-count"), "{names:?}");
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        while h.core.next_event(Duration::ZERO).is_some() {}
        let w = anyplay_player::Watched(&h.core);
        let missing: Vec<_> = names
            .iter()
            .filter(|n| {
                w.prop_string(n).is_none() && w.prop_f64(n).is_none() && w.prop_i64(n).is_none()
            })
            .collect();
        if missing.is_empty() {
            break;
        }
        assert!(Instant::now() < end, "not watched: {missing:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "long"]
fn watched_report_matches_the_direct_read() {
    let _g = serial();
    let mut h = sw::Harness::open("h264_709.mp4");
    anyplay_player::watch_for_display(&h.core);
    let direct = first_frame(&mut h);
    let end = Instant::now() + Duration::from_secs(5);
    let watched = loop {
        while h.core.next_event(Duration::ZERO).is_some() {}
        if let Some(r) = read_video_info(&anyplay_player::Watched(&h.core)) {
            break r;
        }
        assert!(Instant::now() < end, "watched values never arrived");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(watched, direct);
    assert_eq!(h.core.watched_i64("width"), h.core.property_i64("width"));
    assert!(h.core.watched_f64("container-fps").is_some_and(|f| f > 0.0));
}
