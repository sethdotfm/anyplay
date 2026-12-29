//! The transport rig of the player long tests: a core with a software renderer, a `Transport`,
//! and the helpers that time what it draws.
#![allow(dead_code)]

use super::common::*;
use anyplay_player::options::ring_slots;
use anyplay_player::{RingLink, Screen, Transport};
use std::time::{Duration, Instant};

pub struct Rig {
    pub h: sw::Harness,
    pub t: Transport,
    pub clock: Instant,
    pub ring: Kept,
}

/// The renderer's side of a ring, with software pictures in place of textures.
pub struct Kept {
    pub link: RingLink,
    pictures: Vec<Vec<u8>>,
    last: Screen,
    /// The picture on screen.
    pub screen: Vec<u8>,
    /// A ring has shown a picture.
    pub used: bool,
}

impl Rig {
    pub fn open(name: &str) -> Rig {
        let h = sw::Harness::open(name);
        let mut t = Transport::new();
        Transport::observe(&h.core).unwrap();
        t.file_loaded(&h.core);
        let link = RingLink::default();
        t.set_ring_link(link.clone());
        Rig {
            h,
            t,
            clock: Instant::now(),
            ring: Kept {
                link,
                pictures: Vec::new(),
                last: Screen::Mpv,
                screen: Vec::new(),
                used: false,
            },
        }
    }

    pub fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// Drains events into the transport and ticks it.
    pub fn pump(&mut self) {
        self.pump_drew();
    }

    fn events_and_tick(&mut self) {
        while let Some(ev) = self.h.core.next_event(Duration::ZERO) {
            let now = self.now();
            self.t.on_event(&self.h.core, &ev, now).unwrap();
        }
        let now = self.now();
        self.t.tick(&self.h.core, now).unwrap();
    }

    pub fn run_for(&mut self, d: Duration) {
        let end = Instant::now() + d;
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    pub fn seek_and_settle(&mut self, t: f64) -> u32 {
        let now = self.now();
        self.t.seek(&self.h.core, t, now).unwrap();
        self.run_for(Duration::from_millis(250));
        self.h.settled_frame()
    }

    pub fn frame_estimate(&self) -> Option<i64> {
        self.h.core.property_i64("estimated-frame-number")
    }
}

/// Appends one line for `cargo xtask bench`, as the live latency test does.
pub fn report(line: &str) {
    use std::io::Write;
    println!("{line}");
    if let Some(p) = std::env::var_os("ANYPLAY_METRICS_FILE") {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }
}

/// A long-GOP clip (one keyframe in 250 frames) in the shared media folder, made once.
/// Every ffmpeg call is bounded by `-t`.
pub fn long_gop(name: &str, size: &str, secs: u32) -> String {
    let path = root().join("target/test-media").join(name);
    if !path.exists() {
        let tmp = path.with_extension("part.mp4");
        let status = std::process::Command::new(
            // CI sets the full FFmpeg here; the shipped one has no libx264.
            std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
        )
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size={size}:rate=25"))
        .args(["-t", &secs.to_string()])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-g", "250"])
        .args(["-keyint_min", "250", "-sc_threshold", "0", "-bf", "2"])
        .args(["-pix_fmt", "yuv420p", "-an"])
        .arg(&tmp)
        .status()
        .expect("ffmpeg");
        assert!(status.success(), "ffmpeg failed");
        std::fs::rename(&tmp, &path).unwrap();
    }
    name.to_owned()
}

/// Times of the pictures that a run drew, in seconds from its start.
pub struct Draws(pub Vec<f64>);

impl Draws {
    pub fn intervals(&self) -> Vec<f64> {
        self.0.windows(2).map(|w| w[1] - w[0]).collect()
    }

    /// The longest gap between two pictures, in ms.
    pub fn worst_gap_ms(&self) -> f64 {
        self.intervals().into_iter().fold(0.0, f64::max) * 1000.0
    }

    /// Spread of the gaps over their mean: 0 is perfectly even.
    pub fn gap_spread(&self) -> f64 {
        let v = self.intervals();
        if v.len() < 2 {
            return f64::INFINITY;
        }
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64;
        var.sqrt() / mean
    }
}

impl Rig {
    /// One UI update: a draw if one is due, events, the tick. Returns true on a new picture. The
    /// draw is first: the end of a seek can come just after its picture, and `drag` waits for both
    /// in one update.
    pub fn pump_drew(&mut self) -> bool {
        let drew = self.paint();
        self.events_and_tick();
        drew
    }

    /// One update in the order of the app, so the readout and the picture are of one moment.
    pub fn update(&mut self) {
        self.events_and_tick();
        self.paint();
    }

