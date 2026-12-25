//! An NDI source in the real player, with the fake helper of `crates/ndi` in place of the
//! network. Long: it needs libmpv, and the fake helper that `cargo test --workspace` builds.

use anyplay_app::audio::AudioCmd;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, PlayerEvent};
use anyplay_player::live::{LiveRequest, Wanted};
use anyplay_player::ndi::Signal;
use anyplay_player::{AudioOut, Options, VideoOut};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The count of child processes is global, so the tests take turns.
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn fake() -> PathBuf {
    let name = format!("fake_ndi_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name}; run through cargo test --workspace"))
}

struct Open {
    player: MpvPlayer,
    started: Instant,
    frames: u32,
}

impl Open {
    fn new(source: &str, audio: bool) -> Open {
        let options = Options {
            video_out: VideoOut::Null,
            audio_out: AudioOut::Null,
            ..Options::default()
        };
        let request = LiveRequest {
            url: format!("ndi:LIVE-PC {source}"),
            lavf_options: Vec::new(),
            wanted: Wanted { video: true, audio },
        };
        let mut player = MpvPlayer::headless_ndi(&options, &request, &fake()).unwrap();
        player.load(Path::new(&request.url)).unwrap();
        Open {
            player,
            started: Instant::now(),
            frames: 0,
        }
    }

    /// One turn of the window's loop.
    fn turn(&mut self) {
        for ev in self.player.poll() {
            match ev {
                PlayerEvent::FirstFrame => self.frames += 1,
                PlayerEvent::LiveFailed(e) => panic!("{e}"),
                _ => {}
            }
        }
        self.player.tick(self.started.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(5));
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut MpvPlayer) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !done(&mut self.player) {
            assert!(Instant::now() < end, "{what}: {:?}", self.player.ndi());
            self.turn();
        }
    }

    fn signal(&self) -> Signal {
        self.player.ndi().unwrap().status.signal
    }

    fn close(self) {
        if let Some(t) = Box::new(self.player).release() {
            t.join().unwrap();
        }
    }
}

#[test]
#[ignore = "long"]
fn an_ndi_source_gives_picture_audio_and_timecode_and_close_frees_all() {
    let _serial = serial();
    let children = anyplay_jobs::live_children();
    let mut o = Open::new("(Bars)", true);
    o.until("a picture", |p| p.picture().is_some());
    let picture = o.player.picture().unwrap();
    assert_eq!((picture.width, picture.height), (64, 36));
    o.until("meters", |p| {
        p.audio()
            .is_some_and(|a| a.channels.len() == 2 && a.channels[0].bar_db > -30.0)
    });
    let level = o.player.audio().unwrap().channels[1].bar_db;
    assert!((-22.0..=-18.0).contains(&level), "{level} dBFS");
    // mpv tells the size and the format of the picture one after the other.
    o.until("a report", |p| p.video_report().is_some());
    let report = o.player.video_report().unwrap();
    assert_eq!((report.width, report.height), (64, 36));
    assert_eq!(o.player.frame_rate(), Some(25.0));
    // The fake starts at 10:00:00:00, and the clock runs with its pictures.
    let tc = o.player.ndi().unwrap().timecode.expect("a timecode");
    assert!((36_000.0..36_020.0).contains(&tc), "{tc}");
    o.until("the timecode moves", |p| {
        p.ndi().unwrap().timecode.is_some_and(|t| t >= tc + 1.0)
    });
    // The pictures keep up: after a second more, the one on screen is near the one sent.
    let t = o.player.ndi().unwrap().timecode.unwrap();
    let elapsed = o.started.elapsed().as_secs_f64();
    let behind = elapsed - (t - 36_000.0);
    assert!(behind < 1.0, "{behind} s behind");
    assert_eq!(o.frames, 1);
    o.close();
    assert_eq!(anyplay_jobs::live_children(), children);
}

