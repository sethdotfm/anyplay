//! Transport: play, stop, exact seek, frame step, shuttle.
//!
//! The shuttle state machine and the seek coalescer are pure. `Transport` drives mpv through the
//! small `Backend` trait, so a fast test can count commands without libmpv. Time comes from the
//! caller (`now`, seconds), so tests use a fake clock.
//!
//! mpv's exact seek shows the first frame at or after the target. A target between two frames
//! shows the later one, so `Transport` aims a quarter frame before the start of the frame that
//! contains the time.

use crate::core::{Core, Error, ObserveFormat};
use crate::events::{Event, PropValue};

pub const SPEEDS: [u32; 4] = [1, 2, 4, 8];

/// Audio plays with pitch correction up to this speed (SPEC section 4.3).
pub const MAX_AUDIO_SPEED: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuttle {
    Stopped,
    Forward(u32),
    Backward(u32),
}

fn faster(speed: u32) -> u32 {
    SPEEDS
        .iter()
        .copied()
        .find(|&s| s > speed)
        .unwrap_or(*SPEEDS.last().unwrap())
}

impl Shuttle {
    /// L: forward at 1x, then each press doubles up to 8x. From backward it starts at 1x.
    pub fn press_l(self) -> Shuttle {
        match self {
            Shuttle::Forward(s) => Shuttle::Forward(faster(s)),
            _ => Shuttle::Forward(1),
        }
    }

    /// J: the same, backward.
    pub fn press_j(self) -> Shuttle {
        match self {
            Shuttle::Backward(s) => Shuttle::Backward(faster(s)),
            _ => Shuttle::Backward(1),
        }
    }

    /// K, and STOP in every state.
    pub fn stop(self) -> Shuttle {
        Shuttle::Stopped
    }

    /// Space.
    pub fn toggle(self) -> Shuttle {
        match self {
            Shuttle::Stopped => Shuttle::Forward(1),
            _ => Shuttle::Stopped,
        }
    }

    pub fn speed(self) -> u32 {
        match self {
            Shuttle::Stopped => 1,
            Shuttle::Forward(s) | Shuttle::Backward(s) => s,
        }
    }

    /// Sound is on only for forward play up to 2x. The meters show no level otherwise.
    pub fn audio_on(self) -> bool {
        matches!(self, Shuttle::Forward(s) if s <= MAX_AUDIO_SPEED)
    }

    pub fn is_playing(self) -> bool {
        self != Shuttle::Stopped
    }
}

/// Turns a stream of seek requests into few mpv seeks that end on the last request.
/// A seek goes out when the last one was long enough ago and mpv has finished it (or too long has
/// passed to wait for it).
#[derive(Debug, Default)]
pub struct SeekCoalescer {
    pending: Option<f64>,
    last_issue: Option<f64>,
    in_flight: bool,
}

impl SeekCoalescer {
    /// At most 25 seeks a second.
    pub const MIN_INTERVAL: f64 = 0.04;
    /// A lost `PlaybackRestart` must not block scrubbing for good.
    pub const MAX_WAIT: f64 = 0.25;

    pub fn request(&mut self, target: f64) {
        self.pending = Some(target);
    }

    /// The seek to send now, if any.
    pub fn poll(&mut self, now: f64) -> Option<f64> {
        let target = self.pending?;
        if let Some(last) = self.last_issue {
            let since = now - last;
            if since < Self::MIN_INTERVAL || (self.in_flight && since < Self::MAX_WAIT) {
                return None;
            }
        }
        self.pending = None;
        self.last_issue = Some(now);
        self.in_flight = true;
        Some(target)
    }

    /// mpv finished the seek that was in flight.
    pub fn restarted(&mut self) {
        self.in_flight = false;
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn clear(&mut self) {
        self.pending = None;
        self.in_flight = false;
    }
}

/// The mpv calls that transport makes.
pub trait Backend {
    fn command(&self, args: &[&str]) -> Result<(), Error>;
    fn set_property(&self, name: &str, value: &str) -> Result<(), Error>;
    fn property_f64(&self, name: &str) -> Option<f64>;
}

impl Backend for Core {
    fn command(&self, args: &[&str]) -> Result<(), Error> {
        Core::command(self, args)
    }
    fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
        Core::set_property(self, name, value)
    }
    fn property_f64(&self, name: &str) -> Option<f64> {
        Core::property_f64(self, name)
    }
}

#[derive(Debug)]
pub struct Transport {
    shuttle: Shuttle,
    seeks: SeekCoalescer,
    /// Seconds in one frame of the loaded file.
    frame_s: Option<f64>,
    /// Backward shuttle: the playhead that the seeks chase.
    back_pos: f64,
    last_tick: Option<f64>,
    seeks_sent: u64,
}

