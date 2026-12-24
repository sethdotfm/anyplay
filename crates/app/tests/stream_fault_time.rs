//! The time of a decode fault on a stream whose sender has run for some time.

use anyplay_app::app::view_model;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session};
use anyplay_stream::StreamSpec;
use anyplay_ui::model::EventKind;
use std::time::{Duration, Instant};

#[path = "../../player/tests/stream_support/mod.rs"]
mod stream_support;
use stream_support::{free_port, send};

#[test]
#[ignore = "long"]
fn a_decode_error_of_a_stream_has_the_time_of_day() {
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
    // The timestamps start at 1000 s, and some packets are damaged after the first 2 s.
    let _tx = send(
        &[
            "-bsf:v",
            "noise=amount=if(gt(n\\,50)\\,200\\,0)",
            "-output_ts_offset",
            "1000",
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=caller"),
        ],
        30,
    );
    let t0 = Instant::now();
    let mut off = None;
    while off.is_none() && t0.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
        session.poll();
        session.poll_stream(Instant::now());
        session.tick(t0.elapsed().as_secs_f64());
        let now = session.live_clock_now();
        let vm = view_model(&mut session, false);
        off = vm
            .events
            .iter()
            .find(|e| e.kind == EventKind::DecodeError)
            .map(|e| e.start - now);
    }
    session.close();
    session.wait_released(Duration::from_secs(5));
    let off = off.expect("a DECODE ERROR");
    assert!(
        off.abs() < 30.0,
        "the event is {off:.1} s after the time of day now"
    );
}
