//! A sender that changes its picture format or its timestamps in one connection.

use anyplay_app::app::view_model;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session};
use anyplay_stream::StreamSpec;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[path = "../../player/tests/stream_support/mod.rs"]
mod stream_support;
use stream_support::{Sender, ffmpeg, free_port};

/// `seconds` of transport stream that starts at `start` s, with these color tags.
fn ts(
    size: &str,
    start: u32,
    seconds: u32,
    primaries: &str,
    transfer: &str,
    matrix: &str,
) -> Vec<u8> {
    let x264 = format!("colorprim={primaries}:transfer={transfer}:colormatrix={matrix}:range=tv");
    let out = Command::new(ffmpeg())
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size={size}:rate=25"))
        .args(["-f", "lavfi", "-i", "sine=frequency=1000:sample_rate=48000"])
        .args(["-t", &seconds.to_string(), "-c:v", "libx264"])
        .args(["-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "25"])
        .args(["-x264-params", &x264, "-c:a", "aac", "-ac", "2"])
        .args(["-output_ts_offset", &start.to_string(), "-f", "mpegts", "-"])
        .stderr(Stdio::inherit())
        .output()
        .expect("ffmpeg");
    assert!(!out.stdout.is_empty());
    out.stdout
}

/// Plays these parts of a transport stream over one connection, each in its real time, and calls
/// `see` at each update for `seconds`.
fn play(parts: Vec<(Vec<u8>, usize)>, seconds: u64, mut see: impl FnMut(&mut Session, f64)) {
    let port = free_port();
    let mut session = Session::new(Box::new(|| Err("no file player".into()))).with_streams(
        Box::new(|spec: &StreamSpec| {
            MpvPlayer::headless_stream(spec, &anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
    );
    let url = format!("srt://127.0.0.1:{port}?mode=listener");
    session.open_stream(StreamSpec::parse(&url).unwrap());
    std::thread::sleep(Duration::from_millis(500));
    let mut tx = Sender(
        Command::new(ffmpeg())
            .args(["-v", "error", "-f", "data", "-i", "pipe:0", "-map", "0"])
            .args(["-c", "copy", "-f", "data"])
            .arg(format!(
                "srt://127.0.0.1:{port}?mode=caller&payload_size=1316"
            ))
            .stdin(Stdio::piped())
            .spawn()
            .expect("ffmpeg"),
    );
    let mut pipe = tx.0.stdin.take().unwrap();
    let feed = std::thread::spawn(move || {
        // A sleep on a busy macOS runner takes much longer than asked, so each part has its due time.
        let mut due = Instant::now();
        for (data, seconds) in parts {
            let step = data.len().div_ceil(seconds * 50);
            for part in data.chunks(step) {
                if pipe.write_all(part).is_err() {
                    return;
                }
                due += Duration::from_millis(20);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        }
    });
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(20));
        session.poll();
        session.poll_stream(Instant::now());
        session.tick(t0.elapsed().as_secs_f64());
        see(&mut session, t0.elapsed().as_secs_f64());
    }
    session.close();
    session.wait_released(Duration::from_secs(5));
    tx.stop();
    let _ = feed.join();
}

#[test]
#[ignore = "long"]
fn the_meters_go_on_when_the_sender_starts_its_timestamps_again() {
    // mpv starts its playback again for a step of 5 s or more, and plays on for a smaller one.
    for start in [20, 4] {
        let tone = |at, seconds| ts("320x180", at, seconds, "bt709", "bt709", "bt709");
        let mut last = Vec::new();
        play(vec![(tone(start, 5), 5), (tone(0, 8), 8)], 12, |s, t| {
            let vm = view_model(s, false);
            if t > 9.0 {
                last.push((
                    vm.loudness.momentary_lufs.is_some_and(|m| m > -40.0),
                    vm.audio
                        .channels
                        .first()
                        .is_some_and(|c| c.peak_dbfs > -40.0),
                ));
            }
        });
        let good = last.iter().filter(|(m, p)| *m && *p).count();
        assert!(
            good * 10 > last.len() * 9,
            "from {start} s to 0 s: {good} of {} updates have a level",
            last.len()
        );
    }
}

#[test]
#[ignore = "long"]
fn the_color_follows_a_format_change_in_the_stream() {
    let sdr = ts("640x360", 0, 5, "bt709", "bt709", "bt709");
    let hlg = ts("1280x720", 5, 8, "bt2020", "arib-std-b67", "bt2020nc");
    let mut shown = Vec::new();
    play(vec![(sdr, 5), (hlg, 8)], 12, |session, _| {
        let vm = view_model(session, false);
        let cells = &vm.fact_strip.cells;
        let color = cells
            .iter()
            .find(|c| c.id == anyplay_ui::model::FactId::Color)
            .map(|c| &c.value);
        let size = session.video_report().map(|r| (r.width, r.height));
        let now = (format!("{color:?}"), size);
        if size.is_some() && shown.last() != Some(&now) {
            shown.push(now);
        }
    });
    let (color, size) = shown.last().expect("a picture");
    assert!(color.contains("2020"), "COLOR stays {color}: {shown:?}");
    assert_eq!(*size, Some((1280, 720)), "{shown:?}");
}
