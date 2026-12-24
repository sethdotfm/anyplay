//! SPEC 6.4: with no audio output device, the meters work and a caution says so.

use anyplay_app::app::view_model;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session};
use anyplay_app::transport::Cmd;
use anyplay_ui::model::FaultKind;
use std::process::Command;
use std::time::{Duration, Instant};

#[path = "../../player/tests/stream_support/mod.rs"]
mod stream_support;

#[test]
#[ignore = "long"]
fn the_meters_work_with_no_audio_output_device() {
    let dir = std::env::temp_dir().join(format!("anyplay-no-output-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("tone.mp4");
    let made = Command::new(stream_support::ffmpeg())
        .args(["-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25"])
        .args(["-f", "lavfi", "-i", "sine=frequency=1000:sample_rate=48000"])
        .args(["-t", "10", "-c:v", "mpeg4", "-c:a", "aac"])
        .arg(&clip)
        .status()
        .expect("ffmpeg");
    assert!(made.success());
    // An output that cannot open, as on a computer with no sound device.
    let mut options = anyplay_player::Options::null();
    options.extra = vec![
        ("ao".into(), "pcm".into()),
        (
            "ao-pcm-file".into(),
            dir.join("none/x.wav").display().to_string(),
        ),
    ];
    let mut session = Session::new(Box::new(move || {
        MpvPlayer::headless(&options).map(|p| Box::new(p) as Box<dyn Player>)
    }));
    session.open(&clip);
    let t0 = Instant::now();
    let (mut played, mut loudness, mut caution, mut pressed) = (0.0, false, false, false);
    while t0.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(20));
        session.poll();
        if t0.elapsed() > Duration::from_secs(2) && !pressed {
            pressed = true;
            session.command(Cmd::Play, t0.elapsed().as_secs_f64());
        }
        session.tick(t0.elapsed().as_secs_f64());
        played = session.transport().position;
        let vm = view_model(&mut session, false);
        loudness |= vm.loudness.momentary_lufs.is_some_and(|m| m > -40.0);
        caution |= vm.faults.iter().any(|f| f.kind == FaultKind::NoAudioOutput);
    }
    session.close();
    session.wait_released(Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(played > 1.0, "the picture plays: {played}");
    assert!(
        loudness && caution,
        "after {played:.1} s of play: loudness {loudness}, NO AUDIO OUTPUT {caution}"
    );
}
