//! The real helper against the sources of this network. It needs a built `anyplay-ndi` in
//! `ANYPLAY_NDI_HELPER` and the NDI runtime, so it runs by hand. It prints counts and formats,
//! never a name, and keeps no picture: a source can show a client's material.

use anyplay_ndi_client::helper::Helper;
use anyplay_ndi_client::protocol::{Bandwidth, Message};
use anyplay_ndi_client::shm::{FLAG_ALPHA, Ring};
use std::io::Write;
use std::time::{Duration, Instant};

/// Records a skip for the job summary of `cargo xtask test-long`.
fn skip(reason: &str) {
    let line = format!("real_ndi_helper_receives_from_the_network: {reason}");
    eprintln!("skipped {line}");
    if let Some(path) = std::env::var_os("ANYPLAY_SKIP_FILE") {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path);
        let _ = file.and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    }
}

#[test]
#[ignore = "long"]
fn real_ndi_helper_receives_from_the_network() {
    let Some(program) = std::env::var_os("ANYPLAY_NDI_HELPER") else {
        skip("ANYPLAY_NDI_HELPER is not set");
        return;
    };
    let wait = Duration::from_secs(10);
    let mut h = Helper::start(std::path::Path::new(&program), &[], wait).expect("helper");
    println!("runtime loaded: {}", h.runtime());
    let sources = h.list_sources(wait).expect("list");
    println!("sources found: {}", sources.len());
    let mut received = 0;
    for (i, source) in sources.iter().enumerate() {
        let begun = Instant::now();
        let (shm, format) = match h.open(&source.name, Bandwidth::Highest, Duration::from_secs(5)) {
            Ok(x) => x,
            Err(_) => {
                println!("source {i}: did not open");
                continue;
            }
        };
        println!("source {i}: opened after {:?}, {format:?}", begun.elapsed());
        let mut ring = Ring::open(&shm).expect("shared memory");
        let (mut picture, mut audio) = (Vec::new(), Vec::new());
        let (mut slots, mut samples, mut not_black, mut loud, mut alpha) = (0u32, 0u64, 0, 0, 0);
        let (mut first_tc, mut last_tc, mut gaps) = (None, 0, 0);
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) {
            if let Some(Message::Format { format, .. }) =
                h.next_message(Duration::from_millis(5)).expect("pipe")
            {
                println!("source {i}: format changed to {format:?}");
            }
            if let Some(new) = h.take_shm() {
                ring = Ring::open(&new).expect("shared memory");
            }
            while let Some(slot) = ring.read(&mut picture, &mut audio) {
                slots += 1;
                samples += u64::from(slot.samples);
                not_black += u32::from(picture.chunks(4).any(|p| p[..3].iter().any(|&c| c != 0)));
                loud += u32::from(audio.iter().any(|&b| b != 0));
                alpha += u32::from(slot.flags & FLAG_ALPHA != 0);
                gaps += u32::from(slot.flags & 4 != 0);
                first_tc.get_or_insert(slot.timecode);
                last_tc = slot.timecode;
            }
        }
        received += u32::from(slots > 0);
        let seconds = started.elapsed().as_secs_f64();
        println!(
            "source {i}: {slots} pictures in {seconds:.1} s, {not_black} not black, {alpha} with alpha, \
             {samples} audio samples, {loud} slots with sound, {gaps} gaps, {} dropped",
            ring.dropped()
        );
        let tc = first_tc.unwrap_or(i64::MAX);
        println!(
            "source {i}: timecode {}, advanced {:.2} s, time of day: {}",
            if tc == i64::MAX { "not set" } else { "set" },
            (last_tc.saturating_sub(tc)) as f64 / 1e7,
            tc != i64::MAX && {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs() as i64;
                (tc / 10_000_000 - now).abs() < 86_400
            }
        );
    }
    if received == 0 {
        skip("no source sent a picture");
    }
}
