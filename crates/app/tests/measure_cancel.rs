//! Alone in its binary: `live_children` counts every child of the process.

use anyplay_app::measure::RealTools;
use anyplay_app::session::{Player, Session, State};
use anyplay_jobs::live_children;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
#[ignore = "long"]
fn measure_cancel_kills_both() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/sine_m20_stereo.mov");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut tools = RealTools::locate(None);
    // Real time reading: the loudness scan of a short file now takes as long as the file.
    tools.input_args = vec!["-re".into()];
    let mut s = Session::with_tools(
        Box::new(|| {
            anyplay_app::mpv_player::MpvPlayer::headless(&anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
        Arc::new(tools),
        None,
    );
    s.open(&file);
    let t0 = Instant::now();
    while s.media().is_none() || !matches!(s.state(), State::Ready { .. }) {
        assert!(
            t0.elapsed() < Duration::from_secs(15),
            "no probe: {:?}",
            s.state()
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    // The read of the color tags follows the header probe (SPEC 4.1). Nothing runs after it.
    let t1 = Instant::now();
    while live_children() != 0 {
        assert!(
            t1.elapsed() < Duration::from_secs(10),
            "a child of the open still runs"
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(2));
    }
    s.measure_file();
    let t1 = Instant::now();
    while live_children() == 0 {
        assert!(t1.elapsed() < Duration::from_secs(5), "no job started");
        std::thread::sleep(Duration::from_millis(2));
    }
    let cancelled = Instant::now();
    s.cancel_measure();
    // cancel_measure joins the job threads, and the children die with them.
    assert_eq!(live_children(), 0);
    assert!(
        cancelled.elapsed() < Duration::from_millis(200),
        "took {:?}",
        cancelled.elapsed()
    );
    s.close();
    s.wait_released(Duration::from_secs(2));
}