    /// The paint of the app's surface, with pictures in memory.
    fn paint(&mut self) -> bool {
        let (w, h) = (self.h.w as i32, self.h.h as i32);
        self.ring.link.set_picture((w, h), ring_slots(w, h));
        let screen = self.ring.link.screen();
        let changed = std::mem::replace(&mut self.ring.last, screen) != screen;
        let (due, new) = self.h.service_new();
        let k = &mut self.ring;
        if let Some(slot) = k.link.painted(new) {
            let need = k.pictures.len().max(slot + 1);
            k.pictures.resize(need, Vec::new());
            k.pictures[slot] = self.h.picture().to_vec();
            k.link.copied(&self.h.core).unwrap();
        }
        if screen != Screen::Kept {
            k.pictures.clear();
        }
        match screen {
            Screen::Mpv if due || changed => {
                k.screen = self.h.picture().to_vec();
                true
            }
            Screen::Kept => match k.link.shown() {
                Some(slot) if k.pictures[slot] != k.screen => {
                    k.screen.clone_from(&k.pictures[slot]);
                    k.used = true;
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// The pointer crosses the whole file in `secs`, 60 updates a second, then lifts. Returns the
    /// pictures drawn during the drag and the time from the lift to the exact picture, in ms.
    pub fn drag(&mut self, secs: f64) -> (Draws, f64) {
        let d = self.h.core.property_f64("duration").expect("duration");
        let start = Instant::now();
        let mut draws = Vec::new();
        let mut next = start;
        let mut last = 0.0;
        while start.elapsed().as_secs_f64() < secs {
            let f = start.elapsed().as_secs_f64() / secs;
            last = d * 0.98 * f;
            let now = self.now();
            self.t.scrub(&self.h.core, last, now).unwrap();
            if self.pump_drew() {
                draws.push(start.elapsed().as_secs_f64());
            }
            next += Duration::from_micros(16_667);
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        let lift = Instant::now();
        let now = self.now();
        self.t.seek(&self.h.core, last, now).unwrap();
        // The picture can come an update before the end of its seek, so the last picture before
        // the player goes quiet is the one that counts.
        let quiet = Duration::from_millis(100);
        let (mut drawn, mut busy) = (None, lift);
        while lift.elapsed() < Duration::from_secs(3) && busy.elapsed() < quiet {
            if self.pump_drew() {
                drawn = Some(lift.elapsed().as_secs_f64() * 1000.0);
                busy = Instant::now();
            }
            if self.t.seeking() {
                busy = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let landed = drawn.filter(|_| busy.elapsed() >= quiet);
        if landed.is_some() {
            self.assert_exact_picture(last);
        }
        (Draws(draws), landed.unwrap_or(3000.0))
    }

    /// The picture on screen is the one that a new exact seek to `t` draws.
    fn assert_exact_picture(&mut self, t: f64) {
        let shown = self.ring.screen.clone();
        let now = self.now();
        self.t.seek(&self.h.core, t, now).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        let mut drew = false;
        while (!drew || self.t.seeking()) && Instant::now() < end {
            drew |= self.pump_drew();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(drew && !self.t.seeking(), "no picture for the seek to {t}");
        assert!(shown == self.ring.screen, "not the picture of {t} s");
    }

    /// A backward play at `speed`x from `from` for `secs`. Returns the new pictures (mpv can
    /// ask for the same one again, which is no progress), and
    /// whether it ran on mpv's reverse play (a stop leaves it, so it is read before).
    pub fn rewind(&mut self, from: f64, speed: u32, secs: f64) -> (Draws, bool) {
        self.seek_and_settle(from);
        // A cold exact seek into a long GOP can outlast the settle: the old picture looks
        // stable. Time only the backward play, from a playhead that has landed.
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end
            && (self.t.seeking()
                || self
                    .h
                    .core
                    .property_f64("time-pos")
                    .is_none_or(|p| (p - from).abs() > 0.5))
        {
            self.pump_drew();
            std::thread::sleep(Duration::from_millis(8));
        }
        let now = self.now();
        for _ in 0..speed.ilog2() + 1 {
            self.t.press_j(&self.h.core, now).unwrap();
        }
        assert_eq!(self.t.speed(), -(speed as f32));
        let start = Instant::now();
        let mut draws = Vec::new();
        let mut last = Vec::new();
        while start.elapsed().as_secs_f64() < secs {
            if self.pump_drew() && last != self.ring.screen {
                last.clone_from(&self.ring.screen);
                draws.push(start.elapsed().as_secs_f64());
            }
            std::thread::sleep(Duration::from_micros(8_000));
        }
        let reversed = self.t.mpv_reverse();
        let now = self.now();
        self.t.stop(&self.h.core, now).unwrap();
        (Draws(draws), reversed)
    }
}
