//! A real NDI source in mpv with a software render target, for the measures that need the real
//! helper. It runs by hand: `ANYPLAY_NDI_HELPER` names a built `anyplay-ndi`, and
//! `ANYPLAY_NDI_SECONDS` sets how long (60). It prints counts, formats and delays, never a name,
//! and keeps no picture.

mod common;

use anyplay_ndi_client::helper::Helper;
use anyplay_player::live::{LiveRequest, Wanted};
use anyplay_player::ndi::{NdiInput, options};
use anyplay_player::{AudioOut, Core, RenderContext, SwFormat};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const NAME: &str = "a_real_ndi_source_renders_and_keeps_up";

#[test]
#[ignore = "long"]
fn a_real_ndi_source_renders_and_keeps_up() {
    let Some(program) = std::env::var_os("ANYPLAY_NDI_HELPER").map(PathBuf::from) else {
        common::skip(NAME, "ANYPLAY_NDI_HELPER is not set");
        return;
    };
    let seconds = std::env::var("ANYPLAY_NDI_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60u64);
    let sources = {
        let mut h = Helper::start(&program, &[], Duration::from_secs(10)).expect("helper");
        h.list_sources(Duration::from_secs(10)).expect("list")
    };
    println!("sources found: {}", sources.len());
    let source = sources.iter().find(|s| {
        let input = NdiInput::start(&program, &s.name, true);
        std::thread::sleep(Duration::from_secs(3));
        input.status().pictures > 0
    });
    let Some(source) = source else {
        common::skip(NAME, "no source sends pictures");
        return;
    };

    let mut o = LiveRequest {
        url: String::new(),
        lavf_options: Vec::new(),
        wanted: Wanted {
            video: true,
            audio: true,
        },
    }
    .options();
    o.audio_out = AudioOut::Null;
    o.extra.extend(options());
    let core = Arc::new(Core::create(&o).unwrap());
    let rc = RenderContext::new_sw(&core, Arc::new(|| {})).unwrap();
    NdiInput::prepare(&core).unwrap();
    let input = NdiInput::start(&program, &source.name, true);
    core.load_url(&input.url()).unwrap();

    let (w, h) = (480, 270);
    let mut buf = vec![0u8; w * h * 4];
    let (mut rendered, mut changed, mut last) = (0u64, 0u64, 0u64);
    let mut delays = Vec::new();
    let started = Instant::now();
    let mut first = None;
    while started.elapsed() < Duration::from_secs(seconds) {
        while core.next_event(Duration::ZERO).is_some() {}
        if !rc.update() {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        rc.render_sw(&mut buf, w, h, w * 4, SwFormat::Rgb0).unwrap();
        rendered += 1;
        first.get_or_insert_with(|| started.elapsed());
        let hash = buf.iter().fold(0u64, |a, &b| {
            a.wrapping_mul(1_000_003).wrapping_add(u64::from(b))
        });
        changed += u64::from(hash != last);
        last = hash;
        // The sender on this computer stamps its pictures with the time of day.
        if let Some(tc) = core
            .property_f64("time-pos")
            .and_then(|pts| input.timecode_at(pts))
        {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64()
                % 86_400.0;
            delays.push((started.elapsed().as_secs_f64(), now - tc));
        }
    }
    let status = input.status();
    let elapsed = started.elapsed().as_secs_f64();
    println!("format: {:?}", status.format);
    println!(
        "first picture after {first:?}; {rendered} rendered, {changed} different, in {elapsed:.0} s"
    );
    println!(
        "from the helper: {} pictures, {} audio samples; {} skipped before mpv",
        status.pictures, status.samples, status.skipped
    );
    for name in ["frame-drop-count", "decoder-frame-drop-count"] {
        println!("{name}: {:?}", core.property_i64(name));
    }
    for line in core.log_tail() {
        println!("mpv: {line:?}");
    }
    println!(
        "codec {:?}, pixels {:?}",
        core.property_string("video-codec"),
        core.property_string("video-params/pixelformat")
    );
    let tracks = core.tracks().len();
    println!("tracks in mpv: {tracks}");
    let mean = |from: f64, to: f64| {
        let d: Vec<f64> = delays
            .iter()
            .filter(|(at, _)| *at >= from && *at < to)
            .map(|(_, d)| *d)
            .collect();
        let max = d.iter().copied().fold(f64::MIN, f64::max);
        (
            d.iter().sum::<f64>() / d.len().max(1) as f64 * 1000.0,
            max * 1000.0,
        )
    };
    for (from, to) in [(3.0, 13.0), (elapsed - 10.0, elapsed)] {
        let (m, max) = mean(from, to);
        println!("delay {from:.0} to {to:.0} s: mean {m:.0} ms, max {max:.0} ms");
    }
    let closing = Instant::now();
    input.stop();
    drop(rc);
    let core = Arc::into_inner(core).expect("one owner");
    core.destroy().ok();
    drop(input);
    println!("close took {:?}", closing.elapsed());
    assert!(changed > 1, "{changed} different pictures rendered");
    assert_eq!(anyplay_jobs::live_children(), 0);
}
