//! RTMP with sound in the app's player: the tap starts at the first frame, and play must go on.

use anyplay_app::app::view_model;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session};
use anyplay_stream::StreamSpec;
use anyplay_ui::model::StreamStatus;
use std::time::{Duration, Instant};

#[path = "../../player/tests/stream_support/mod.rs"]
mod stream_support;
use stream_support::{free_port, send};

fn step(s: &mut Session, t0: Instant) -> anyplay_ui::model::ViewModel {
    std::thread::sleep(Duration::from_millis(20));
    s.poll();
    s.poll_stream(Instant::now());
    s.tick(t0.elapsed().as_secs_f64());
    view_model(s, false)
}

#[test]
#[ignore = "long"]
fn rtmp_with_sound_plays_on_after_the_meters_start() {
    let t0 = Instant::now();
    let port = free_port();
    let mut session = Session::new(Box::new(|| Err("no file player".into()))).with_streams(
        Box::new(|spec: &StreamSpec| {
            MpvPlayer::headless_stream(spec, &anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
    );
    let url = format!("rtmp://127.0.0.1:{port}/live?listen=1");
    session.open_stream(StreamSpec::parse(&url).unwrap());
    std::thread::sleep(Duration::from_millis(700));
    let tx = send(
        &["-f", "flv", &format!("rtmp://127.0.0.1:{port}/live/test")],
        40,
    );
    let until = Instant::now() + Duration::from_secs(15);
    while step(&mut session, t0).stream.unwrap().status != StreamStatus::Playing {
        assert!(Instant::now() < until, "no first frame");
    }
    // A 1 kHz tone: the loudness has a value after 0.4 s of play.
    let until = Instant::now() + Duration::from_secs(8);
    let mut heard = false;
    while !heard && Instant::now() < until {
        heard = step(&mut session, t0).loudness.momentary_lufs.is_some();
    }
    session.close();
    session.wait_released(Duration::from_secs(5));
    drop(tx);
    assert!(
        heard,
        "8 s of play gave no loudness: the stream stands still"
    );
}
