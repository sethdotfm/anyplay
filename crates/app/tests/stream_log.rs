//! What a stream leaves in the crash folder (SPEC 9.2).

use anyplay_app::crash;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::Player;
use anyplay_stream::StreamSpec;
use std::time::{Duration, Instant};

#[test]
#[ignore = "long"]
fn no_player_log_holds_the_address_of_a_stream() {
    let dir = std::env::temp_dir().join(format!("anyplay-stream-log-{}", std::process::id()));
    crash::install(dir.clone());
    let logs = || -> Vec<String> {
        std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
            .collect()
    };
    for scheme in ["rtsp", "rtmp"] {
        // Port 1 refuses the call: a log then has the open and its error.
        let spec = StreamSpec::parse(&format!("{scheme}://name:secretpw@127.0.0.1:1/live/key"));
        let mut player =
            MpvPlayer::headless_stream(&spec.unwrap(), &anyplay_player::Options::null()).unwrap();
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            player.poll();
            let found = logs().iter().any(|t| t.contains("secretpw"));
            assert!(!found, "{scheme}: a log holds the address");
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(t) = Box::new(player).release() {
            t.join().unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
