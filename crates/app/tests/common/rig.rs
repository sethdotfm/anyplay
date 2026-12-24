//! A session that plays a generated file in the real mpv, with no window and no sound device.

use anyplay_app::measure::RealTools;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session, State};
use anyplay_app::transport::Cmd;
use anyplay_player::Options;
use anyplay_ui::model::Loudness;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Longer than any wait on a busy CI machine. A test ends at a state, not at a time.
pub const LIMIT: f64 = 30.0;

/// One rig at a time: the tests play in real time, and a machine with few cores would stall them.
static ONE: Mutex<()> = Mutex::new(());

pub struct Rig {
    pub session: Session,
    t0: Instant,
    file: std::path::PathBuf,
    _one: MutexGuard<'static, ()>,
}

impl Rig {
    /// The file that the full ffmpeg makes from `args`, open and paused at its start.
    pub fn open(name: &str, args: &[&str]) -> Rig {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("anyplay-{}-{name}", std::process::id()));
        let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let made = Command::new(ffmpeg)
            .args(["-nostdin", "-y", "-v", "error"])
            .args(args)
            .arg(&file)
            .status()
            .expect("ffmpeg starts");
        assert!(made.success());
        let make = || MpvPlayer::headless(&Options::null()).map(|p| Box::new(p) as Box<dyn Player>);
        let tools = Arc::new(RealTools::locate(None));
        let mut session = Session::with_tools(Box::new(make), tools, None);
        session.open(&file);
        let mut r = Rig {
            session,
            t0: Instant::now(),
            file,
            _one: one,
        };
        let ready = r.run_until(LIMIT, |s| {
            matches!(s.state(), State::Ready { .. }) && s.active_track().is_some()
        });
        assert!(ready, "{:?}", r.session.state());
        // The tap starts with a seek of its own.
        r.run_until(0.5, |_| false);
        r
    }

    /// A 25 fps picture and a sound from an `aevalsrc` expression.
    pub fn av(name: &str, picture_s: u32, sound: &str, more: &[&str]) -> Rig {
        let picture = format!("testsrc2=s=320x180:r=25:d={picture_s}");
        let mut args = vec!["-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", sound];
        args.extend(["-c:a", "pcm_f32le", "-g", "5"]);
        args.extend(more);
        Rig::open(name, &args)
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.session.command(cmd, self.t0.elapsed().as_secs_f64());
    }

    /// Runs UI updates until `done`, or for `secs`. True when `done` came.
    pub fn run_until(&mut self, secs: f64, done: impl Fn(&Session) -> bool) -> bool {
        self.run_until_view(secs, |s, _| done(s))
    }

    /// The same, with the loudness cells of each update.
    pub fn run_until_view(
        &mut self,
        secs: f64,
        mut done: impl FnMut(&Session, &Loudness) -> bool,
    ) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.session.poll();
            self.session.tick(self.t0.elapsed().as_secs_f64());
            let shown = self.session.audio_view(-1.0).loudness;
            if done(&self.session, &shown) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        false
    }

    pub fn play_to(&mut self, seconds: f64) {
        let there = self.run_until(LIMIT, |s| s.transport().position >= seconds);
        assert!(
            there,
            "stopped before {seconds}: {:?}",
            self.session.transport()
        );
    }

    pub fn loudness(&mut self) -> Loudness {
        self.session.audio_view(-1.0).loudness
    }

    /// The highest sample peak of channel 1.
    pub fn highest(&mut self) -> f32 {
        self.session.audio_view(-1.0).audio.channels[0].highest_dbfs
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.session.close();
        self.session.wait_released(Duration::from_secs(3));
        let _ = std::fs::remove_file(&self.file);
    }
}
