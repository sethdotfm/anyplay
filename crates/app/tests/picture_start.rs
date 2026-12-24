//! Files whose picture does not start with the file, or ends at once, with the real mpv.

use anyplay_app::measure::RealTools;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session, State};
use anyplay_app::transport::{Cmd, Readout, readout};
use anyplay_player::Options;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PICTURE: &str = "testsrc2=s=320x180:r=25:d=4";
const TONE: &str = "aevalsrc='0.1*sin(1000*2*PI*t)':s=48000:d=8";
/// A slow CI machine: every wait ends on a condition, so this costs nothing when all is well.
const LONG: f64 = 30.0;

/// A file that the full ffmpeg makes from `args`, open in a session with the real mpv.
struct Rig {
    session: Session,
    t0: Instant,
    file: std::path::PathBuf,
}

impl Rig {
    fn open(name: &str, args: &[&str]) -> Rig {
        let file = std::env::temp_dir().join(format!("anyplay-{}-{name}", std::process::id()));
        let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let made = Command::new(ffmpeg)
            .args(["-nostdin", "-y", "-v", "error"])
            .args(args)
            .arg(&file)
            .status()
            .expect("ffmpeg starts");
        assert!(made.success());
        let mut session = Session::with_tools(
            Box::new(|| {
                MpvPlayer::headless(&Options::null()).map(|p| Box::new(p) as Box<dyn Player>)
            }),
            Arc::new(RealTools::locate(None)),
            None,
        );
        session.open(&file);
        let mut r = Rig {
            session,
            t0: Instant::now(),
            file,
        };
        assert!(
            r.run_until(LONG, |s| matches!(s.state(), State::Ready { .. })
                && s.media().is_some()),
            "{name} does not open"
        );
        // The meters start with a seek to the first frame.
        r.run_until(0.5, |_| false);
        r
    }

    /// A picture whose first frame is `late` seconds after the sound.
    fn late(name: &str, late: f64) -> Rig {
        let filter = format!("settb=1/1000,setpts=PTS+{late}/TB");
        Rig::open(
            name,
            &[
                "-f",
                "lavfi",
                "-i",
                PICTURE,
                "-f",
                "lavfi",
                "-i",
                TONE,
                "-vf",
                &filter,
                "-enc_time_base",
                "1/1000",
                "-fps_mode",
                "passthrough",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ],
        )
    }

    fn command(&mut self, cmd: Cmd) {
        self.session.command(cmd, self.t0.elapsed().as_secs_f64());
    }

    fn readout(&self) -> Readout {
        readout(&self.session.time, self.session.transport().position)
    }

    /// Runs UI updates until `done`, or for `secs`. True when `done` came.
    fn run_until(&mut self, secs: f64, done: impl Fn(&Session) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.session.poll();
            self.session.tick(self.t0.elapsed().as_secs_f64());
            if done(&self.session) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        false
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.session.close();
        self.session.wait_released(Duration::from_secs(3));
        let _ = std::fs::remove_file(&self.file);
    }
}

/// Matroska, MPEG-TS (the container starts at 1.4 s) and MP4 (an edit list) count from the first
/// frame, and ANALYZE does not move the number.
#[test]
#[ignore = "long"]
fn a_late_picture_starts_at_frame_0() {
    for (name, late) in [
        ("late.mkv", 3.0),
        ("late.ts", 3.0),
        ("late.mp4", 3.0),
        ("off-grid.mp4", 0.02),
        ("off-grid.mkv", 0.02),
        ("on-time.ts", 0.0),
    ] {
        let mut r = Rig::late(name, late);
        // The start of the meters can leave mpv one frame further, so the frame on screen decides.
        let at = r.session.transport().position;
        let shown = r.readout();
        let frame = shown.frame_number.expect("a frame number");
        assert!(frame <= 1, "{name}: FRAME {frame} at {at}");
        assert_eq!(shown.timecode, format!("00:00:00:0{frame}"), "{name}");
        let before = r.session.time.clone();
        let first = before.first_frame_secs;
        assert!(late < 1.0 || (first - late).abs() < 0.03, "{name}: {first}");
        r.session.measure_file();
        assert!(
            r.run_until(LONG, |s| s.time.scan_times.is_some()),
            "{name}: no scan"
        );
        for n in 0..90 {
            // `aim` leaves mpv a quarter frame before the start of a frame.
            for part in [-0.24, 0.0] {
                let at = first + (f64::from(n) + part) * 0.04;
                let (a, b) = (readout(&before, at), readout(&r.session.time, at));
                assert_eq!(a.frame_number, Some(n as u64), "{name} at {at}");
                assert_eq!(b.frame_number, a.frame_number, "{name} at {at}: ANALYZE");
                assert_eq!(b.timecode, a.timecode, "{name} at {at}: ANALYZE");
            }
        }
    }
}

/// PLAY ends at the end of the file, also when the first frame is the last one.
#[test]
#[ignore = "long"]
fn play_of_one_frame_stops_at_the_end() {
    for frames in ["1", "2"] {
        let args = [
            "-f",
            "lavfi",
            "-i",
            PICTURE,
            "-frames:v",
            frames,
            "-c:v",
            "mpeg4",
        ];
        let mut r = Rig::open(&format!("frames-{frames}.mp4"), &args);
        let now = r.t0.elapsed().as_secs_f64();
        r.session.command(Cmd::Play, now);
        let stopped = r.run_until(LONG, |s| !s.transport().playing);
        assert!(stopped, "PLAY stays on in a file of {frames} frames");
    }
}

/// The player has to know the first frame, or a click aims at a grid that starts at 0.
#[test]
#[ignore = "long"]
fn a_click_reaches_the_frame_under_it_when_the_frames_start_off_the_grid() {
    let mut r = Rig::late("click.mp4", 0.02);
    let first = r.session.time.first_frame_secs;
    assert!((first - 0.02).abs() < 0.005, "first frame at {first}");
    for n in [10, 37, 62] {
        // Just after the middle of frame `n`, where the grid from 0 is in the frame after it.
        let click = first + (f64::from(n) + 0.6) * 0.04;
        r.command(Cmd::SeekTo(click));
        r.run_until(LONG, |s| (s.transport().position - click).abs() < 0.08);
        r.run_until(0.3, |_| false);
        let at = r.session.transport().position;
        assert_eq!(r.readout().frame_number, Some(n as u64), "{click}: {at}");
    }
}

#[test]
#[ignore = "long"]
fn the_view_gets_the_first_frame_of_a_late_picture() {
    let mut r = Rig::late("view.mp4", 3.0);
    let first = r.session.time.first_frame_secs;
    assert!((first - 3.0).abs() < 0.03, "{first}");
    let vm = anyplay_app::app::view_model(&mut r.session, false);
    assert_eq!(vm.transport.first_frame, first);
}