impl Default for Transport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport {
    pub fn new() -> Self {
        Transport {
            shuttle: Shuttle::Stopped,
            seeks: SeekCoalescer::default(),
            frame_s: None,
            back_pos: 0.0,
            last_tick: None,
            seeks_sent: 0,
        }
    }

    /// Asks the core for `eof-reached` changes. Call once after the core is created.
    pub fn observe(core: &Core) -> Result<(), Error> {
        core.observe("eof-reached", ObserveFormat::Flag)
    }

    pub fn shuttle(&self) -> Shuttle {
        self.shuttle
    }

    pub fn audio_on(&self) -> bool {
        self.shuttle.audio_on()
    }

    pub fn frame_duration(&self) -> Option<f64> {
        self.frame_s
    }

    /// How many `seek` commands this transport has sent.
    pub fn seeks_sent(&self) -> u64 {
        self.seeks_sent
    }

    /// Resets for a new file and reads its frame duration.
    pub fn file_loaded(&mut self, b: &impl Backend) {
        self.shuttle = Shuttle::Stopped;
        self.seeks.clear();
        self.last_tick = None;
        self.frame_s = b
            .property_f64("container-fps")
            .or_else(|| b.property_f64("estimated-vf-fps"))
            .filter(|f| *f > 0.0)
            .map(|f| 1.0 / f);
    }

