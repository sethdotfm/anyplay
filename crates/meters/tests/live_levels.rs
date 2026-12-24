//! Long tests: a generated mono tone goes through the graph strings of a live microphone and
//! the readings must match the level that was put in. The input is a `lavfi` sine in each sample
//! format that a capture device delivers, so a scale or format error in the graph shows here.
//! They use the full ffmpeg (`ANYPLAY_REF_FFMPEG`, else `ffmpeg` on PATH) and bound every run.

use anyplay_meters::graph::{
    AudioTrack, Monitor, TapTarget, TapTargets, af_string, build_lavfi_complex,
};
use anyplay_meters::parse::TapParser;
use std::path::{Path, PathBuf};
use std::process::Command;

fn ffmpeg() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live-levels");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// The `volume` that takes ffmpeg's `sine` (peak 0.125, -18.06 dBFS) to a peak of `db`.
fn gain(db: f64) -> f64 {
    db - 20.0 * 0.125f64.log10()
}

#[derive(Debug)]
struct Reading {
    peak_db: f32,
    true_peak_dbtp: f32,
    momentary: f32,
    integrated: f32,
}

/// The sine is `db` dBFS at its peak, in `format`, mono, `rate` Hz, 4 s long.
fn live_reading(tag: &str, db: f64, format: &str, rate: u32) -> Reading {
    let levels = scratch(&format!("{tag}-levels.txt"));
    let loudness = scratch(&format!("{tag}-loudness.txt"));
    let track = AudioTrack {
        aid: 1,
        channels: 1,
        standard_layout: false,
    };
    let targets = TapTargets {
        levels: TapTarget::Path(levels.display().to_string()),
        tracks: Vec::new(),
    };
    let tap = build_lavfi_complex(&[track], &targets).expect("graph");
    // The mpv pad becomes the first input of ffmpeg. The monitor branch is the one the live
    // session sets with `af`, and it carries the loudness.
    let af = af_string(
        &Monitor::default_for(1),
        1,
        Some(&TapTarget::Path(loudness.display().to_string())),
    );
    let inner = af
        .strip_prefix("lavfi=[")
        .and_then(|s| s.strip_suffix(']'))
        .expect("lavfi af")
        // mpv runs the measuring and the mix as two filters in a row.
        .replace("],lavfi=[", ",");
    let graph = format!(
        "{};[ao]{inner}[out]",
        tap.lavfi_complex.replace("[aid1]", "[0:a]")
    );
    let input = format!(
        "sine=frequency=1000:sample_rate={rate}:duration=4,volume={}dB,aformat=sample_fmts={format}:channel_layouts=mono",
        gain(db)
    );
    let out = Command::new(ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg(&input)
        .arg("-filter_complex")
        .arg(&graph)
        .args(["-map", "[out]", "-t", "4", "-f", "null", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "{tag}: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut peak = f32::NEG_INFINITY;
    let mut p = TapParser::new();
    let text = std::fs::read(&levels).expect("levels file");
    p.feed(&text, |f| peak = peak.max(f.channels()[0].peak_db));
    p.finish(|f| peak = peak.max(f.channels()[0].peak_db));

    let (mut tp, mut m, mut i) = (f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut p = TapParser::new();
    let text = std::fs::read(&loudness).expect("loudness file");
    let mut take = |f: &anyplay_meters::parse::TapFrame| {
        if let Some(l) = f.loudness {
            tp = tp.max(f.channels()[0].peak_db);
            m = l.momentary_lufs;
            i = l.integrated_lufs;
        }
    };
    p.feed(&text, &mut take);
    p.finish(&mut take);
    Reading {
        peak_db: peak,
        true_peak_dbtp: tp,
        momentary: m,
        integrated: i,
    }
}

const FORMATS: &[&str] = &["s16", "s32", "flt", "dbl", "fltp"];

#[test]
#[ignore = "long"]
fn live_mono_sine_reads_its_true_level() {
    for format in FORMATS {
        for rate in [44_100, 48_000] {
            let r = live_reading(&format!("true-{format}-{rate}"), -20.0, format, rate);
            let tag = format!("{format} {rate} {r:?}");
            // SPEC 14 allows 0.1. The errors are under 0.01, and one step of the true peak text
            // (3 decimals, linear) is 0.09 dB here, so rounding adds 0.04 at most.
            assert!((r.peak_db + 20.0).abs() <= 0.1, "peak {tag}");
            assert!((r.true_peak_dbtp + 20.0).abs() <= 0.1, "true peak {tag}");
            // A mono source plays on both outputs, so its loudness is that of a stereo pair
            // with equal channels. A 1 kHz tone gets +0.7 dB from the K filter.
            assert!((r.momentary + 20.0).abs() <= 0.1, "momentary {tag}");
            assert!((r.integrated + 20.0).abs() <= 0.1, "integrated {tag}");
        }
    }
}

#[test]
#[ignore = "long"]
fn live_true_peak_is_never_above_the_clip_level() {
    for db in [-40.0, -20.0, -6.0, -1.0] {
        let r = live_reading(&format!("tp-{db}"), db, "flt", 48_000);
        // The true peak of a tone may pass the sample peak by a fraction of a dB, never by more.
        assert!(
            r.true_peak_dbtp <= r.peak_db + 0.5,
            "{db}: true peak {} over clip level {}",
            r.true_peak_dbtp,
            r.peak_db
        );
        assert!(r.peak_db < 0.0 && r.true_peak_dbtp < 0.0, "{db}: {r:?}");
        // On both outputs a 1 kHz tone has the loudness of its peak level, so a quiet source never
        // reads loud.
        assert!((r.integrated - r.peak_db).abs() <= 0.1, "{db}: {r:?}");
    }
}

/// The integrated loudness of a stereo pair of equal tones, from ffmpeg's own `ebur128` summary.
fn reference_lufs(db: f64) -> f64 {
    let input = format!(
        "sine=frequency=1000:sample_rate=48000:duration=4,volume={}dB",
        gain(db)
    );
    let out = Command::new(ffmpeg())
        .args(["-hide_banner", "-nostats", "-f", "lavfi", "-i"])
        .arg(&input)
        .args([
            "-af",
            "pan=stereo|c0=c0|c1=c0,ebur128",
            "-t",
            "4",
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("ffmpeg runs");
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().expect("summary");
    let line = summary
        .lines()
        .find(|l| l.trim_start().starts_with("I:"))
        .expect("I line");
    line.split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .expect("I value")
}

#[test]
#[ignore = "long"]
fn live_loudness_matches_a_reference_tone() {
    for db in [-30.0, -20.0, -10.0] {
        let want = reference_lufs(db);
        let r = live_reading(&format!("ref-{db}"), db, "flt", 48_000);
        assert!(
            (f64::from(r.integrated) - want).abs() <= 0.1,
            "{db}: {} against reference {want}",
            r.integrated
        );
    }
}
