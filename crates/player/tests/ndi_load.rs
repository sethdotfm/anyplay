//! An NDI source while mpv does not keep up. Long: it needs libmpv, and the fake helper that
//! `cargo test --workspace` builds.

use anyplay_player::live::{LiveRequest, Wanted};
use anyplay_player::ndi::{NdiInput, options};
use anyplay_player::{AudioOut, Core, RenderContext, SwFormat, VideoOut};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fake() -> PathBuf {
    let name = format!("fake_ndi_helper{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|path| path.exists())
        .unwrap_or_else(|| panic!("no {name}; run through cargo test --workspace"))
}

struct Play {
    core: Core,
    input: NdiInput,
    /// The first picture came here. The fake then counts from 10:00:00:00 at 25 pictures a second.
    started: Instant,
    screen: Option<RenderContext>,
}

impl Play {
    fn new(screen: bool) -> Play {
        Play::late(screen, Duration::ZERO)
    }

    /// mpv loads the stream `wait` after the source runs.
    fn late(screen: bool, wait: Duration) -> Play {
        let request = LiveRequest {
            url: String::new(),
            lavf_options: Vec::new(),
            wanted: Wanted {
                video: true,
                audio: true,
            },
        };
        let mut o = request.options();
        o.audio_out = AudioOut::Null;
        if !screen {
            o.video_out = VideoOut::Null;
        }
        o.extra.extend(options());
        let core = Core::create(&o).unwrap();
        let screen = screen.then(|| RenderContext::new_sw(&core, Arc::new(|| {})).unwrap());
        NdiInput::prepare(&core).unwrap();
        let input = NdiInput::start(&fake(), "LIVE-PC (Bars)", true);
        if wait.is_zero() {
            core.load_url(&input.url()).unwrap();
        }
        while input.status().pictures == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let started = Instant::now();
        if !wait.is_zero() {
            std::thread::sleep(wait);
            core.load_url(&input.url()).unwrap();
        }
        Play {
            core,
            input,
            started,
            screen,
        }
    }

    fn run(&self, seconds: f64, draw: bool) {
        let mut buf = vec![0u8; 64 * 36 * 4];
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            while self.core.next_event(Duration::ZERO).is_some() {}
            if let Some(s) = &self.screen
                && draw
                && s.update()
            {
                s.render_sw(&mut buf, 64, 36, 256, SwFormat::Rgb0).unwrap();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Seconds between the newest picture of the source and what `property` says plays now.
    fn behind(&self, property: &str) -> f64 {
        let shown = self.core.property_f64(property);
        let timecode = shown.and_then(|p| self.input.timecode_at(p));
        let shown = timecode.unwrap_or_else(|| panic!("{property} has no timecode"));
        self.started.elapsed().as_secs_f64() - (shown - 36_000.0)
    }

    fn assert_near_live(&self) {
        for property in ["time-pos", "audio-pts"] {
            let behind = self.behind(property);
            assert!(behind < 1.0, "{property} is {behind} s behind");
        }
    }

    fn until_it_plays(&self) {
        let end = Instant::now() + Duration::from_secs(5);
        while self.core.property_f64("time-pos").is_none() {
            assert!(Instant::now() < end, "{:?}", self.core.log_tail());
            self.run(0.01, false);
        }
    }

    fn close(self) {
        self.input.stop();
        drop(self.screen);
        self.core.destroy().unwrap();
    }
}

/// A window that has not painted holds mpv back while the source runs.
#[test]
#[ignore = "long"]
fn an_ndi_source_plays_when_mpv_loads_it_late() {
    let p = Play::late(false, Duration::from_secs(6));
    p.until_it_plays();
    p.run(2.0, false);
    p.assert_near_live();
    p.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_source_is_near_live_again_after_mpv_stopped_and_the_loss_is_counted() {
    let p = Play::new(false);
    p.run(3.0, false);
    p.assert_near_live();
    let before = p.input.status();
    p.core.set_property("pause", "yes").unwrap();
    p.run(4.0, false);
    p.core.set_property("pause", "no").unwrap();
    p.run(3.0, false);
    p.assert_near_live();
    let after = p.input.status();
    // 4 s are 100 pictures. A few wait in mpv.
    let lost = after.skipped - before.skipped;
    assert!((80..=110).contains(&lost), "{lost} pictures counted");
    assert!(after.skipped_samples > before.skipped_samples, "{after:?}");
    // The loss has an end.
    p.run(1.0, false);
    assert_eq!(p.input.status().skipped, after.skipped);
    p.close();
}

#[test]
#[ignore = "long"]
fn an_ndi_source_is_near_live_after_a_window_that_did_not_draw() {
    let p = Play::new(true);
    p.run(3.0, true);
    p.run(4.0, false);
    p.run(3.0, true);
    p.assert_near_live();
    let mpv = p.core.property_i64("frame-drop-count").unwrap_or(0);
    let lost = mpv + p.input.status().skipped as i64;
    assert!(lost >= 80, "{lost} pictures counted");
    p.close();
}