    pub fn press_l(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, self.shuttle.press_l(), now)
    }

    pub fn press_j(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, self.shuttle.press_j(), now)
    }

    pub fn stop(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, self.shuttle.stop(), now)
    }

    pub fn toggle(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, self.shuttle.toggle(), now)
    }

    fn set(&mut self, b: &impl Backend, new: Shuttle, now: f64) -> Result<(), Error> {
        let old = self.shuttle;
        self.shuttle = new;
        if !matches!(new, Shuttle::Backward(_)) {
            // Seeks of a backward shuttle must not land after the stop or the forward play.
            self.seeks.clear();
        }
        match new {
            Shuttle::Stopped => {
                b.set_property("pause", "yes")?;
                b.set_property("speed", "1")?;
                b.set_property("mute", "no")?;
            }
            Shuttle::Forward(s) => {
                b.set_property("speed", &s.to_string())?;
                b.set_property("mute", if new.audio_on() { "no" } else { "yes" })?;
                b.set_property("pause", "no")?;
            }
            Shuttle::Backward(_) => {
                b.set_property("pause", "yes")?;
                b.set_property("speed", "1")?;
                b.set_property("mute", "yes")?;
                if !matches!(old, Shuttle::Backward(_)) {
                    self.back_pos = b.property_f64("time-pos").unwrap_or(0.0);
                }
                self.last_tick = Some(now);
            }
        }
        Ok(())
    }

    /// The seek target for a time: the start of the frame that holds it, a quarter frame early.
    pub fn aim(&self, t: f64) -> f64 {
        let t = t.max(0.0);
        match self.frame_s {
            Some(fd) => {
                let frame = (t / fd + 1e-3).floor();
                (frame * fd - fd / 4.0).max(0.0)
            }
            None => t,
        }
    }

    /// A scrub request. Many calls in a short time become a few seeks, and the last target is
    /// always sent.
    pub fn seek(&mut self, b: &impl Backend, t: f64, now: f64) -> Result<(), Error> {
        if matches!(self.shuttle, Shuttle::Backward(_)) {
            self.back_pos = t.max(0.0);
        }
        self.seeks.request(self.aim(t));
        self.pump(b, now)
    }

    /// Call on each UI update while the file is open. It sends a waiting seek and moves the
    /// backward shuttle.
    pub fn tick(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        if let Shuttle::Backward(s) = self.shuttle {
            let dt = self.last_tick.map_or(0.0, |l| (now - l).max(0.0));
            self.last_tick = Some(now);
            self.back_pos -= f64::from(s) * dt;
            if self.back_pos <= 0.0 {
                self.back_pos = 0.0;
                self.seeks.request(0.0);
                self.pump(b, now)?;
                // The start is reached: stop there. A rate-limited seek to 0 stays queued.
                let queued = self.seeks.has_pending();
                self.set(b, Shuttle::Stopped, now)?;
                if queued {
                    self.seeks.request(0.0);
                }
                return Ok(());
            }
            self.seeks.request(self.aim(self.back_pos));
        }
        self.pump(b, now)
    }

    fn pump(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        if let Some(t) = self.seeks.poll(now) {
            self.seeks_sent += 1;
            b.command(&["seek", &format!("{t:.6}"), "absolute+exact"])?;
        }
        Ok(())
    }

    /// Feed every core event here.
    pub fn on_event(&mut self, b: &impl Backend, ev: &Event, now: f64) -> Result<(), Error> {
        match ev {
            Event::FileLoaded => self.file_loaded(b),
            Event::PlaybackRestart => {
                self.seeks.restarted();
                self.pump(b, now)?;
            }
            Event::Property {
                name,
                value: PropValue::Flag(true),
            } if name == "eof-reached" && self.shuttle.is_playing() => {
                self.set(b, Shuttle::Stopped, now)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// +1 FRAME. Stops the shuttle first. Frame steps have no sound.
    pub fn step_forward(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, Shuttle::Stopped, now)?;
        b.command(&["frame-step"])
    }

    /// -1 FRAME.
    pub fn step_back(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, Shuttle::Stopped, now)?;
        b.command(&["frame-back-step"])
    }

    pub fn go_to_start(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, Shuttle::Stopped, now)?;
        self.seeks_sent += 1;
        b.command(&["seek", "0", "absolute+exact"])
    }

    /// Stops on the last frame. The file stays open (`keep-open`).
    pub fn go_to_end(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, Shuttle::Stopped, now)?;
        self.seeks_sent += 1;
        b.command(&["seek", "100", "absolute-percent+exact"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Mock {
        log: RefCell<Vec<String>>,
        time_pos: f64,
        fps: f64,
    }

    impl Backend for Mock {
        fn command(&self, args: &[&str]) -> Result<(), Error> {
            self.log.borrow_mut().push(args.join(" "));
            Ok(())
        }
        fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
            self.log.borrow_mut().push(format!("set {name} {value}"));
            Ok(())
        }
        fn property_f64(&self, name: &str) -> Option<f64> {
            match name {
                "time-pos" => Some(self.time_pos),
                "container-fps" => Some(self.fps),
                _ => None,
            }
        }
    }

    impl Mock {
        fn seeks(&self) -> Vec<String> {
            self.log
                .borrow()
                .iter()
                .filter(|l| l.starts_with("seek "))
                .cloned()
                .collect()
        }
        fn last_set(&self, name: &str) -> Option<String> {
            let p = format!("set {name} ");
            self.log
                .borrow()
                .iter()
                .rev()
                .find_map(|l| l.strip_prefix(&p).map(str::to_string))
        }
    }

    fn mock() -> Mock {
        Mock {
            fps: 25.0,
            ..Mock::default()
        }
    }

    #[test]
    fn shuttle_forward_speeds() {
        let mut s = Shuttle::Stopped;
        let mut seen = Vec::new();
        for _ in 0..6 {
            s = s.press_l();
            seen.push((s.speed(), s.audio_on()));
        }
        assert_eq!(
            seen,
            [
                (1, true),
                (2, true),
                (4, false),
                (8, false),
                (8, false),
                (8, false)
            ]
        );
    }

    #[test]
    fn shuttle_backward_has_no_audio_and_stays_at_8() {
        let mut s = Shuttle::Stopped;
        for want in [1, 2, 4, 8, 8] {
            s = s.press_j();
            assert_eq!((s, s.audio_on()), (Shuttle::Backward(want), false));
        }
    }

    #[test]
    fn shuttle_direction_change_restarts_at_1x() {
        assert_eq!(Shuttle::Forward(8).press_j(), Shuttle::Backward(1));
        assert_eq!(Shuttle::Backward(4).press_l(), Shuttle::Forward(1));
    }

    #[test]
    fn stop_cancels_shuttle() {
        let states = [
            Shuttle::Stopped,
            Shuttle::Forward(1),
            Shuttle::Forward(2),
            Shuttle::Forward(4),
            Shuttle::Forward(8),
            Shuttle::Backward(1),
            Shuttle::Backward(2),
            Shuttle::Backward(4),
            Shuttle::Backward(8),
        ];
        for s in states {
            assert_eq!(s.stop(), Shuttle::Stopped);
            assert_eq!(s.stop().speed(), 1);
            let m = mock();
            let mut t = Transport::new();
            t.set(&m, s, 0.0).unwrap();
            t.stop(&m, 0.1).unwrap();
            assert_eq!(t.shuttle(), Shuttle::Stopped);
            assert_eq!(m.last_set("speed").as_deref(), Some("1"));
            assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
            assert_eq!(m.last_set("mute").as_deref(), Some("no"));
        }
    }

    #[test]
    fn toggle_is_play_and_stop() {
        assert_eq!(Shuttle::Stopped.toggle(), Shuttle::Forward(1));
        assert_eq!(Shuttle::Forward(4).toggle(), Shuttle::Stopped);
        assert_eq!(Shuttle::Backward(2).toggle(), Shuttle::Stopped);
    }

    #[test]
    fn forward_speed_sets_mpv_speed_and_mute() {
        let m = mock();
        let mut t = Transport::new();
        let mut seen = Vec::new();
        for i in 0..5 {
            t.press_l(&m, f64::from(i)).unwrap();
            seen.push((
                m.last_set("speed").unwrap(),
                m.last_set("mute").unwrap(),
                m.last_set("pause").unwrap(),
            ));
        }
        let s = |a: &str, b: &str| (a.to_string(), b.to_string(), "no".to_string());
        assert_eq!(
            seen,
            [
                s("1", "no"),
                s("2", "no"),
                s("4", "yes"),
                s("8", "yes"),
                s("8", "yes")
            ]
        );
    }

    #[test]
    fn scrub_coalesces_seeks() {
        let m = mock();
        let mut t = Transport::new();
        t.file_loaded(&m);
        // 100 requests in 100 ms, one a millisecond, each with a tick.
        for i in 0..100 {
            let now = f64::from(i) / 1000.0;
            t.seek(&m, 1.0 + f64::from(i) * 0.01, now).unwrap();
            t.tick(&m, now).unwrap();
        }
        assert!(m.seeks().len() <= 3, "seeks in 100 ms: {:?}", m.seeks());
        // The last request still goes out, and it is the last one asked for.
        for i in 0..10 {
            t.tick(&m, 0.1 + f64::from(i) * 0.05).unwrap();
        }
        let last = m.seeks().pop().unwrap();
        let want = t.aim(1.0 + 99.0 * 0.01);
        assert_eq!(last, format!("seek {want:.6} absolute+exact"));
        assert!(m.seeks().len() <= 4);
    }

    #[test]
    fn coalescer_waits_for_restart_then_sends_the_latest() {
        let mut c = SeekCoalescer::default();
        c.request(1.0);
        assert_eq!(c.poll(0.0), Some(1.0));
        c.request(2.0);
        c.request(3.0);
        assert_eq!(c.poll(0.1), None, "first seek still in flight");
        c.restarted();
        assert_eq!(c.poll(0.1), Some(3.0));
        assert_eq!(c.poll(0.2), None, "nothing pending");
    }

    #[test]
    fn coalescer_does_not_wait_for_a_lost_restart() {
        let mut c = SeekCoalescer::default();
        c.request(1.0);
        c.poll(0.0);
        c.request(2.0);
        assert_eq!(c.poll(SeekCoalescer::MAX_WAIT + 0.01), Some(2.0));
    }

    #[test]
    fn coalescer_rate_limits_even_after_restart() {
        let mut c = SeekCoalescer::default();
        c.request(1.0);
        c.poll(0.0);
        c.restarted();
        c.request(2.0);
        assert_eq!(c.poll(0.01), None);
        assert_eq!(c.poll(SeekCoalescer::MIN_INTERVAL + 0.001), Some(2.0));
    }

    #[test]
    fn aim_is_a_quarter_frame_before_the_frame_start() {
        let m = mock();
        let mut t = Transport::new();
        t.file_loaded(&m);
        let fd = 0.04;
        // Anywhere inside frame 37 aims at frame 37.
        for x in [1.48, 1.49, 1.4999, 1.5199] {
            assert!((t.aim(x) - (37.0 * fd - fd / 4.0)).abs() < 1e-9, "{x}");
        }
        assert_eq!(t.aim(-1.0), 0.0);
        assert_eq!(t.aim(0.0), 0.0);
    }

    #[test]
    fn backward_shuttle_chases_the_playhead_and_stops_at_start() {
        let m = Mock {
            time_pos: 1.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.press_j(&m, 0.0).unwrap();
        assert_eq!(m.last_set("mute").as_deref(), Some("yes"));
        let mut now = 0.0;
        while t.shuttle() != Shuttle::Stopped && now < 5.0 {
            now += 0.05;
            t.tick(&m, now).unwrap();
            t.on_event(&m, &Event::PlaybackRestart, now).unwrap();
        }
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert!((0.9..1.2).contains(&now), "reached the start after {now} s");
        assert_eq!(m.seeks().last().unwrap(), "seek 0.000000 absolute+exact");
    }

    #[test]
    fn eof_stops_forward_shuttle() {
        let m = mock();
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        t.press_l(&m, 0.0).unwrap();
        t.press_l(&m, 0.0).unwrap();
        let ev = Event::Property {
            name: "eof-reached".into(),
            value: PropValue::Flag(true),
        };
        t.on_event(&m, &ev, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("speed").as_deref(), Some("1"));
    }

    #[test]
    fn frame_step_stops_the_shuttle() {
        let m = mock();
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        t.step_forward(&m, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.log.borrow().last().unwrap(), "frame-step");
        t.step_back(&m, 1.0).unwrap();
        assert_eq!(m.log.borrow().last().unwrap(), "frame-back-step");
    }
}
