//! Long tests: they run the real ffmpeg on generated media (`cargo xtask gen-media`).
//! ffmpeg comes from `ANYPLAY_FFMPEG`, else the bundled build, else `ffmpeg` on PATH.

use anyplay_jobs::{CancelToken, live_children};
use anyplay_meters::graph::AudioTrack;
use anyplay_meters::parse::LoudnessSource;
use anyplay_meters::scan::{ScanOutcome, ScanRequest, run_loudness_scan};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// `live_children` counts the whole process, so the tests take turns.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn media(name: &str) -> PathBuf {
    let p = root().join("target/test-media").join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media`",
        p.display()
    );
    p
}

fn ffmpeg() -> PathBuf {
    if let Some(p) = std::env::var_os("ANYPLAY_FFMPEG") {
        return p.into();
    }
    let bundled = root().join("target/deps/macos-arm64/bin/ffmpeg");
    // The bundled build must have the filters of the scan.
    if bundled.exists() && has_filters(&bundled) {
        return bundled;
    }
    "ffmpeg".into()
}

/// The full ffmpeg for fixtures and reference values. The bundled build has no lavfi sources and
/// no video decoders, so it cannot make a clip or read the video track of an MXF file.
fn reference_ffmpeg() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

fn has_filters(ffmpeg: &Path) -> bool {
    Command::new(ffmpeg)
        .args(["-hide_banner", "-filters"])
        .output()
        .is_ok_and(|o| {
            let t = String::from_utf8_lossy(&o.stdout);
            [
                "asplit",
                "asetnsamples",
                "ebur128",
                "astats",
                "amerge",
                "apad",
                "channelmap",
            ]
            .iter()
            .all(|f| t.contains(&format!(" {f} ")))
        })
}

fn track(aid: u32, channels: u32, standard_layout: bool) -> AudioTrack {
    AudioTrack {
        aid,
        channels,
        standard_layout,
    }
}

fn request(file: PathBuf, tracks: Vec<AudioTrack>, duration_s: f64) -> ScanRequest {
    ScanRequest {
        ffmpeg: ffmpeg(),
        file,
        tracks,
        sample_rate: Some(48_000),
        duration_s,
        pair: None,
        input_args: vec![],
        range: None,
    }
}

fn scan(req: &ScanRequest) -> anyplay_meters::scan::LoudnessScan {
    match run_loudness_scan(req, &CancelToken::new(), |_| {}).expect("scan failed") {
        ScanOutcome::Done(s) => s,
        other => panic!("unexpected {other:?}"),
    }
}

fn reference(name: &str) -> (f64, f64) {
    let text = std::fs::read_to_string(root().join("target/test-media/manifest.json")).unwrap();
    let m: serde_json::Value = serde_json::from_str(&text).unwrap();
    let r = &m["files"][name]["reference"][0];
    (
        r["integrated_lufs"].as_f64().unwrap(),
        r["true_peak_dbtp"].as_f64().unwrap(),
    )
}

#[test]
#[ignore = "long"]
fn scan_integrated_matches_reference() {
    let _lock = serial();
    for (name, channels) in [("sine_m20_stereo.mov", 2), ("surround_51.mov", 6)] {
        let s = scan(&request(media(name), vec![track(1, channels, true)], 10.0));
        let (lufs, tp) = reference(name);
        assert_eq!(s.sources.len(), 1, "{name}");
        let got = s.sources[0];
        assert_eq!(got.source, LoudnessSource::Track(0));
        assert!(
            (f64::from(got.integrated_lufs) - lufs).abs() <= 0.1,
            "{name} I {} vs {lufs}",
            got.integrated_lufs
        );
        assert!(
            (f64::from(got.true_peak_dbtp) - tp).abs() <= 0.1,
            "{name} TP {} vs {tp}",
            got.true_peak_dbtp
        );
        assert_eq!(s.channels.len(), channels as usize);
        assert!(s.channels.iter().all(|c| c.has_signal));
    }
    assert_eq!(live_children(), 0);
}

#[test]
#[ignore = "long"]
fn scan_finds_silent_channel() {
    let _lock = serial();
    let tracks = (1..=16).map(|a| track(a, 1, false)).collect();
    let s = scan(&request(media("mono16_one_silent.mxf"), tracks, 10.0));
    assert_eq!(s.channels.len(), 16);
    let silent: Vec<usize> = s
        .channels
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.has_signal)
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(silent, vec![7]);
    // Peaks match the generator: channel 1 at -40 dBFS, channel 16 at -10 dBFS.
    assert!((s.channels[0].peak_db + 40.0).abs() < 0.1);
    assert!((s.channels[15].peak_db + 10.0).abs() < 0.1);
    // Mono tracks have no loudness source of their own.
    assert!(s.sources.is_empty());
    assert!(s.clips.is_empty());
}

#[test]
#[ignore = "long"]
fn scan_finds_clip_times() {
    let _lock = serial();
    let s = scan(&request(
        media("clipped.mov"),
        vec![track(1, 1, false)],
        10.0,
    ));
    assert!(!s.clips.is_empty());
    assert!(s.channels[0].peak_db >= -0.1);
    // The whole file is clipped, so the runs cover it and none leaves it.
    assert!(
        s.clips
            .iter()
            .all(|c| c.channel == 1 && c.start_s >= 0.0 && c.end_s <= 10.3 && c.end_s > c.start_s)
    );
    assert!(s.clips[0].start_s < 0.2);

    // A clip in the middle of a quiet file gives one run inside the clipped second.
    let dir = std::env::temp_dir().join(format!("anyplay-scan-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("partial_clip.wav");
    let ok = Command::new(reference_ffmpeg())
        .args([
            "-nostdin",
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("sine=f=1000:d=6:r=48000,volume=24dB:enable='between(t,2,3)'")
        .args(["-c:a", "pcm_s16le"])
        .arg(&file)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let s = scan(&request(file, vec![track(1, 1, false)], 6.0));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(s.clips.len(), 1, "{:?}", s.clips);
    let c = s.clips[0];
    assert!(c.start_s >= 1.9 && c.start_s <= 2.2, "{c:?}");
    assert!(c.end_s >= 2.8 && c.end_s <= 3.2, "{c:?}");
    assert!(!s.clips_truncated);
}

/// One 16-channel track with no layout: the source is the pair, not the whole track.
#[test]
#[ignore = "long"]
fn scan_unnamed_track_measures_the_pair() {
    let _lock = serial();
    let mut req = request(
        media("multichannel_16.mov"),
        vec![track(1, 16, false)],
        10.0,
    );
    req.pair = Some((3, 4));
    let s = scan(&req);
    assert_eq!(s.sources.len(), 1);
    assert_eq!(s.sources[0].source, LoudnessSource::Pair);
    let out = Command::new(reference_ffmpeg())
        .args(["-nostdin", "-hide_banner", "-nostats", "-vn", "-i"])
        .arg(media("multichannel_16.mov"))
        .args([
            "-af",
            "pan=stereo|c0=c2|c1=c3,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().unwrap();
    let find = |key: &str| -> f64 {
        let l = summary
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("{key} in {summary}"));
        l.split_whitespace().nth(1).unwrap().parse().unwrap()
    };
    let (i, tp) = (find("I:"), find("Peak:"));
    assert!(
        (f64::from(s.sources[0].integrated_lufs) - i).abs() <= 0.1,
        "{} vs {i}",
        s.sources[0].integrated_lufs
    );
    // The metadata text has 3 decimals of linear, which is a coarse step at -31 dBTP.
    let step = 20.0 * (1.0 + 0.0005 / 10f64.powf(tp / 20.0)).log10();
    assert!(
        (f64::from(s.sources[0].true_peak_dbtp) - tp).abs() <= 0.1 + step,
        "{} vs {tp}",
        s.sources[0].true_peak_dbtp
    );
}

#[test]
#[ignore = "long"]
fn scan_pair_loudness_matches_direct_measurement() {
    let _lock = serial();
    let tracks: Vec<_> = (1..=16).map(|a| track(a, 1, false)).collect();
    let mut req = request(media("mono16_one_silent.mxf"), tracks, 10.0);
    req.pair = Some((15, 16));
    let s = scan(&req);
    assert_eq!(s.sources.len(), 1);
    assert_eq!(s.sources[0].source, LoudnessSource::Pair);
    // Channels 15 and 16 are -12 and -10 dBFS sines. The manifest has each track alone, so measure
    // the pair directly with a separate ffmpeg run.
    let out = Command::new(reference_ffmpeg())
        .args(["-nostdin", "-hide_banner", "-nostats", "-vn", "-i"])
        .arg(media("mono16_one_silent.mxf"))
        .args([
            "-filter_complex",
            "[0:a:14][0:a:15]amerge=inputs=2,pan=stereo|c0=c0|c1=c1,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().unwrap();
    let find = |key: &str| -> f64 {
        let l = summary
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("{key} in {summary}"));
        l.split_whitespace().nth(1).unwrap().parse().unwrap()
    };
    let (i, tp) = (find("I:"), find("Peak:"));
    assert!(
        (f64::from(s.sources[0].integrated_lufs) - i).abs() <= 0.1,
        "{} vs {i}",
        s.sources[0].integrated_lufs
    );
    assert!(
        (f64::from(s.sources[0].true_peak_dbtp) - tp).abs() <= 0.1,
        "{} vs {tp}",
        s.sources[0].true_peak_dbtp
    );
    // A pair inside one stereo track selects the track and adds no pair source.
    let mut req = request(media("sine_m20_stereo.mov"), vec![track(1, 2, true)], 10.0);
    req.pair = Some((1, 2));
    let s = scan(&req);
    assert_eq!(s.sources.len(), 1);
    assert_eq!(s.sources[0].source, LoudnessSource::Track(0));
}

#[test]
#[ignore = "long"]
fn scan_reports_progress_and_caps_channels() {
    let _lock = serial();
    let mut seen = vec![];
    let req = request(media("ch32.mov"), vec![track(1, 32, false)], 10.0);
    let out = run_loudness_scan(&req, &CancelToken::new(), |p| seen.push(p)).unwrap();
    assert!(
        matches!(out, ScanOutcome::Done(ref s) if s.channels.len() == 32 && s.channels_not_shown == 0)
    );
    assert!(seen.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(*seen.last().unwrap(), 1.0);
}

#[test]
#[ignore = "long"]
fn scan_cancel() {
    let _lock = serial();
    let mut req = request(media("ch32.mov"), vec![track(1, 32, false)], 10.0);
    // Real time pacing, so that the scan is still running when the cancel comes.
    req.input_args = vec!["-re".into()];
    let cancel = CancelToken::new();
    let mut cancelled_at = None;
    let t = Instant::now();
    let out = run_loudness_scan(&req, &cancel, |p| {
        if cancelled_at.is_none() && p > 0.0 {
            cancelled_at = Some(Instant::now());
            cancel.cancel();
        }
    })
    .unwrap();
    assert_eq!(out, ScanOutcome::Cancelled);
    let ended = cancelled_at
        .expect("progress came before the end")
        .elapsed();
    assert!(ended < Duration::from_millis(200), "{ended:?}");
    assert!(t.elapsed() < Duration::from_secs(5));
    assert_eq!(live_children(), 0);
}

#[test]
fn range_input_args_seek_then_limit() {
    let args: Vec<String> = anyplay_meters::scan::range_input_args((70.0, 80.5))
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, ["-ss", "70.000000", "-t", "10.500000"]);
}

#[test]
#[ignore = "long"]
fn audio_over_time_matches_the_scan_totals() {
    let _lock = serial();
    let s = scan(&request(
        media("surround_51.mov"),
        vec![track(1, 6, true)],
        10.0,
    ));
    assert_eq!(
        s.series.peaks.len(),
        s.channels.len(),
        "a series for each channel"
    );
    for (series, total) in s.series.peaks.iter().zip(&s.channels) {
        let highest = series
            .values
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (highest - total.peak_db).abs() < 0.01,
            "series peak {highest} vs total {}",
            total.peak_db
        );
        assert!(series.step_s > 0.0 && series.values.len() >= 90);
    }
    let (source, momentary) = &s.series.momentary[0];
    assert_eq!(*source, LoudnessSource::Track(0));
    let top = momentary
        .values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    // The loudest momentary value is at or above the whole-file value.
    assert!(top >= s.sources[0].integrated_lufs - 0.5, "{top}");
    assert_eq!(live_children(), 0);
}

/// A file that the full ffmpeg makes, in its own folder.
fn made(name: &str, args: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anyplay-made-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(name);
    let ok = Command::new(reference_ffmpeg())
        .args(["-nostdin", "-hide_banner", "-v", "error", "-y"])
        .args(args)
        .arg(&file)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg could not make {name}");
    file
}

#[test]
#[ignore = "long"]
fn scan_of_a_track_with_more_than_32_channels_gives_the_first_32() {
    let _lock = serial();
    let mix = format!(
        "sine=duration=1:sample_rate=48000,pan=33C|{}",
        (0..33)
            .map(|c| format!("c{c}=c0"))
            .collect::<Vec<_>>()
            .join("|")
    );
    let file = made(
        "ch33.wav",
        &["-f", "lavfi", "-i", &mix, "-c:a", "pcm_s16le"],
    );
    let s = scan(&request(file, vec![track(1, 33, false)], 1.0));
    assert_eq!(s.channels.len(), 32);
    assert!(s.channels.iter().all(|c| c.has_signal));
}

/// Two camera layouts: mono tracks tagged with their speaker, and a mono track before a stereo one.
#[test]
#[ignore = "long"]
fn scan_keeps_the_track_order_whatever_the_speaker_names() {
    let _lock = serial();
    // Each track has its own level, 10 dB apart, so a swap shows.
    let tone = |db: u32, layout: &str| {
        let sides = if layout == "stereo" {
            "c0=c0|c1=c0"
        } else {
            "c0=c0"
        };
        // The sine source has a peak of 1/8.
        format!("sine=duration=2:sample_rate=48000,volume=8,volume=-{db}dB,pan={layout}|{sides}")
    };
    let make = |name: &str, layouts: &[&str]| {
        let graph: Vec<String> = layouts
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}[t{i}]", tone(10 * (i as u32 + 1), l)))
            .collect();
        let graph = graph.join(";");
        let maps: Vec<String> = (0..layouts.len()).map(|i| format!("[t{i}]")).collect();
        let mut args = vec!["-filter_complex", graph.as_str()];
        for m in &maps {
            args.extend(["-map", m.as_str()]);
        }
        args.extend(["-c:a", "pcm_s16le"]);
        made(name, &args)
    };
    let peaks = |file, tracks| -> Vec<i32> {
        scan(&request(file, tracks, 2.0))
            .channels
            .iter()
            .map(|c| c.peak_db.round() as i32)
            .collect()
    };
    let file = make("speakers.mov", &["FC", "FR", "FL"]);
    let mono = (1..=3).map(|a| track(a, 1, false)).collect();
    assert_eq!(peaks(file, mono), [-10, -20, -30]);
    let file = make("mono_first.mov", &["mono", "stereo"]);
    let mixed = vec![track(1, 1, false), track(2, 2, true)];
    assert_eq!(peaks(file, mixed), [-10, -20, -20]);
}

#[test]
#[ignore = "long"]
fn peak_series_keeps_its_time_after_a_hole_in_the_audio() {
    let _lock = serial();
    // The sound from 2 s to 5 s is not in the file. The loud part starts at 7 s.
    let file = made(
        "hole.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='if(lt(t,7),0.01,0.99)*sin(2*PI*440*t)':d=8:s=48000,pan=stereo|c0=c0|c1=c0",
            "-af",
            "aselect='not(between(t,2,5))'",
            "-c:a",
            "pcm_s16le",
        ],
    );
    let s = scan(&request(file, vec![track(1, 2, true)], 8.0));
    let first_over = |p: &anyplay_meters::scan::Series, limit: f32| {
        let i = p.values.iter().position(|v| *v > limit).expect("loud part");
        p.start_s + i as f64 * p.step_s
    };
    let peak = first_over(&s.series.peaks[0], -1.0);
    assert!((peak - 7.0).abs() < 0.3, "the peak is at {peak:.2} s");
    // The momentary value looks back 0.4 s.
    let loudness = first_over(&s.series.momentary[0].1, -12.0);
    assert!(
        (loudness - 7.2).abs() < 0.3,
        "the loudness is at {loudness:.2} s"
    );
}

/// A quiet tone on track 1 and, on track 2, a tone that clips from `at` to `at` + 0.5 s.
fn two_tracks(name: &str, first_s: u32, second_s: u32, at: f64, second_starts_s: u32) -> PathBuf {
    let quiet = format!("sine=duration={first_s}:sample_rate=48000");
    let clip = format!(
        "sine=duration={second_s}:sample_rate=48000,volume=24dB:enable='between(t,{at},{})'",
        at + 0.5
    );
    let late = second_starts_s.to_string();
    made(
        name,
        &[
            "-f",
            "lavfi",
            "-i",
            &quiet,
            "-itsoffset",
            &late,
            "-f",
            "lavfi",
            "-i",
            &clip,
            "-map",
            "0",
            "-map",
            "1",
            "-c:a",
            "pcm_s16le",
        ],
    )
}

fn assert_one_clip(s: &anyplay_meters::scan::LoudnessScan, channel: u32, start_s: f64) {
    assert_eq!(s.clips.len(), 1, "{:?}", s.clips);
    let c = s.clips[0];
    assert_eq!(c.channel, channel);
    assert!((c.start_s - start_s).abs() < 0.15, "{c:?}");
    assert!((c.end_s - start_s - 0.5).abs() < 0.25, "{c:?}");
}

#[test]
#[ignore = "long"]
fn scan_reads_the_longer_track_to_its_end() {
    let _lock = serial();
    let file = two_tracks("short_first.mov", 2, 6, 5.0, 0);
    let mut req = request(file, vec![track(1, 1, false), track(2, 1, false)], 6.0);
    req.pair = Some((1, 2));
    let mut seen = vec![];
    let ScanOutcome::Done(s) =
        run_loudness_scan(&req, &CancelToken::new(), |p| seen.push(p)).unwrap()
    else {
        panic!("not done")
    };
    assert_one_clip(&s, 2, 5.0);
    // The padding ends with the file.
    for p in &s.series.peaks {
        let end = p.start_s + p.step_s * p.values.len() as f64;
        assert!((end - 6.0).abs() < 0.15, "the series ends at {end}");
    }
    assert_eq!(s.sources[0].source, LoudnessSource::Pair);
    assert!(seen.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(live_children(), 0);

    // From 3 s the first track has no sound at all.
    req.range = Some((3.0, 6.0));
    req.duration_s = 3.0;
    let s = scan(&req);
    assert_one_clip(&s, 2, 5.0);
    assert!(!s.channels[0].has_signal);

    // A header length below the real one must not cut the longest common part.
    req.range = None;
    req.duration_s = 1.0;
    let end = |s: &anyplay_meters::scan::LoudnessScan| {
        let p = &s.series.peaks[0];
        p.start_s + p.step_s * p.values.len() as f64
    };
    assert!((end(&scan(&req)) - 2.0).abs() < 0.15);
    // With no length in the header there is no padding, and the scan ends.
    req.duration_s = 0.0;
    assert!((end(&scan(&req)) - 2.0).abs() < 0.15);
}

#[test]
#[ignore = "long"]
fn scan_puts_a_late_track_at_its_time() {
    let _lock = serial();
    let file = two_tracks("late_second.mkv", 6, 3, 1.0, 3);
    let mut req = request(file, vec![track(1, 1, false), track(2, 1, false)], 6.0);
    assert_one_clip(&scan(&req), 2, 4.0);
    req.range = Some((2.0, 6.0));
    req.duration_s = 4.0;
    assert_one_clip(&scan(&req), 2, 4.0);

    // The range ends before the track starts. Many runs, because FFmpeg 9.1 has a race here.
    req.range = Some((1.0, 3.0));
    req.duration_s = 2.0;
    for _ in 0..40 {
        let s = scan(&req);
        assert!(s.channels[0].has_signal && !s.channels[1].has_signal);
    }
}

/// FFmpeg remixes a named layout such as 4.0 when `pan` gives its channels other names.
#[test]
#[ignore = "long"]
fn scan_padding_keeps_each_channel_of_each_layout() {
    let _lock = serial();
    let tone = |s: u32, layout: &str, n: u32, first_db: u32| {
        let c: Vec<String> = (0..n)
            .map(|i| {
                let gain = 10f64.powf(-f64::from(first_db + 3 * i) / 20.0);
                format!("c{i}={gain:.6}*c0")
            })
            .collect();
        // The sine source has a peak of 1/8.
        format!(
            "sine=duration={s}:sample_rate=48000,volume=8,pan={layout}|{}",
            c.join("|")
        )
    };
    let graph = format!(
        "{}[a];{}[b];{}[c]",
        tone(1, "stereo", 2, 3),
        tone(2, "5.1(side)", 6, 9),
        tone(3, "4.0", 4, 27)
    );
    let file = made(
        "layouts.mov",
        &[
            "-filter_complex",
            &graph,
            "-map",
            "[a]",
            "-map",
            "[b]",
            "-map",
            "[c]",
            "-c:a",
            "pcm_s24le",
        ],
    );
    let tracks = vec![track(1, 2, true), track(2, 6, true), track(3, 4, true)];
    let s = scan(&request(file, tracks, 3.0));
    let got: Vec<i32> = s
        .channels
        .iter()
        .map(|c| c.peak_db.round() as i32)
        .collect();
    let want: Vec<i32> = (1..=12).map(|i| -3 * i).collect();
    assert_eq!(got, want);
    assert_eq!(s.sources.len(), 3);
}

/// Only the range is read, and every time in the result is a time of the file.
#[test]
#[ignore = "long"]
fn scan_of_a_range_gives_file_times() {
    let _lock = serial();
    let dir = std::env::temp_dir().join(format!("anyplay-scan-range-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("clip_2_to_3.wav");
    let ok = Command::new(reference_ffmpeg())
        .args(["-nostdin", "-hide_banner", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg("sine=f=1000:d=6:r=48000,volume=24dB:enable='between(t,2,3)'")
        .args(["-ac", "2", "-c:a", "pcm_s16le"])
        .arg(&file)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let mut req = request(file, vec![track(1, 2, true)], 1.0);
    req.range = Some((1.5, 5.0));
    let mut seen = vec![];
    let out = run_loudness_scan(&req, &CancelToken::new(), |p| seen.push(p)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let ScanOutcome::Done(s) = out else {
        panic!("{out:?}")
    };
    // The duration above is too short on purpose: progress stays at 1.
    assert!(seen.iter().all(|p| (0.0..=1.0).contains(p)), "{seen:?}");
    // One run for each channel. A measuring frame is 0.1 s.
    assert_eq!(s.clips.len(), 2, "{:?}", s.clips);
    for c in &s.clips {
        assert!((c.start_s - 2.0).abs() <= 0.11, "{c:?}");
        assert!((c.end_s - 3.0).abs() <= 0.11, "{c:?}");
    }
    let peaks = &s.series.peaks[0];
    assert!((peaks.start_s - 1.5).abs() <= 0.01, "{}", peaks.start_s);
    let length = peaks.step_s * peaks.values.len() as f64;
    assert!((length - 3.5).abs() <= 0.11, "{length}");
    assert!(peaks.at(1.7).unwrap() < -10.0 && peaks.at(3.3).unwrap() < -10.0);
    assert!(peaks.at(2.5).unwrap() >= -0.1);
    // Momentary covers the last 400 ms, so it is loud at the end of the clip and not before it.
    let (_, momentary) = &s.series.momentary[0];
    assert!(momentary.at(2.9).unwrap() > momentary.at(1.95).unwrap() + 10.0);
}

#[test]
#[ignore = "long"]
fn peak_series_has_a_step_of_100_ms_at_8_khz() {
    let _lock = serial();
    let dir = std::env::temp_dir().join(format!("anyplay-peak-step-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("8k.wav");
    let made = Command::new(reference_ffmpeg())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=frequency=440:sample_rate=8000:duration=3")
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success());
    let mut req = request(file, vec![track(1, 1, false)], 3.0);
    req.sample_rate = Some(8000);
    let s = scan(&req);
    std::fs::remove_dir_all(&dir).unwrap();
    let peaks = &s.series.peaks[0];
    assert!((peaks.step_s - 0.1).abs() < 1e-6, "{}", peaks.step_s);
    assert_eq!(peaks.values.len(), 30);
}
