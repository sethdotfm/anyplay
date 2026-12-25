//! A window that draws slowly, or not at all (minimized, covered), while a stream plays.

mod common;
mod stream_support;

use anyplay_player::stream::StreamSession;
use anyplay_player::{AudioOut, Options, RenderContext, SwFormat, VideoOut};
use anyplay_stream::StreamSpec;
use common::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use stream_support::*;

/// The time between two draws of a window, or `None` for a window that does not draw.
type Pace = Option<Duration>;

const FAST: Pace = Some(Duration::ZERO);
const SLOW: Pace = Some(Duration::from_millis(150));

struct Rig {
    s: StreamSession,
    rc: RenderContext,
    clock: Instant,
    drawn: Instant,
    /// The largest step of the sound against the clock from one look to the next.
    sound_jump: f64,
    sound: Option<f64>,
}

impl Rig {
    /// Runs the session for `time` and returns how late the picture was at most and at the end.
    fn run(&mut self, pace: Pace, time: Duration) -> (f64, f64) {
        let (mut most, mut last) = (f64::MIN, None);
        let mut buf = vec![0u8; 320 * 180 * 4];
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.s.poll();
            if pace.is_some_and(|p| self.drawn.elapsed() >= p) && self.rc.update() {
                self.rc
                    .render_sw(&mut buf, 320, 180, 320 * 4, SwFormat::Rgb0)
                    .unwrap();
                self.drawn = Instant::now();
            }
            if let Some(late) = self.late("time-pos") {
                most = most.max(late);
                last = Some(late);
            }
            if let Some(late) = self.late("audio-pts") {
                if let Some(old) = self.sound {
                    self.sound_jump = self.sound_jump.max((late - old).abs());
                }
                self.sound = Some(late);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (most, last.expect("a picture"))
    }

    /// The clock against the media time. Only its change has a meaning.
    fn late(&self, name: &str) -> Option<f64> {
        let t = self.s.core().unwrap().property_f64(name)?;
        Some(self.clock.elapsed().as_secs_f64() - t)
    }
}

fn stays_live(url: &str, sender: &[&str]) {
    let options = Options {
        video_out: VideoOut::Render,
        audio_out: AudioOut::Null,
        ..Options::default()
    };
    let spec = StreamSpec::parse(url).unwrap();
    let s = StreamSession::open(&spec, Some(options)).unwrap();
    let rc = RenderContext::new_sw(s.core().unwrap(), Arc::new(|| {})).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let _tx = send(sender, 60);
    let mut r = Rig {
        s,
        rc,
        clock: Instant::now(),
        drawn: Instant::now(),
        sound_jump: 0.0,
        sound: None,
    };
    let (_, before) = r.run(FAST, Duration::from_secs(6));
    r.sound_jump = 0.0;
    // The lag goes up and down while the window draws late, so its highest value counts.
    let steady = r.run(FAST, Duration::from_secs(2)).1 - before;
    let hidden = r.run(None, Duration::from_secs(10)).0 - before;
    let after = r.run(FAST, Duration::from_secs(1)).1 - before;
    let slow = r.run(SLOW, Duration::from_secs(10)).0 - before;
    let end = r.run(FAST, Duration::from_secs(1)).1 - before;
    let jump = r.sound_jump;
    let hacks = r.s.core().unwrap().property_string("video-latency-hacks");
    let Rig { s, rc, .. } = r;
    drop(rc);
    s.close();
    let all = format!(
        "late: steady {steady:.2}, hidden {hidden:.2}, after {after:.2}, slow {slow:.2}, end {end:.2} s; sound jump {jump:.2} s"
    );
    eprintln!("{all}");
    assert!(steady.abs() < 0.5, "{all}");
    assert!(hidden < 2.0 && slow < 2.0, "{all}");
    assert!(after < 0.6 && end < 0.6, "{all}");
    assert!(jump < 0.3, "the sound broke: {all}");
    assert_eq!(hacks.as_deref(), Some("yes"), "the low latency is back");
}

#[test]
#[ignore = "long"]
fn an_srt_picture_stays_live_when_the_window_draws_late() {
    let _g = serial();
    let port = free_port();
    stays_live(
        &format!("srt://127.0.0.1:{port}?mode=listener"),
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=caller"),
        ],
    );
}

#[test]
#[ignore = "long"]
fn an_rtsp_picture_stays_live_when_the_window_draws_late() {
    let _g = serial();
    let server = RtspServer::start_h264();
    let to = format!("rtp://127.0.0.1:{}", server.rtp_port);
    stays_live(&server.url(), &["-an", "-f", "rtp", &to]);
}

#[test]
#[ignore = "long"]
fn a_picture_with_no_sound_stays_live_when_the_window_draws_late() {
    let _g = serial();
    let port = free_port();
    stays_live(
        &format!("srt://127.0.0.1:{port}?mode=listener"),
        &[
            "-an",
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=caller"),
        ],
    );
}
