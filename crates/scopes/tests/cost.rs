//! The cost of one scope update for a UHD frame: the reduction and the binning. It is the part
//! of the 4K playback budget that this crate owns. The frame rate with a live player is read on
//! a Mac with `cargo xtask bench`.

use anyplay_scopes::*;
use std::io::Write;
use std::time::Instant;

const W: usize = 3840;
const H: usize = 2160;
/// SPEC 11: a scope update takes at most this many ms for a UHD frame, so 60 fps playback has
/// 12 ms left for decode and draw.
const BUDGET_MS: f64 = 4.0;
const RUNS: usize = 15;

fn append_line(var: &str, line: &str) {
    if let Some(p) = std::env::var_os(var) {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }
}

fn report(line: &str) {
    println!("{line}");
    append_line("ANYPLAY_METRICS_FILE", line);
}

/// Fails over the budget in a release build. A debug build is slow by design, so it records a
/// skip for the summary of `cargo xtask test-long`: the budget was not checked.
fn hold_to_budget(test: &str, worst: f64, budget: f64, times: &str) {
    if cfg!(debug_assertions) {
        let reason = format!("{budget} ms budget not checked: debug build");
        eprintln!("skipped {test}: {reason}");
        append_line("ANYPLAY_SKIP_FILE", &format!("{test}: {reason}"));
        return;
    }
    assert!(worst <= budget, "{times} over {budget} ms");
}

#[test]
#[ignore = "long"]
fn scope_4k_playback_keeps_its_frame_rate() {
    let rgb: Vec<u8> = (0..W * H * 3).map(|i| (i % 251) as u8).collect();
    let frame = Frame::new(W, H, &rgb).unwrap();
    let mut times = Vec::new();
    for kind in [
        ScopeKind::Waveform,
        ScopeKind::Parade,
        ScopeKind::Vectorscope,
        ScopeKind::Histogram,
    ] {
        let mut ms: Vec<f64> = (0..RUNS)
            .map(|_| {
                let start = Instant::now();
                let small = frame.decimate(480, 270);
                let mut grab = || Some(Frame::from_owned(&small));
                let data = analyze(true, Matrix::Bt709, kind, TraceMode::Mono, 480, &mut grab);
                assert!(data.is_some());
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        times.push((kind, ms[ms.len() / 2]));
    }
    let worst = times.iter().map(|(_, t)| *t).fold(0.0, f64::max);
    report(&format!(
        "scope 4k: median {worst:.2} ms, worst of 4 scopes"
    ));
    hold_to_budget(
        "scope_4k_playback_keeps_its_frame_rate",
        worst,
        BUDGET_MS,
        &format!("{times:?}"),
    );
}

/// The median ms of `RUNS` updates of `kind` in `mode`, reduce and bin.
fn median_update_ms(frame: &Frame, kind: ScopeKind, mode: TraceMode) -> f64 {
    let mut ms: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            let small = frame.decimate(480, 270);
            let mut grab = || Some(Frame::from_owned(&small));
            let data = analyze(true, Matrix::Bt709, kind, mode, 480, &mut grab);
            assert!(data.is_some());
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    ms[ms.len() / 2]
}

#[test]
#[ignore = "long"]
fn scope_update_uhd_under_4ms() {
    let rgb: Vec<u8> = (0..W * H * 3).map(|i| (i % 251) as u8).collect();
    let frame = Frame::new(W, H, &rgb).unwrap();
    let mut times = Vec::new();
    for mode in [TraceMode::Mono, TraceMode::Color] {
        for kind in [
            ScopeKind::Waveform,
            ScopeKind::Parade,
            ScopeKind::Vectorscope,
            ScopeKind::Histogram,
        ] {
            times.push((mode, kind, median_update_ms(&frame, kind, mode)));
        }
    }
    let worst = times.iter().map(|t| t.2).fold(0.0, f64::max);
    report(&format!(
        "scope 4k both modes: median {worst:.2} ms, worst of 4 scopes"
    ));
    hold_to_budget(
        "scope_update_uhd_under_4ms",
        worst,
        BUDGET_MS,
        &format!("{times:?}"),
    );
}

/// SPEC 11: the slowest scope gets 4 ms and each other one 2 ms, for one UHD frame.
const EXTRA_SCOPE_MS: f64 = 2.0;

#[test]
#[ignore = "long"]
fn four_scopes_uhd_within_budget() {
    let rgb: Vec<u8> = (0..W * H * 3).map(|i| (i % 251) as u8).collect();
    let frame = Frame::new(W, H, &rgb).unwrap();
    let budget = BUDGET_MS + EXTRA_SCOPE_MS * (ScopeKind::ALL.len() - 1) as f64;
    let mut worst = 0.0_f64;
    for mode in [TraceMode::Mono, TraceMode::Color] {
        let mut ms: Vec<f64> = (0..RUNS)
            .map(|_| {
                let start = Instant::now();
                let small = frame.decimate(480, 270);
                let mut grab = || Some(Frame::from_owned(&small));
                let all = analyze_all(true, Matrix::Bt709, &ScopeKind::ALL, mode, 480, &mut grab);
                assert_eq!(all.len(), 4);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        worst = worst.max(ms[ms.len() / 2]);
    }
    report(&format!(
        "scope 4k four scopes: median {worst:.2} ms, budget {budget:.0} ms"
    ));
    hold_to_budget(
        "four_scopes_uhd_within_budget",
        worst,
        budget,
        &format!("{worst:.2} ms"),
    );
}