#[test]
#[ignore = "long"]
fn an_ndi_source_that_leaves_and_returns_stays_in_one_stream() {
    let _serial = serial();
    let mut o = Open::new("(Loss)", true);
    o.until("a picture", |p| p.picture().is_some());
    o.until("no signal", |p| {
        p.ndi().unwrap().status.signal == Signal::NoSignal
    });
    let lost = o.player.ndi().unwrap().timecode.unwrap_or(0.0);
    o.until("the signal back", |p| {
        let now = p.ndi().unwrap();
        now.status.signal == Signal::Running && now.timecode.is_some_and(|t| t > lost + 0.5)
    });
    assert!(!o.player.ndi().unwrap().status.changed);
    o.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_source_that_restarts_plays_on_with_its_new_timecode() {
    let _serial = serial();
    let mut o = Open::new("(Restart)", true);
    let near = |p: &mut MpvPlayer, from: f64| {
        let tc = p.ndi().and_then(|n| n.timecode);
        tc.is_some_and(|t| (from..from + 60.0).contains(&t))
    };
    o.until("the first timecode", |p| near(p, 36_000.0));
    o.until("the timecode of the restart", |p| near(p, 0.0));
    o.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_helper_that_crashes_is_replaced_and_the_picture_goes_on() {
    let _serial = serial();
    let children = anyplay_jobs::live_children();
    let tag = format!("player-{}", std::process::id());
    let marker = std::env::temp_dir().join(format!("anyplay-fake-ndi-{tag}"));
    let _ = std::fs::remove_file(&marker);
    let mut o = Open::new(&format!("(Once {tag})"), true);
    o.until("a picture", |p| p.picture().is_some());
    o.until("the second helper", |p| {
        p.ndi().unwrap().status.helpers == 2
    });
    // The fake counts from the start again, so a picture of the second helper is an early one.
    o.until("an early timecode", |p| {
        let now = p.ndi().unwrap();
        now.status.signal == Signal::Running && now.timecode.is_some_and(|t| t < 36_000.8)
    });
    o.until("the timecode moves", |p| {
        p.ndi().unwrap().timecode.is_some_and(|t| t > 36_002.0)
    });
    let _ = std::fs::remove_file(&marker);
    o.close();
    assert_eq!(anyplay_jobs::live_children(), children);
}

#[test]
#[ignore = "long"]
fn ndi_pictures_that_anyplay_lost_count_as_dropped_frames() {
    let _serial = serial();
    let mut o = Open::new("(Overrun)", true);
    o.until("a picture", |p| p.picture().is_some());
    let before = o.player.dropped_frames();
    o.until("the drops", |p| p.dropped_frames() >= before + 4);
    let skipped = o.player.ndi().unwrap().status.skipped;
    assert!(o.player.dropped_frames() >= skipped);
    o.player.audio_command(AudioCmd::Reset);
    assert_eq!(o.player.dropped_frames(), 0);
    o.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_source_that_changes_its_size_says_so() {
    let _serial = serial();
    let mut o = Open::new("(Resize)", true);
    o.until("the change", |p| p.ndi().unwrap().status.changed);
    o.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_source_with_no_audio_or_no_audio_asked_has_no_meters() {
    let _serial = serial();
    for (source, audio) in [("(Silent)", true), ("(Bars)", false)] {
        let mut o = Open::new(source, audio);
        o.until("a picture", |p| {
            p.picture().is_some() && p.audio().is_some()
        });
        assert!(o.player.audio().unwrap().channels.is_empty(), "{source}");
        o.close();
    }
}

#[test]
#[ignore = "long"]
fn an_ndi_source_that_is_not_there_waits_and_closes_at_once() {
    let _serial = serial();
    let children = anyplay_jobs::live_children();
    let mut o = Open::new("(Offline)", true);
    o.until("no signal", |p| {
        p.ndi().unwrap().status.signal == Signal::NoSignal
    });
    // Longer than the deadline of a camera: a source that is away is no failure.
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end {
        o.turn();
    }
    assert_eq!(o.signal(), Signal::NoSignal);
    let started = Instant::now();
    o.close();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(anyplay_jobs::live_children(), children);
}

#[test]
#[ignore = "long"]
fn an_ndi_source_with_alpha_gives_a_picture() {
    let _serial = serial();
    let mut o = Open::new("(Alpha)", true);
    o.until("a picture", |p| p.picture().is_some());
    // mpv tells the size and the format of the picture one after the other.
    o.until("a report", |p| p.video_report().is_some());
    let report = o.player.video_report().unwrap();
    assert_eq!((report.width, report.height), (64, 36));
    assert!(
        report.pixel_format.as_deref() == Some("bgra"),
        "{:?}",
        report.pixel_format
    );
    o.close();
}
