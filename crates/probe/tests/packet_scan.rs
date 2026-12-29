use anyplay_jobs::CancelToken;
use anyplay_probe::{
    FrameRateType, PacketScanner, ProbeError, ScanKind, ToolSearch, frame_number_at,
    frame_rate_type, parse_packet_line, scan_packets,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
}

/// The full ffprobe for tests. The bundled build is for the app.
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

fn media_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args(["xtask", "gen-media"])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(status.success(), "cargo xtask gen-media failed");
        root().join("target/test-media")
    })
}

fn manifest() -> Value {
    let text = std::fs::read_to_string(media_dir().join("manifest.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}.csv",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn scan_text(text: &str) -> anyplay_probe::PacketScan {
    let mut s = PacketScanner::new(0, None);
    for line in text.lines() {
        s.push_line(line);
    }
    s.finish()
}

fn video_line(pts: f64, size: u64, flags: &str) -> String {
    format!("video,0,{pts:.6},{pts:.6},0.040000,{size},0,{flags}")
}

#[test]
fn scan_parse_lines() {
    let p = parse_packet_line("video,0,0.133467,-0.033367,0.033367,2187,5022,___").unwrap();
    assert_eq!(p.kind, ScanKind::Video);
    assert_eq!(p.stream_index, 0);
    assert_eq!(p.pts_secs, Some(0.133467));
    assert_eq!(p.dts_secs, Some(-0.033367));
    assert_eq!(p.duration_secs, Some(0.033367));
    assert_eq!((p.size, p.pos), (2187, Some(5022)));
    assert!(!p.keyframe && !p.corrupt);

    let k = parse_packet_line("audio,1,0.000000,0.000000,0.021333,6144,4077,K__\r\n").unwrap();
    assert_eq!(k.kind, ScanKind::Audio);
    assert!(k.keyframe);

    let n = parse_packet_line("video,0,0.000000,N/A,0.033000,4217,N/A,K_C").unwrap();
    assert_eq!(n.dts_secs, None);
    assert_eq!(n.pos, None);
    assert!(n.keyframe && n.corrupt);

    assert_eq!(
        parse_packet_line("data,1,0.0,0.0,5.0,4,36,K__")
            .unwrap()
            .kind,
        ScanKind::Other
    );
    for bad in [
        "",
        "not a packet",
        "video,0,0.0,0.0,0.04,abc,0,K__",
        "video,x,0.0,0.0,0.04,10,0,K__",
        "video,0,0.0,0.0,0.04,10,0",
        "video,0,0.0,0.0,0.04,10,0,K__,extra",
        "mystery,0,0.0,0.0,0.04,10,0,K__",
        "video,0,0.0,0.0,0.04,-5,0,K__",
    ] {
        assert_eq!(parse_packet_line(bad), None, "{bad:?}");
    }
}

/// ffprobe 6.1.1 writes the comma after the flags of a packet that has side data.
#[test]
fn scan_reads_lines_that_end_with_a_comma() {
    let scan =
        scan_text("video,0,0.0,0.0,0.04,100,0,K__,\nvideo,0,0.04,0.04,0.04,50,0,___\n0,h264,\n");
    assert_eq!(scan.bad_lines, 0);
    let v = scan.track(0).unwrap();
    assert_eq!((v.packets, v.bytes), (2, 150));
    assert_eq!(v.video.as_ref().unwrap().keyframes, 1);
    // One more field is still a damaged line.
    assert_eq!(scan_text("video,0,0.0,0.0,0.04,100,0,K__,x\n").bad_lines, 1);
    // The codec of a caption track decides what a 2 byte packet is.
    let cues = scan_text("subtitle,2,1.0,1.0,1.0,2,0,K__,\n2,mov_text,\n");
    assert_eq!(cues.track(2).unwrap().cues.unwrap().count, 0);
}

#[test]
fn scan_bad_lines_are_counted_and_skipped() {
    let scan = scan_text(&fixture("packets_bad"));
    assert_eq!(scan.bad_lines, 5);
    let v = scan.track(0).unwrap();
    assert_eq!(v.packets, 3);
    assert_eq!(v.corrupt_packets, 1);
    let vs = v.video.as_ref().unwrap();
    assert_eq!(vs.frame_count, 2, "a corrupt packet is not a frame");
    assert_eq!(vs.keyframes, 2);
    assert_eq!(
        vs.keyframe_interval.map(|k| (k.min, k.usual, k.max)),
        Some((2, 2, 2))
    );
    assert_eq!(scan.track(1).unwrap().kind, ScanKind::Audio);
    assert!(scan.track(2).is_none(), "unknown codec type was skipped");
}

#[test]
fn scan_empty_input_gives_no_tracks() {
    let s = scan_text("");
    assert!(s.tracks.is_empty());
    assert_eq!(s.bad_lines, 0);
    let s = scan_text("\n\n  \n");
    assert_eq!(s.bad_lines, 0, "blank lines are not errors");
}

#[test]
fn scan_bitrate_buckets() {
    let text = "\
video,0,0.0,0.0,0.5,100,0,K__
video,0,0.5,0.5,0.5,200,0,___
video,0,1.0,1.0,0.5,300,0,___
video,0,1.5,1.5,0.5,400,0,___
video,0,2.5,2.5,0.5,500,0,___
audio,1,10.0,10.0,0.5,10,0,K__
audio,1,10.9,10.9,0.5,20,0,K__
audio,1,12.2,12.2,0.5,30,0,K__
";
    let scan = scan_text(text);
    let v = scan.track(0).unwrap();
    assert_eq!(v.bits_per_second, [2400, 5600, 4000]);
    assert_eq!(v.bytes, 1500);
    // Buckets count from each track's own first packet.
    let a = scan.track(1).unwrap();
    assert_eq!(a.bits_per_second, [240, 0, 240]);
    let b = v.bitrate.unwrap();
    assert_eq!(
        (b.min_bps, b.max_bps),
        (2400.0, 5600.0),
        "the last partial second is left out"
    );
    // 12000 bits over 0 to 3.0 s.
    assert!((b.mean_bps - 4000.0).abs() < 1e-9, "{b:?}");
}

#[test]
fn scan_bitrate_of_a_short_track_is_one_value() {
    // 12000 bits in half a second.
    let scan = scan_text("video,0,0.0,0.0,0.25,500,0,K__\nvideo,0,0.25,0.25,0.25,1000,0,___\n");
    let b = scan.track(0).unwrap().bitrate.unwrap();
    assert_eq!(
        (b.min_bps, b.mean_bps, b.max_bps),
        (24000.0, 24000.0, 24000.0)
    );
}

#[test]
fn scan_bitrate_with_one_second_and_without_times() {
    let one = scan_text("video,0,0.0,0.0,0.04,100,0,K__\nvideo,0,0.04,0.04,0.04,100,0,___\n");
    let t = one.track(0).unwrap();
    assert_eq!(t.bits_per_second, [1600]);
    let b = t.bitrate.unwrap();
    assert!((b.mean_bps - 20000.0).abs() < 1e-6, "1600 bits in 0.08 s");
    assert_eq!((b.min_bps, b.max_bps), (b.mean_bps, b.mean_bps));
    let none = scan_text("video,0,N/A,N/A,N/A,100,0,K__\n");
    let t = none.track(0).unwrap();
    assert_eq!(t.bits_per_second, [0]);
    assert!(t.bitrate.is_none());
    assert_eq!(t.video.as_ref().unwrap().untimed_frames, 1);
    assert_eq!(t.video.as_ref().unwrap().frame_count, 1);
}

#[test]
fn scan_negative_decode_times_start_the_graph_at_the_first_packet() {
    let s = scan_text(&fixture("packets_cfr"));
    let v = s.track(0).unwrap();
    // First dts is below 0 (B-frame delay). No bucket index may underflow.
    assert!(!v.bits_per_second.is_empty());
    assert_eq!(v.bytes * 8, v.bits_per_second.iter().sum::<u64>());
}

#[test]
fn scan_keyframe_interval_min_usual_max() {
    let mut text = String::new();
    let mut t = 0.0;
    // Keyframes after 4, 4, 5, 4 frames, then a short tail.
    for gap in [4, 4, 5, 4, 2] {
        text.push_str(&video_line(t, 10, "K__"));
        text.push('\n');
        t += 0.04;
        for _ in 1..gap {
            text.push_str(&video_line(t, 10, "___"));
            text.push('\n');
            t += 0.04;
        }
    }
    let k = scan_text(&text)
        .track(0)
        .unwrap()
        .video
        .clone()
        .unwrap()
        .keyframe_interval
        .unwrap();
    assert_eq!((k.min, k.usual, k.max), (4, 4, 5));

    // Gaps 3 and 5 are equally common: the smaller wins.
    let mut tie = String::new();
    for gap in [3, 5, 1] {
        tie.push_str(&video_line(0.0, 1, "K__"));
        tie.push('\n');
        for _ in 1..gap {
            tie.push_str(&video_line(0.0, 1, "___"));
            tie.push('\n');
        }
    }
    let k = scan_text(&tie)
        .track(0)
        .unwrap()
        .video
        .clone()
        .unwrap()
        .keyframe_interval
        .unwrap();
    assert_eq!((k.min, k.usual, k.max), (3, 3, 5));

    let one = scan_text(&format!(
        "{}\n{}\n",
        video_line(0.0, 1, "K__"),
        video_line(0.04, 1, "___")
    ));
    assert_eq!(
        one.track(0)
            .unwrap()
            .video
            .as_ref()
            .unwrap()
            .keyframe_interval,
        None
    );
}

#[test]
fn scan_gop_30_fixture() {
    let s = scan_text(&fixture("packets_gop30"));
    let v = s.track(0).unwrap().video.clone().unwrap();
    let k = v.keyframe_interval.unwrap();
    assert_eq!((k.min, k.usual, k.max), (30, 30, 30));
    assert_eq!(v.frame_count, 100);
    assert_eq!(v.keyframes, 4);
}

#[test]
fn scan_vfr_and_cfr_fixtures() {
    let vfr = scan_text(&fixture("packets_vfr"));
    assert_eq!(
        vfr.video_tracks()
            .next()
            .unwrap()
            .video
            .as_ref()
            .unwrap()
            .frame_rate_type,
        Some(FrameRateType::Variable)
    );
    let cfr = scan_text(&fixture("packets_cfr"));
    let v = cfr.video_tracks().next().unwrap().video.as_ref().unwrap();
    assert_eq!(v.frame_rate_type, Some(FrameRateType::Constant));
    assert!(
        v.frame_times.windows(2).all(|w| w[0] <= w[1]),
        "sorted although B-frames reorder"
    );
}

#[test]
fn scan_mixed_tracks_fixtures() {
    let s = scan_text(&fixture("packets_mov_av"));
    assert_eq!(s.video_tracks().count(), 1);
    let a = s.track(1).unwrap();
    assert_eq!(a.kind, ScanKind::Audio);
    assert!(a.video.is_none());
    let t = scan_text(&fixture("packets_mov_tmcd"));
    let d = t.track(1).unwrap();
    assert_eq!(d.kind, ScanKind::Other);
    assert!(d.video.is_none());
    assert!(t.track(0).unwrap().video.is_some());
}

#[test]
fn scan_frame_rate_type_rules() {
    let times = |gaps: &[f64]| -> Vec<f64> {
        let mut t = vec![0.0];
        for g in gaps {
            t.push(t.last().unwrap() + g);
        }
        t
    };
    assert_eq!(frame_rate_type(&[]), None);
    assert_eq!(frame_rate_type(&[0.0, 0.04]), None);
    assert_eq!(
        frame_rate_type(&times(&[0.04; 50])),
        Some(FrameRateType::Constant)
    );
    // 30000/1001 on a millisecond clock alternates between 33 and 34 ms.
    let ms: Vec<f64> = (0..60)
        .map(|i| if i % 3 == 0 { 0.034 } else { 0.033 })
        .collect();
    assert_eq!(frame_rate_type(&times(&ms)), Some(FrameRateType::Constant));
    let mut vfr = vec![0.04; 20];
    vfr[10] = 0.12;
    assert_eq!(frame_rate_type(&times(&vfr)), Some(FrameRateType::Variable));
    // One dropped frame in a 25 fps stream is a gap of 80 ms.
    let mut dropped = vec![0.04; 30];
    dropped[15] = 0.08;
    assert_eq!(
        frame_rate_type(&times(&dropped)),
        Some(FrameRateType::Variable)
    );
}

#[test]
fn scan_frame_number_lookup() {
    let t = [0.0, 0.04, 0.08, 0.12];
    assert_eq!(frame_number_at(&t, 0.0), Some(0));
    assert_eq!(frame_number_at(&t, 0.039), Some(0));
    assert_eq!(frame_number_at(&t, 0.04), Some(1));
    assert_eq!(
        frame_number_at(&t, 0.0399999999),
        Some(1),
        "float noise below a frame time"
    );
    assert_eq!(frame_number_at(&t, 0.1), Some(2));
    assert_eq!(frame_number_at(&t, 0.12), Some(3));
    assert_eq!(frame_number_at(&t, 99.0), Some(3), "after the last frame");
    assert_eq!(frame_number_at(&t, -1.0), Some(0), "before the first frame");
    assert_eq!(frame_number_at(&[], 1.0), None);
    assert_eq!(frame_number_at(&t, f64::NAN), None);
    // Frames that start late, and a time search on a VFR list.
    let v = [1.0, 1.1, 2.1];
    assert_eq!(frame_number_at(&v, 1.5), Some(1));
    assert_eq!(frame_number_at(&v, 2.0999), Some(1));
    assert_eq!(frame_number_at(&v, 2.1), Some(2));
}

#[test]
fn scan_frame_numbers_come_from_sorted_times_even_with_b_frames() {
    let s = scan_text(&fixture("packets_gop30"));
    let times = &s.track(0).unwrap().video.as_ref().unwrap().frame_times;
    for (i, t) in times.iter().enumerate() {
        // 25 fps from zero: presentation times, not the decode times that start at -0.08.
        assert!((t - i as f64 / 25.0).abs() < 1e-6, "frame {i} at {t}");
        assert_eq!(frame_number_at(times, *t), Some(i));
        assert_eq!(frame_number_at(times, *t + 0.01), Some(i));
    }
}

#[test]
fn scan_progress_from_file_offsets_and_times() {
    let mut s = PacketScanner::new(1000, None);
    assert_eq!(s.progress(), 0);
    s.push_line("video,0,0.0,0.0,0.04,10,250,K__");
    assert_eq!(s.progress(), 25);
    s.push_line("video,0,0.0,0.0,0.04,10,100,___");
    assert_eq!(s.progress(), 25, "never goes back");
    s.push_line("video,0,0.0,0.0,0.04,10,999,___");
    assert_eq!(s.progress(), 99, "100 is for the end of the job");
    let mut by_time = PacketScanner::new(1000, Some(10.0));
    by_time.push_line("video,0,5.0,5.0,0.04,10,N/A,K__");
    assert_eq!(by_time.progress(), 50);
    let none = PacketScanner::new(0, None);
    assert_eq!(none.progress(), 0);
}

#[cfg(unix)]
fn slow_tool(dir: &Path, lines: &str) -> PathBuf {
    common::script(
        dir.join("slow_ffprobe"),
        &format!("cat <<'EOF'\n{lines}EOF\nexec sleep 60"),
    )
}

#[cfg(windows)]
fn slow_tool(dir: &Path, lines: &str) -> PathBuf {
    let p = dir.join("slow_ffprobe.cmd");
    let echoes: String = lines.lines().map(|l| format!("echo {l}\r\n")).collect();
    std::fs::write(
        &p,
        format!("@echo off\r\n{echoes}ping -n 60 127.0.0.1 >nul\r\n"),
    )
    .unwrap();
    p
}

#[test]
fn scan_cancel_ends_the_child_within_200ms_and_returns_no_result() {
    let dir = std::env::temp_dir().join(format!("anyplay-scan-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("input.bin");
    std::fs::write(&file, vec![0u8; 1000]).unwrap();
    let tool = slow_tool(
        &dir,
        "video,0,0.000000,0.000000,0.040000,100,100,K__\nvideo,0,0.040000,0.040000,0.040000,100,300,___\n",
    );
    let cancel = CancelToken::new();
    let seen = std::cell::RefCell::new(Vec::new());
    let cancelled_at = std::cell::Cell::new(None::<Instant>);
    let result = scan_packets(&tool, &file, None, &cancel, |p| {
        seen.borrow_mut().push(p);
        if p >= 30 && cancelled_at.get().is_none() {
            cancelled_at.set(Some(Instant::now()));
            cancel.cancel();
        }
    });
    let took = cancelled_at.get().expect("progress reached 30").elapsed();
    assert_eq!(result.unwrap_err(), ProbeError::Cancelled);
    assert!(took < Duration::from_millis(200), "cancel took {took:?}");
    let seen = seen.into_inner();
    assert_eq!(seen.first(), Some(&0));
    assert!(
        !seen.contains(&100),
        "no completion after a cancel: {seen:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scan_missing_file_and_failing_tool() {
    let missing = std::env::temp_dir().join("anyplay-scan-no-such-file.mov");
    let err = scan_packets(
        Path::new("/no/such/ffprobe"),
        &missing,
        None,
        &CancelToken::new(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(err, ProbeError::FileNotFound(missing));
}

#[test]
#[ignore = "long"]
fn scan_not_media_is_an_error_and_truncated_gives_what_is_there() {
    let dir = media_dir();
    let err = scan_packets(
        &ffprobe(),
        &dir.join("not_media.txt"),
        None,
        &CancelToken::new(),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, ProbeError::Failed { .. }), "{err:?}");
    let scan = scan_packets(
        &ffprobe(),
        &dir.join("truncated.mp4"),
        None,
        &CancelToken::new(),
        |_| {},
    );
    match scan {
        Ok(s) => assert!(
            s.video_tracks()
                .next()
                .unwrap()
                .video
                .as_ref()
                .unwrap()
                .frame_count
                > 0
        ),
        Err(e) => assert!(matches!(e, ProbeError::Failed { .. }), "{e:?}"),
    }
}

fn scan_file(name: &str) -> anyplay_probe::PacketScan {
    scan_packets(
        &ffprobe(),
        &media_dir().join(name),
        None,
        &CancelToken::new(),
        |_| {},
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn video_of(scan: &anyplay_probe::PacketScan) -> &anyplay_probe::VideoScan {
    scan.video_tracks().next().unwrap().video.as_ref().unwrap()
}

#[test]
#[ignore = "long"]
fn scan_gop_30() {
    let s = scan_file("gop_30.mp4");
    let k = video_of(&s).keyframe_interval.unwrap();
    assert_eq!((k.min, k.usual, k.max), (30, 30, 30));
    assert_eq!(video_of(&s).frame_count, 250);
    let b = s.video_tracks().next().unwrap().bitrate.unwrap();
    // The file targets 200 kb/s constant. Allow for the container and the first seconds.
    assert!(b.mean_bps > 100_000.0 && b.mean_bps < 300_000.0, "{b:?}");
    assert_eq!(s.video_tracks().next().unwrap().bits_per_second.len(), 10);
}

#[test]
#[ignore = "long"]
fn scan_prores_all_intra() {
    let s = scan_file("prores422hq.mov");
    let k = video_of(&s).keyframe_interval.unwrap();
    assert_eq!((k.min, k.usual, k.max), (1, 1, 1));
}

#[test]
#[ignore = "long"]
fn scan_exact_frame_count() {
    let manifest = manifest();
    let mut checked = 0;
    for (name, entry) in manifest["files"].as_object().unwrap() {
        let Some(want) = entry["video"]["frame_count"].as_u64() else {
            continue;
        };
        let s = scan_file(name);
        assert_eq!(video_of(&s).frame_count, want, "{name}");
        assert_eq!(
            video_of(&s).frame_times.len() as u64,
            want,
            "{name}: frame times"
        );
        checked += 1;
    }
    assert!(checked >= 15, "only {checked} video files checked");
}

#[test]
#[ignore = "long"]
fn scan_vfr_fact() {
    assert_eq!(
        video_of(&scan_file("vfr.mkv")).frame_rate_type,
        Some(FrameRateType::Variable)
    );
    for name in [
        "h264_709.mp4",
        "hevc10_hdr10.mkv",
        "tc_df_2997.mov",
        "gop_30.mp4",
        "prores422hq.mov",
        "h264.avi",
    ] {
        assert_eq!(
            video_of(&scan_file(name)).frame_rate_type,
            Some(FrameRateType::Constant),
            "{name}"
        );
    }
}

#[test]
#[ignore = "long"]
fn scan_frame_numbers_match_the_burned_in_numbers() {
    let s = scan_file("h264_709.mp4");
    let times = &video_of(&s).frame_times;
    // The burn-in starts at 0 and counts frames in display order, 25 each second.
    for n in [0usize, 1, 37, 124] {
        assert_eq!(frame_number_at(times, n as f64 / 25.0 + 0.001), Some(n));
    }
}

#[test]
#[ignore = "long"]
fn scan_progress_and_cancel() {
    let file = media_dir().join("gop_30.mp4");
    let mut seen = Vec::new();
    let s = scan_packets(&ffprobe(), &file, None, &CancelToken::new(), |p| {
        seen.push(p)
    })
    .unwrap();
    assert_eq!(video_of(&s).frame_count, 250);
    assert_eq!(seen.first(), Some(&0));
    assert_eq!(seen.last(), Some(&100));
    assert!(
        seen.windows(2).all(|w| w[0] < w[1]),
        "rises each time: {seen:?}"
    );
    assert!(seen.len() >= 5, "{seen:?}");

    let cancel = CancelToken::new();
    let mut last = 0;
    let err = scan_packets(&ffprobe(), &file, None, &cancel, |p| {
        last = p;
        if p >= 50 {
            cancel.cancel();
        }
    })
    .unwrap_err();
    assert_eq!(err, ProbeError::Cancelled);
    assert!((50..100).contains(&last));
}

#[test]
fn packet_scan_range_sets_read_intervals() {
    let args = |r| -> Vec<String> {
        anyplay_probe::packet_args(Path::new("a.mov"), r)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    };
    assert!(!args(None).contains(&"-read_intervals".to_owned()));
    let with = args(Some((70.0, 80.5)));
    let at = with.iter().position(|a| a == "-read_intervals").unwrap();
    // ffprobe reads 5 s more than the range, and the scanner drops the packets past OUT.
    assert_eq!(with[at + 1], "70.000000%85.500000");
    // The input comes last, after the options.
    assert_eq!(&with[with.len() - 2..], ["-i", "a.mov"]);
}

/// A P frame past OUT comes before the B frames that belong to the range.
#[test]
#[ignore = "long"]
fn packet_scan_range_counts_the_b_frames_before_out() {
    let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let dir = std::env::temp_dir().join(format!("anyplay-range-b-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("b.mkv");
    let made = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x90:rate=25:duration=4")
        .args(["-c:v", "libx264", "-bf", "3", "-b_strategy", "0"])
        .args(["-pix_fmt", "yuv420p"])
        .arg(&file)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "ffmpeg could not make the sample");

    for frames in 17u32..=24 {
        let range = Some((1.0, 1.0 + f64::from(frames) / 25.0));
        let cancel = CancelToken::new();
        let scan =
            anyplay_probe::scan_packets_range(&ffprobe(), &file, None, range, &cancel, |_| {})
                .unwrap();
        assert_eq!(video_of(&scan).frame_count, u64::from(frames));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn range_scanner_drops_packets_outside_and_counts_progress_over_the_range() {
    let mut s = PacketScanner::for_range(10.0, 20.0);
    // The seek lands on the key frame before IN.
    s.push_line("video,0,9.000000,9.000000,0.040000,100,100,K__");
    assert_eq!(s.progress(), 0);
    s.push_line("video,0,10.000000,10.000000,0.040000,100,200,K__");
    s.push_line("video,0,15.000000,15.000000,0.040000,100,300,___");
    assert_eq!(s.progress(), 50);
    s.push_line("video,0,20.000000,20.000000,0.040000,100,400,___");
    let scan = s.finish();
    assert_eq!(scan.tracks[0].packets, 2);
}

fn video_lines(times: &[f64]) -> String {
    times
        .iter()
        .enumerate()
        .map(|(i, t)| video_line(*t, 1000, if i == 0 { "K_" } else { "__" }))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn scan_finds_a_timestamp_gap_in_a_cfr_track() {
    // 25 fps with frames 25 and 26 cut out, and one frame cut at 3.0 s.
    let mut times: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.04).collect();
    times.retain(|t| !((1.0 - 1e-9..1.08).contains(t)) && (*t - 3.0).abs() > 1e-9);
    let scan = scan_text(&video_lines(&times));
    let v = scan.track(0).unwrap().video.as_ref().unwrap();
    assert_eq!(v.gaps.len(), 2, "{:?}", v.gaps);
    assert_eq!((v.gaps[0].missing, v.gaps[1].missing), (2, 1));
    // The hole starts where the first missing frame belongs.
    assert!((v.gaps[0].time - 1.0).abs() < 1e-6, "{:?}", v.gaps[0]);
    assert!((v.gaps[1].time - 3.0).abs() < 1e-6, "{:?}", v.gaps[1]);
    assert_eq!(v.missing_frames(), 3);
    // Holes do not make the track variable.
    assert_eq!(v.frame_rate_type, Some(FrameRateType::Constant));
}

#[test]
fn a_long_pause_that_is_not_whole_frames_makes_the_track_variable() {
    let with_pause = |frames: f64| -> Vec<f64> {
        let step = 0.04;
        (0..100)
            .map(|i| f64::from(i) * step + if i >= 50 { (frames - 1.0) * step } else { 0.0 })
            .collect()
    };
    for frames in [11.5, 12.25, 12.5, 100.5] {
        let times = with_pause(frames);
        assert!(anyplay_probe::frame_gaps(&times).is_empty(), "{frames}");
        let scan = scan_text(&video_lines(&times));
        let v = scan.track(0).unwrap().video.as_ref().unwrap();
        assert_eq!(v.frame_rate_type, Some(FrameRateType::Variable));
    }
    let whole = anyplay_probe::frame_gaps(&with_pause(12.0));
    assert_eq!(whole.iter().map(|g| g.missing).collect::<Vec<_>>(), [11]);
}

/// Matroska keeps milliseconds, so the error of one gap must not add up over a long hole.
#[test]
fn a_long_hole_in_a_matroska_file_is_whole_frames() {
    for (rate, hole) in [
        (30_000.0 / 1001.0, 300u32),
        (60_000.0 / 1001.0, 600),
        (24_000.0 / 1001.0, 240),
        (25.0, 1500),
    ] {
        let times: Vec<f64> = (0..900)
            .filter(|i| *i < 200)
            .chain(200 + hole..900 + hole)
            .map(|i| (f64::from(i) / rate * 1000.0).round() / 1000.0)
            .collect();
        let gaps = anyplay_probe::frame_gaps(&times);
        let missing: Vec<u64> = gaps.iter().map(|g| g.missing).collect();
        assert_eq!(missing, [u64::from(hole)], "{rate}");
    }
}

#[test]
fn scan_reports_no_gap_in_a_clean_file() {
    let times: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.04).collect();
    let v = scan_text(&video_lines(&times));
    assert!(v.track(0).unwrap().video.as_ref().unwrap().gaps.is_empty());
    // Millisecond rounding of 30000/1001 is not a gap.
    let ms: Vec<f64> = (0..120)
        .map(|i| (f64::from(i) * 1001.0 / 30.0).round() / 1000.0)
        .collect();
    assert!(anyplay_probe::frame_gaps(&ms).is_empty());
    // A VFR track has no holes: its gaps are not whole frames.
    let mut vfr = vec![0.0];
    for g in [0.04, 0.04, 0.07, 0.04, 0.11, 0.04, 0.04, 0.04] {
        vfr.push(vfr.last().unwrap() + g);
    }
    assert!(anyplay_probe::frame_gaps(&vfr).is_empty());
    // A long gap every fourth frame is a pattern of the track, not a cut.
    let mut pattern = vec![0.0];
    for i in 0..40 {
        pattern.push(pattern.last().unwrap() + if i % 4 == 3 { 0.12 } else { 0.04 });
    }
    assert!(anyplay_probe::frame_gaps(&pattern).is_empty());
    // Too few frames to know the usual gap.
    assert!(anyplay_probe::frame_gaps(&[0.0, 1.0]).is_empty());
}

#[test]
#[ignore = "long"]
fn file_with_cut_frames_reports_missing_frames() {
    // The full ffmpeg makes the sample: the shipped one has no lavfi source or encoder.
    let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let dir = std::env::temp_dir().join(format!("anyplay-cut-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cut.mkv");
    // 4 s at 25 fps. Frames 25 and 26 and frame 60 are cut out. Passthrough keeps the times of
    // the frames that stay, so the file has holes where the cut frames were.
    let made = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x90:rate=25:duration=4")
        .args(["-vf", "select='not(between(n,25,26)+eq(n,60))'"])
        .args(["-fps_mode", "passthrough", "-pix_fmt", "yuv420p"])
        .arg(&file)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "ffmpeg could not make the sample");

    let scan = scan_packets(&ffprobe(), &file, None, &CancelToken::new(), |_| {}).unwrap();
    let v = video_of(&scan);
    assert_eq!(v.frame_count, 97);
    assert_eq!(v.gaps.len(), 2, "{:?}", v.gaps);
    assert_eq!((v.gaps[0].missing, v.gaps[1].missing), (2, 1));
    assert!((v.gaps[0].time - 1.0).abs() < 0.005, "{:?}", v.gaps[0]);
    assert!((v.gaps[1].time - 2.4).abs() < 0.005, "{:?}", v.gaps[1]);
    assert_eq!(v.missing_frames(), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn one_packet_with_a_wrong_time_does_not_fill_the_memory() {
    let mut text = String::new();
    for i in 0..10 {
        text += &video_line(f64::from(i) / 25.0, 1000, "K__");
        text.push('\n');
    }
    text += &video_line(40_000_000.0, 1000, "K__");
    let scan = scan_text(&text);
    // 40 000 000 s is 463 days. The series holds one value for each second.
    let seconds = scan.tracks[0].bits_per_second.len();
    assert!(seconds < 1_000_000, "{seconds} values for 11 packets");
    // The wrong time does not set the mean bit rate either: 11 packets of 1000 bytes in 0.4 s.
    let mean = scan.tracks[0].bitrate.unwrap().mean_bps;
    assert!((mean - 220_000.0).abs() < 1.0, "{mean}");
}

#[test]
fn packets_that_an_edit_list_discards_are_not_frames() {
    // ffprobe marks a packet before the edit list with D. The decoder needs it and drops it.
    let mut text = String::new();
    for i in 0..15 {
        text += &video_line(f64::from(i) / 25.0 - 0.6, 1000, "_D_");
        text.push('\n');
    }
    for i in 0..85 {
        text += &video_line(f64::from(i) / 25.0, 1000, "___");
        text.push('\n');
    }
    let scan = scan_text(&text);
    let v = video_of(&scan);
    assert_eq!(v.frame_count, 85);
    assert_eq!(frame_number_at(&v.frame_times, 0.0), Some(0));
}

#[cfg(unix)]
mod common;

#[cfg(unix)]
fn failing_tool(dir: &Path) -> PathBuf {
    common::failing(dir)
}

#[cfg(windows)]
fn failing_tool(dir: &Path) -> PathBuf {
    let p = dir.join("failing_ffprobe.cmd");
    std::fs::write(&p, "@echo off\r\necho boom 1>&2\r\nexit /b 3\r\n").unwrap();
    p
}

#[test]
fn scan_with_a_failing_tool_is_an_error_and_not_an_empty_result() {
    let dir = std::env::temp_dir().join(format!("anyplay-scan-failing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("input.bin");
    std::fs::write(&file, b"x").unwrap();
    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    let result = scan_packets(&failing_tool(&dir), &file, None, &cancel, |p| seen.push(p));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        result.unwrap_err(),
        ProbeError::Failed {
            code: Some(3),
            stderr: Some("boom".into())
        }
    );
    assert!(!seen.contains(&100), "{seen:?}");
}

#[test]
fn scan_uses_the_one_time_that_a_packet_has() {
    // AVI gives decode times only.
    let avi = scan_text("video,0,N/A,0.000000,0.04,100,0,K__\nvideo,0,N/A,0.040000,0.04,100,0,___");
    let v = avi.track(0).unwrap().video.as_ref().unwrap();
    assert_eq!(
        (v.frame_times.as_slice(), v.untimed_frames),
        (&[0.0, 0.04][..], 0)
    );
    // A packet with no decode time still counts in its own second of the bit rate graph.
    let text = "video,0,0.000000,N/A,0.04,100,0,K__\nvideo,0,1.000000,N/A,0.04,200,0,___";
    assert_eq!(
        scan_text(text).track(0).unwrap().bits_per_second,
        [800, 1600]
    );
}

/// A header with one video track at 25 fps.
fn header(frames: u32) -> anyplay_probe::MediaInfo {
    let secs = f64::from(frames) / 25.0;
    anyplay_probe::parse_ffprobe(&format!(
        r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","nb_frames":"{frames}","duration":"{secs}"}}],
        "format":{{"format_name":"mov,mp4","start_time":"0.0","duration":"{secs}"}}}}"#
    ))
    .unwrap()
}

#[test]
fn media_that_ends_before_the_header_says_has_missing_frames() {
    let times: Vec<f64> = (0..100).map(|i| f64::from(i) / 25.0).collect();
    let mut scan = scan_text(&video_lines(&times));
    scan.add_cut_ends(&header(250));
    let gaps = &video_of(&scan).gaps;
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert_eq!(gaps[0].missing, 150);
    assert!((gaps[0].time - 4.0).abs() < 1e-6, "{gaps:?}");
}

#[test]
fn a_whole_file_has_no_cut_end() {
    let times: Vec<f64> = (0..100).map(|i| f64::from(i) / 25.0).collect();
    let mut scan = scan_text(&video_lines(&times));
    scan.add_cut_ends(&header(100));
    assert!(video_of(&scan).gaps.is_empty());
    // An edit list leaves out frames that the header counts, and shortens the duration.
    let mut edited = header(250);
    edited.tracks[0].duration_secs = Some(4.0);
    scan.add_cut_ends(&edited);
    assert!(video_of(&scan).gaps.is_empty());
    // Matroska gives no frame count: the sound can be longer than the picture.
    let mut no_count = header(250);
    no_count.tracks[0].nb_frames = None;
    scan.add_cut_ends(&no_count);
    assert!(video_of(&scan).gaps.is_empty());
    // One frame, as cover art has.
    let mut one = scan_text(&video_lines(&[0.0]));
    one.add_cut_ends(&header(250));
    assert!(video_of(&one).gaps.is_empty());
}

#[test]
fn the_mean_rate_of_a_file_counts_its_whole_length() {
    // 100 s of video at 5 Mb/s, and 10 s of audio at 1.5 Mb/s from second 50.
    let mut text = String::new();
    for s in 0..100 {
        text += &format!("video,0,{s}.0,{s}.0,1.0,625000,0,K__\n");
    }
    for s in 50..60 {
        text += &format!("audio,1,{s}.0,{s}.0,1.0,187500,0,K__\n");
    }
    assert_eq!(scan_text(&text).mean_bps, Some(5.15e6));
    // A track that starts later than the others makes the file longer.
    let text = "video,0,0.0,0.0,1.0,1000,0,K__\naudio,1,3.0,3.0,1.0,1000,0,K__\n";
    assert_eq!(scan_text(text).mean_bps, Some(4000.0));
    assert_eq!(scan_text("").mean_bps, None);
}
