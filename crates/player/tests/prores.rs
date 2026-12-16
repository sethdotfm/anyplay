//! Every generated ProRes flavour against real mpv, with hardware decode on and off. Windows has
//! no ProRes hwaccel, so there both runs decode in software; macOS uses VideoToolbox when on.

mod common;

use anyplay_player::{Event, LogLevel, Options, Transport};
use common::*;
use std::time::{Duration, Instant};

/// The ProRes set (`xtask/media/prores.toml`): 3 s at 25 fps, frame number burned in.
const PRORES_SET: [&str; 9] = [
    "prores_proxy.mov",
    "prores_lt.mov",
    "prores_422.mov",
    "prores_hq.mov",
    "prores_4444.mov",
    "prores_4444_alpha.mov",
    "prores_4444xq.mov",
    "prores_hq_interlaced.mov",
    "prores_hq_1998x1080.mov",
];
const FRAMES: u32 = 75;

struct Rig {
    h: sw::Harness,
    t: Transport,
    clock: Instant,
    /// Decode or playback failures seen so far, as text for the assert message.
    failures: Vec<String>,
}

impl Rig {
    fn open(name: &str, hwdec: bool) -> Rig {
        let h = sw::Harness::open_with(
            name,
            Options {
                hwdec,
                ..Options::headless()
            },
        );
        let mut t = Transport::new();
        Transport::observe(&h.core).unwrap();
        t.file_loaded(&h.core);
        Rig {
            h,
            t,
            clock: Instant::now(),
            failures: Vec::new(),
        }
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn pump(&mut self) {
        self.h.service();
        while let Some(ev) = self.h.core.next_event(Duration::ZERO) {
            match &ev {
                Event::PlaybackFailed { reason, .. } | Event::LoadFailed { reason, .. } => {
                    self.failures.push(reason.clone())
                }
                Event::Log(l) if matches!(l.level, LogLevel::Error | LogLevel::Fatal) => self
                    .failures
                    .push(format!("{}: {}", l.prefix, l.text.trim())),
                _ => {}
            }
            let now = self.now();
            self.t.on_event(&self.h.core, &ev, now).unwrap();
        }
        let now = self.now();
        self.t.tick(&self.h.core, now).unwrap();
    }

    fn run_for(&mut self, d: Duration) {
        let end = Instant::now() + d;
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn settled(&mut self) -> u32 {
        self.run_for(Duration::from_millis(150));
        self.h.settled_frame()
    }
}

fn metric(line: &str) {
    eprintln!("{line}");
    if let Some(path) = std::env::var_os("ANYPLAY_METRICS_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

/// Open, play 2 s, seek to the middle, step 10 frames. A crash in the decoder ends the test
/// process, so this test failing with no assert message is the crash itself.
fn exercise(name: &str, hwdec: bool) {
    let what = format!("{name} hwdec={}", if hwdec { "auto-copy" } else { "no" });
    eprintln!("{what}: open");
    let mut r = Rig::open(name, hwdec);
    assert_eq!(r.settled(), 0, "{what}: first frame");

    eprintln!("{what}: play 2 s");
    let now = r.now();
    r.t.toggle(&r.h.core, now).unwrap();
    r.run_for(Duration::from_secs(2));
    let now = r.now();
    r.t.toggle(&r.h.core, now).unwrap();
    let played = r.settled();
    let pos = r.h.core.property_f64("time-pos").unwrap_or(0.0);
    assert!(
        (10..FRAMES).contains(&played),
        "{what}: frame {played} after 2 s of play"
    );
    assert!(
        (f64::from(played) * 0.04 - pos).abs() < 0.08,
        "{what}: shows frame {played} at time {pos}"
    );

    eprintln!("{what}: seek to the middle");
    let middle = FRAMES / 2;
    let now = r.now();
    r.t.seek(&r.h.core, f64::from(middle) * 0.04, now).unwrap();
    r.run_for(Duration::from_millis(300));
    assert_eq!(r.settled(), middle, "{what}: seek to the middle");

    eprintln!("{what}: step 10 frames");
    for i in 1..=10 {
        let now = r.now();
        r.t.step_forward(&r.h.core, now).unwrap();
        r.run_for(Duration::from_millis(120));
        assert_eq!(r.h.settled_frame(), middle + i, "{what}: step {i}");
    }
    r.pump();
    let decoder =
        r.h.core
            .property_string("hwdec-current")
            .filter(|d| d != "no")
            .unwrap_or_else(|| "software".into());
    metric(&format!(
        "{what}: played {played} frames in 2 s, decoder {decoder}"
    ));
    assert!(r.h.core.is_loaded(), "{what}: the file closed");
    assert!(r.failures.is_empty(), "{what}: {:#?}", r.failures);
}

#[test]
#[ignore = "long"]
fn prores_set_plays() {
    let _g = serial();
    for name in PRORES_SET {
        for hwdec in [false, true] {
            exercise(name, hwdec);
        }
    }
}
