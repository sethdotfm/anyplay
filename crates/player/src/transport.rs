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
use crate::gop_ring::{Gate, RingLink, RingRule, Step};
use crate::options::{DEMUXER_MAX_BACK_BYTES, backward_back_bytes, reversal_buffer_bytes};

pub const SPEEDS: [u32; 4] = [1, 2, 4, 8];

/// Audio plays with pitch correction up to this speed (SPEC section 4.3).
pub const MAX_AUDIO_SPEED: u32 = 2;

/// Range of a speed set from the speed button (SPEC section 4.3).
pub const MIN_SET_SPEED: f32 = 0.25;
pub const MAX_SET_SPEED: f32 = 4.0;

/// A backward play above this speed may chase with keyframe seeks, as a shuttle does.
pub const MAX_EXACT_BACK_SPEED: f32 = 2.0;

/// Seconds. Exact chase seeks slower than this cannot keep 10 pictures a second (SPEC 11), so
/// a fast backward play changes to keyframe seeks.
pub const SLOW_CHASE_S: f64 = 0.1;

/// So many slow seeks in a row make the change. One is a hiccup, and the change lasts for the file.
const SLOW_CHASES: u32 = 3;

/// Seconds. mpv reports the end of each seek; this only frees the drop gate if a report is lost.
const MPV_SEEK_LIMIT: f64 = 30.0;

/// How a backward play makes its pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackwardMode {
    /// The seek chain, and the ring of kept pictures when it is the faster one (`gop_ring`).
    #[default]
    Auto,
    /// Only the chain of seeks that chase the playhead.
    Seeks,
    /// mpv's `play-direction=backward`, only when one decoded GOP fits `REVERSAL_BUFFER_CAP`.
    /// Off in the app until a measure on the Mac shows it helps; tests and the bench select it.
    Mpv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuttle {
    Stopped,
    Forward(u32),
    Backward(u32),
}

fn faster(speed: u32) -> u32 {
    faster_than(speed as f32)
}

/// The next shuttle step above a speed, so L from 0.5x goes to 1x.
fn faster_than(speed: f32) -> u32 {
    SPEEDS
        .iter()
        .copied()
        .find(|&s| s as f32 > speed)
        .unwrap_or(*SPEEDS.last().unwrap())
}

/// The next shuttle step below a speed, or `None` when nothing is slower.
fn slower_than(speed: f32) -> Option<u32> {
    SPEEDS.iter().copied().rfind(|&s| (s as f32) < speed)
}

/// The shuttle step at or below a set speed. Only bookkeeping: mpv gets the set speed.
fn step_at(speed: f32) -> u32 {
    SPEEDS
        .iter()
        .copied()
        .rfind(|&s| s as f32 <= speed)
        .unwrap_or(SPEEDS[0])
}

/// One step slower in the same direction, or a stop when nothing is slower.
fn slowed(speed: f32, direction: fn(u32) -> Shuttle) -> Shuttle {
    slower_than(speed).map_or(Shuttle::Stopped, direction)
}

impl Shuttle {
    /// L: forward at 1x, then each press doubles up to 8x. During a backward play it slows
    /// that play, stops it at 1x, and the press after the stop plays forward.
    pub fn press_l(self) -> Shuttle {
        match self {
            Shuttle::Stopped => Shuttle::Forward(1),
            Shuttle::Forward(s) => Shuttle::Forward(faster(s)),
            Shuttle::Backward(s) => slowed(s as f32, Shuttle::Backward),
        }
    }

    /// J: the same, backward.
    pub fn press_j(self) -> Shuttle {
        match self {
            Shuttle::Stopped => Shuttle::Backward(1),
            Shuttle::Backward(s) => Shuttle::Backward(faster(s)),
            Shuttle::Forward(s) => slowed(s as f32, Shuttle::Forward),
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
/// Only the newest request waits; an older one is dropped. A seek goes out when the last one
/// was long enough ago and mpv has finished it. A seek in flight is never cut short for another
/// scrub step: a seek that takes longer than the step rate would otherwise be cancelled every
/// time and the picture would never change until the pointer lifts.
#[derive(Debug, Default)]
pub struct SeekCoalescer {
    pending: Option<f64>,
    /// The waiting seek is a scrub step or a shuttle chase, not a click or a release.
    pending_scrub: bool,
    last_issue: Option<f64>,
    in_flight: bool,
    /// The seek in flight was a scrub step or a shuttle chase.
    flight_scrub: bool,
    /// The seek in flight cut a stale chase short. It must finish, or fast backward play on slow
    /// seeks replaces each seek with the next and never shows a picture.
    flight_replaced_chase: bool,
    flight_target: Option<f64>,
    /// Seconds: the waiting chase target replaces a chase in flight that is further away than this.
    pending_preempt: Option<f64>,
}

impl SeekCoalescer {
    /// At most 60 seeks a second. The wait for `PlaybackRestart` is the real limit.
    pub const MIN_INTERVAL: f64 = 0.016;
    /// Only a lost `PlaybackRestart` ends a wait: a UHD seek of a long GOP takes seconds.
    pub const MAX_WAIT: f64 = 3.0;

    /// A click or a release: the final target, so it replaces a scrub step in flight.
    pub fn request(&mut self, target: f64) {
        self.pending = Some(target);
        self.pending_scrub = false;
        self.pending_preempt = None;
    }

    /// One step of a drag or of a shuttle: a newer step makes an older one stale.
    pub fn request_scrub(&mut self, target: f64) {
        self.pending = Some(target);
        self.pending_scrub = true;
        self.pending_preempt = None;
    }

    /// One step of a backward chase. With a GOP length in seconds, the step replaces a chase in
    /// flight once it is more than one GOP away: that seek decodes a GOP the play has left.
    pub fn request_chase(&mut self, target: f64, gop_s: Option<f64>) {
        self.request_scrub(target);
        self.pending_preempt = gop_s.filter(|g| g.is_finite() && *g > 0.0);
    }

    /// The seek to send now, if any.
    pub fn poll(&mut self, now: f64) -> Option<f64> {
        let target = self.pending?;
        let mut replaces_chase = false;
        if let Some(last) = self.last_issue {
            let since = now - last;
            // mpv drops the seek in flight when a new one arrives. A final target may do that to a
            // scrub step, which only costs a picture the operator no longer wants.
            let stale_chase = match (self.pending_preempt, self.flight_target) {
                (Some(gop), Some(flight)) => {
                    self.flight_scrub
                        && !self.flight_replaced_chase
                        && (flight - target).abs() > gop
                }
                _ => false,
            };
            let preempts = (!self.pending_scrub && self.flight_scrub) || stale_chase;
            if since < Self::MIN_INTERVAL || (self.in_flight && since < Self::MAX_WAIT && !preempts)
            {
                return None;
            }
            replaces_chase = self.in_flight && stale_chase;
        }
        self.pending = None;
        self.pending_preempt = None;
        self.flight_replaced_chase = replaces_chase;
        self.last_issue = Some(now);
        self.in_flight = true;
        self.flight_scrub = self.pending_scrub;
        self.flight_target = Some(target);
        Some(target)
    }

    /// The waiting click or release, to send at once: a command that follows starts from it. A
    /// waiting step of a drag or a chase stays.
    fn take_final(&mut self, now: f64) -> Option<f64> {
        if self.pending_scrub {
            return None;
        }
        let target = self.pending.take()?;
        self.last_issue = Some(now);
        self.in_flight = true;
        self.flight_scrub = false;
        self.flight_replaced_chase = false;
        self.flight_target = Some(target);
        Some(target)
    }

    /// mpv finished the seek that was in flight.
    pub fn restarted(&mut self) {
        self.in_flight = false;
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// A seek waits to go out or is in flight.
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.in_flight
    }

    pub fn clear(&mut self) {
        self.pending = None;
        self.pending_preempt = None;
        self.in_flight = false;
        self.flight_target = None;
    }
}

/// How a scrub drag seeks (SPEC 7.12). The release always seeks exact.
/// SPEED: keyframe seeks. QUALITY: exact seeks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrubMode {
    /// Keyframe seeks while the pointer drags: smooth on a large file, a nearby frame.
    #[default]
    Speed,
    /// Exact seeks all the way.
    Quality,
}

/// How far a time in whole ms can be before the start of its frame: half a ms for the frame and
/// half for the first frame, with some room. A quarter of a frame at 120 fps is 2 ms.
const MS_TIMES_SLACK_S: f64 = 0.0012;

/// The mpv calls that transport makes.
pub trait Backend {
    fn command(&self, args: &[&str]) -> Result<(), Error>;
    fn set_property(&self, name: &str, value: &str) -> Result<(), Error>;
    fn property_f64(&self, name: &str) -> Option<f64>;
    fn property_str(&self, _name: &str) -> Option<String> {
        None
    }
}

impl Backend for Core {
    // Async: transport runs on the thread that renders, and after a seek lands on a new frame the
    // mpv core waits for that render (200 ms timeout) before it takes the next command.
    fn command(&self, args: &[&str]) -> Result<(), Error> {
        Core::command_async(self, args)
    }
    fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
        Core::set_property(self, name, value)
    }
    fn property_f64(&self, name: &str) -> Option<f64> {
        Core::property_f64(self, name)
    }
    fn property_str(&self, name: &str) -> Option<String> {
        Core::property_string(self, name)
    }
}

#[derive(Debug)]
pub struct Transport {
    shuttle: Shuttle,
    seeks: SeekCoalescer,
    scrub_mode: ScrubMode,
    /// Kind of the waiting seek in `seeks`; the latest request decides.
    next_exact: bool,
    /// Magnitude set from the speed button. `None` plays at the shuttle step. J and L clear it,
    /// STOP keeps it for the next PLAY.
    set_speed: Option<f32>,
    /// Seconds in one frame of the loaded file.
    frame_s: Option<f64>,
    /// The file keeps its times in whole ms (Matroska, WebM).
    ms_times: bool,
    /// Seconds of the first frame: the frames start at whole frames from here.
    first_frame: f64,
    /// Backward shuttle: the playhead that the seeks chase.
    back_pos: f64,
    /// The seek target that the chase asked for last. The same frame is not asked for twice: a
    /// 1x backward play moves less than a frame between two ticks.
    last_chase: Option<f64>,
    /// The chain's playhead when the last trial of a ring began, and when that was.
    trial_from: Option<(f64, f64)>,
    last_tick: Option<f64>,
    seeks_sent: u64,
    /// IN and OUT in seconds while the loop is on. A forward play from outside it starts at IN.
    loop_range: Option<(f64, f64)>,
    backward_mode: BackwardMode,
    /// Seconds between two keyframes, when a scan or the caller knows it.
    gop_s: Option<f64>,
    /// When the exact chase seek in flight went out; its restart time tells if the chase keeps up.
    exact_chase_since: Option<f64>,
    /// Exact chase seeks in a row slower than `SLOW_CHASE_S`. It stays at `SLOW_CHASES`.
    slow_chases: u32,
    /// The last chase seek was a keyframe seek, so a stop must land on the exact frame.
    chase_keyframes: bool,
    /// This backward play runs on mpv's `play-direction=backward`.
    mpv_reverse: bool,
    /// When mpv began the seek it is in. Also the seeks that do not go through `seeks`: a loop
    /// wrap, a step back, START and END.
    mpv_seek: Option<f64>,
    /// mpv began or ended a seek since the last `take_seek_seen`.
    seek_seen: bool,
    /// Decides if a backward play shows kept pictures.
    ring: Gate,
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
            scrub_mode: ScrubMode::default(),
            next_exact: true,
            set_speed: None,
            frame_s: None,
            ms_times: false,
            first_frame: 0.0,
            back_pos: 0.0,
            last_chase: None,
            trial_from: None,
            last_tick: None,
            seeks_sent: 0,
            loop_range: None,
            backward_mode: BackwardMode::default(),
            gop_s: None,
            exact_chase_since: None,
            slow_chases: 0,
            chase_keyframes: false,
            mpv_reverse: false,
            mpv_seek: None,
            seek_seen: false,
            ring: Gate::default(),
        }
    }

    /// Selects how the next backward play makes its pictures.
    pub fn set_backward_mode(&mut self, mode: BackwardMode) {
        self.backward_mode = mode;
    }

    /// Seconds between two keyframes, from a packet scan. `None` when not known. A new file keeps
    /// the value, so the caller sets it for each file: mpv's `FileLoaded` may come after the scan.
    pub fn set_gop(&mut self, seconds: Option<f64>) {
        self.gop_s = seconds.filter(|g| g.is_finite() && *g > 0.0);
    }

    /// The value of `set_gop`.
    pub fn gop(&self) -> Option<f64> {
        self.gop_s
    }

    /// Seconds of the first frame, when the header probe or the scan gives it. A new file keeps
    /// the value, as with `set_gop`.
    pub fn set_first_frame(&mut self, seconds: f64) {
        self.first_frame = if seconds.is_finite() { seconds } else { 0.0 };
    }

    /// The backward play runs on mpv's `play-direction=backward`.
    pub fn mpv_reverse(&self) -> bool {
        self.mpv_reverse
    }

    /// The renderer's side of a ring. Without one, a backward play is the seek chain only.
    pub fn set_ring_link(&mut self, link: RingLink) {
        self.ring.set_link(link);
    }

    /// The limits of the gate. The app keeps the default ones.
    pub fn set_ring_rule(&mut self, rule: RingRule) {
        self.ring.set_rule(rule);
    }

    /// Nothing paints a hidden window, so no ring runs there.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.ring.set_hidden(hidden);
    }

    /// The backward play shows kept pictures.
    pub fn ring_play(&self) -> bool {
        self.ring.showing()
    }

    /// What the gate measured last: seconds of the slowest of three seeks, and of a picture.
    pub fn ring_pace(&self) -> (f64, f64) {
        self.ring.pace()
    }

    /// Seconds of the picture on screen. `mpv` is mpv's own position, which is elsewhere while a
    /// ring decodes.
    pub fn position(&self, mpv: Option<f64>) -> Option<f64> {
        self.ring.readout(mpv, self.frame_s.unwrap_or(0.04))
    }

    /// Seconds of the picture on screen while mpv is elsewhere: a ring decodes, or the seek after
    /// it has not landed.
    pub fn away_from_mpv(&self) -> Option<f64> {
        self.ring.position()
    }

    /// Call it for a change of the picture that is no new frame (zoom, LUT, captions): the kept
    /// pictures do not have it, so the seek chain goes on.
    pub fn picture_changed(&self) {
        self.ring.invalidate();
    }

    /// Asks the core for `eof-reached` changes. Call once after the core is created.
    pub fn observe(core: &Core) -> Result<(), Error> {
        core.observe("eof-reached", ObserveFormat::Flag)
    }

    pub fn shuttle(&self) -> Shuttle {
        self.shuttle
    }

    /// Sound is on only for forward play up to 2x, also at a set speed.
    pub fn audio_on(&self) -> bool {
        matches!(self.shuttle, Shuttle::Forward(_)) && self.magnitude() <= MAX_AUDIO_SPEED as f32
    }

    fn magnitude(&self) -> f32 {
        self.set_speed.unwrap_or(self.shuttle.speed() as f32)
    }

    /// The speed the readout shows. Negative is backward. While stopped it is the speed of the next PLAY.
    pub fn speed(&self) -> f32 {
        match self.shuttle {
            Shuttle::Backward(_) => -self.magnitude(),
            _ => self.magnitude(),
        }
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
        if matches!(self.shuttle, Shuttle::Backward(_)) {
            let _ = self.leave_backward(b);
        }
        self.ring.new_file();
        self.slow_chases = 0;
        self.chase_keyframes = false;
        self.exact_chase_since = None;
        self.shuttle = Shuttle::Stopped;
        self.set_speed = None;
        self.seeks.clear();
        self.mpv_seek = None;
        self.last_tick = None;
        self.loop_range = None;
        self.frame_s = b
            .property_f64("container-fps")
            .or_else(|| b.property_f64("estimated-vf-fps"))
            .filter(|f| *f > 0.0)
            .map(|f| 1.0 / f);
        self.ms_times = b.property_str("file-format").as_deref() == Some("mkv");
    }

    /// Sets the loop between IN and OUT, or clears it. mpv wraps at OUT only on a play that
    /// passes it, so `set` seeks to IN when a play starts outside the range.
    pub fn set_loop(&mut self, b: &impl Backend, range: Option<(f64, f64)>) -> Result<(), Error> {
        self.loop_range = range.filter(|(a, o)| a.is_finite() && o.is_finite() && a < o);
        match self.loop_range {
            Some((a, o)) => {
                b.set_property("ab-loop-a", &format!("{a:.6}"))?;
                b.set_property("ab-loop-b", &format!("{o:.6}"))
            }
            None => {
                b.set_property("ab-loop-a", "no")?;
                b.set_property("ab-loop-b", "no")
            }
        }
    }

    pub fn press_l(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        let new = match (self.shuttle, self.set_speed) {
            (Shuttle::Forward(_), Some(m)) => Shuttle::Forward(faster_than(m)),
            (Shuttle::Backward(_), Some(m)) => slowed(m, Shuttle::Backward),
            (s, _) => s.press_l(),
        };
        self.set_speed = None;
        self.set(b, new, now)
    }

    pub fn press_j(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        let new = match (self.shuttle, self.set_speed) {
            (Shuttle::Backward(_), Some(m)) => Shuttle::Backward(faster_than(m)),
            (Shuttle::Forward(_), Some(m)) => slowed(m, Shuttle::Forward),
            (s, _) => s.press_j(),
        };
        self.set_speed = None;
        self.set(b, new, now)
    }

    /// PLAY: forward at the set speed, or 1x. Nothing changes during a forward play.
    pub fn play(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        match self.shuttle {
            Shuttle::Forward(_) => Ok(()),
            Shuttle::Stopped => self.set(b, Shuttle::Forward(1), now),
            Shuttle::Backward(_) => {
                self.set_speed = None;
                self.set(b, Shuttle::Forward(1), now)
            }
        }
    }

    /// The speed button. The sign picks the direction of a play that runs. While stopped the
    /// speed waits for the next PLAY. Clamped to the set range; zero and NaN do nothing.
    pub fn set_speed(&mut self, b: &impl Backend, speed: f32, now: f64) -> Result<(), Error> {
        if !speed.is_finite() || speed == 0.0 {
            return Ok(());
        }
        let m = speed.abs().clamp(MIN_SET_SPEED, MAX_SET_SPEED);
        self.set_speed = Some(m);
        let new = match self.shuttle {
            Shuttle::Stopped => return Ok(()),
            _ if speed < 0.0 => Shuttle::Backward(step_at(m)),
            _ => Shuttle::Forward(step_at(m)),
        };
        self.set(b, new, now)
    }

    /// K. Never seeks, so a second press leaves the frame where it is.
    pub fn pause(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.halt(b, self.shuttle.stop(), now)
    }

    /// Stops a play. A backward play that showed keyframes seeks once to the exact frame of the
    /// playhead, so the picture that stays is the frame the readout names.
    fn halt(&mut self, b: &impl Backend, new: Shuttle, now: f64) -> Result<(), Error> {
        let land = matches!(self.shuttle, Shuttle::Backward(_)) && self.chase_keyframes;
        let at = self.back_pos;
        self.set(b, new, now)?;
        if land && new == Shuttle::Stopped {
            self.request(at, true, false);
            self.pump(b, now)?;
        }
        Ok(())
    }

    /// The PAUSE button. A press while already stopped goes to the first frame (IN with a range)
    /// and stays paused.
    pub fn stop(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        let was_stopped = self.shuttle == Shuttle::Stopped;
        self.halt(b, self.shuttle.stop(), now)?;
        if was_stopped {
            self.seeks_sent += 1;
            b.command(&["seek", &self.home(), "absolute+exact"])?;
        }
        Ok(())
    }

    /// Where a stop or a restart goes: IN while the loop is on, else the first frame.
    fn home(&self) -> String {
        match self.loop_range {
            Some((a, _)) => format!("{a:.6}"),
            None => "0".to_owned(),
        }
    }

    /// The playhead is on the last frame. A frame and a half of slack covers the early aim of
    /// a seek and a time-pos that rests on the end.
    fn at_end(&self, b: &impl Backend, pos: Option<f64>) -> bool {
        let (Some(pos), Some(duration)) = (pos, b.property_f64("duration")) else {
            return false;
        };
        duration > 0.0 && pos >= duration - 1.5 * self.frame_s.unwrap_or(0.04)
    }

    pub fn toggle(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.halt(b, self.shuttle.toggle(), now)
    }

    /// The file is one frame long. mpv is at its end from the open on, so no event would end a play.
    fn one_frame(&self, b: &impl Backend) -> bool {
        b.property_f64("duration")
            .is_some_and(|d| d > 0.0 && d < 1.5 * self.frame_s.unwrap_or(0.04))
    }

    fn set(&mut self, b: &impl Backend, new: Shuttle, now: f64) -> Result<(), Error> {
        let old = self.shuttle;
        let new = if new.is_playing() && self.one_frame(b) {
            Shuttle::Stopped
        } else {
            new
        };
        self.shuttle = new;
        self.last_chase = None;
        // mpv has not taken the click yet, so its `time-pos` is still the place before.
        let clicked = self.seeks.take_final(now);
        if let Some(t) = clicked {
            self.seeks_sent += 1;
            b.command(&["seek", &format!("{t:.6}"), "absolute+exact"])?;
        }
        let ring_ends = match new {
            Shuttle::Backward(_) => {
                self.magnitude() > MAX_EXACT_BACK_SPEED
                    || !self.ring.takes_speed(f64::from(self.magnitude()))
            }
            _ => true,
        };
        if ring_ends && let Some(at) = self.ring.leave(b, now)? {
            // mpv stands on the last frame it decoded for the ring.
            self.back_pos = at;
            if !matches!(new, Shuttle::Backward(_)) {
                self.seeks_sent += 1;
                b.command(&["seek", &format!("{:.6}", self.aim(at)), "absolute+exact"])?;
            }
        }
        let shown = self.ring.position();
        let playhead = || clicked.or(shown).or_else(|| b.property_f64("time-pos"));
        if !matches!(new, Shuttle::Backward(_)) {
            // Seeks of a backward shuttle must not land after the stop or the forward play.
            self.seeks.clear();
            if matches!(old, Shuttle::Backward(_)) {
                self.leave_backward(b)?;
            }
        }
        match new {
            Shuttle::Stopped => {
                b.set_property("pause", "yes")?;
                b.set_property("speed", "1")?;
                b.set_property("mute", "no")?;
            }
            Shuttle::Forward(_) => {
                if !matches!(old, Shuttle::Forward(_)) {
                    let restart = match self.loop_range {
                        Some((a, o)) => {
                            let at = playhead().unwrap_or(a);
                            at < a || at >= o || self.at_end(b, playhead())
                        }
                        None => self.at_end(b, playhead()),
                    };
                    if restart {
                        self.seeks_sent += 1;
                        b.command(&["seek", &self.home(), "absolute+exact"])?;
                    }
                }
                b.set_property("speed", &self.magnitude().to_string())?;
                b.set_property("mute", if self.audio_on() { "no" } else { "yes" })?;
                b.set_property("pause", "no")?;
            }
            Shuttle::Backward(_) => {
                b.set_property("mute", "yes")?;
                if !matches!(old, Shuttle::Backward(_)) {
                    self.back_pos = playhead().unwrap_or(0.0);
                    self.enter_backward(b)?;
                }
                if self.mpv_reverse {
                    b.set_property("speed", &self.magnitude().to_string())?;
                    b.set_property("pause", "no")?;
                } else if !self.ring.playing() {
                    // `pause` would take back the frame step of a ring.
                    b.set_property("pause", "yes")?;
                    b.set_property("speed", "1")?;
                }
                self.last_tick = Some(now);
            }
        }
        Ok(())
    }

    /// Frame size and GOP of the file as mpv decodes them, for the reversal buffer.
    fn decoded_gop_bytes(&self, b: &impl Backend) -> Option<u64> {
        let w = b.property_f64("width")?;
        let h = b.property_f64("height")?;
        let frames = (self.gop_s? / self.frame_s?).ceil();
        reversal_buffer_bytes(w, h, frames)
    }

    /// A seek back reads the GOP from the cache, not the disk. mpv's reverse play is used only
    /// when selected and one decoded GOP fits its buffer cap.
    fn enter_backward(&mut self, b: &impl Backend) -> Result<(), Error> {
        self.chase_keyframes = false;
        self.exact_chase_since = None;
        self.ring.new_play();
        let back = backward_back_bytes(b.property_f64("video-bitrate"), self.gop_s);
        b.set_property("demuxer-max-back-bytes", &back.to_string())?;
        if self.backward_mode == BackwardMode::Mpv
            && let Some(buffer) = self.decoded_gop_bytes(b)
        {
            self.seeks.clear();
            b.set_property("video-reversal-buffer", &buffer.to_string())?;
            b.set_property("play-direction", "backward")?;
            self.mpv_reverse = true;
        }
        Ok(())
    }

    fn leave_backward(&mut self, b: &impl Backend) -> Result<(), Error> {
        if self.mpv_reverse {
            self.mpv_reverse = false;
            b.set_property("play-direction", "forward")?;
        }
        self.exact_chase_since = None;
        b.set_property(
            "demuxer-max-back-bytes",
            &DEMUXER_MAX_BACK_BYTES.to_string(),
        )
    }

    /// The seek target for a time: the start of the frame that holds it, a quarter frame early.
    pub fn aim(&self, t: f64) -> f64 {
        let t = t.max(0.0);
        match self.frame_s {
            Some(fd) => {
                let slack = if self.ms_times {
                    MS_TIMES_SLACK_S
                } else {
                    fd * 1e-3
                };
                let frame = ((t - self.first_frame + slack) / fd).floor();
                (self.first_frame + frame * fd - fd / 4.0).max(0.0)
            }
            None => t,
        }
    }

    pub fn set_scrub_mode(&mut self, mode: ScrubMode) {
        self.scrub_mode = mode;
    }

    /// A seek or scrub is waiting or in flight.
    pub fn seeking(&self) -> bool {
        self.seeks.busy() || self.mpv_seek.is_some() || self.ring.busy()
    }

    /// True once after mpv began or ended a seek, also when both came before this call.
    pub fn take_seek_seen(&mut self) -> bool {
        std::mem::take(&mut self.seek_seen)
    }

    /// An exact seek: a click, or the release of a scrub. Many calls in a short time become a
    /// few seeks, and the last target is always sent.
    pub fn seek(&mut self, b: &impl Backend, t: f64, now: f64) -> Result<(), Error> {
        self.leave_ring_for(b, t, now)?;
        self.request(t, true, false);
        self.pump(b, now)
    }

    /// A seek while the pointer drags. SPEED asks for the nearest keyframe, which decodes far
    /// less than an exact frame; the release then seeks exact.
    pub fn scrub(&mut self, b: &impl Backend, t: f64, now: f64) -> Result<(), Error> {
        self.leave_ring_for(b, t, now)?;
        self.request(t, self.scrub_mode == ScrubMode::Quality, true);
        self.pump(b, now)
    }

    /// The operator goes to `t`: the kept pictures are of the place before.
    fn leave_ring_for(&mut self, b: &impl Backend, t: f64, now: f64) -> Result<(), Error> {
        self.ring.leave(b, now)?;
        self.ring.hold_at(t.max(0.0));
        Ok(())
    }

    fn request(&mut self, t: f64, exact: bool, scrub: bool) {
        self.last_chase = None;
        if matches!(self.shuttle, Shuttle::Backward(_)) {
            self.back_pos = t.max(0.0);
        }
        self.next_exact = exact;
        let target = if exact { self.aim(t) } else { t.max(0.0) };
        if scrub {
            self.seeks.request_scrub(target);
        } else {
            self.seeks.request(target);
        }
    }

    /// Call on each UI update while the file is open. It sends a waiting seek and moves the
    /// backward shuttle.
    pub fn tick(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.mpv_seek = self.mpv_seek.filter(|since| now - since < MPV_SEEK_LIMIT);
        self.ring.update(now);
        if self.mpv_reverse {
            // mpv moves the playhead itself; the start of the file ends the play as an EOF.
            return self.pump(b, now);
        }
        if let Shuttle::Backward(_) = self.shuttle {
            let dt = self.last_tick.map_or(0.0, |l| (now - l).max(0.0));
            self.last_tick = Some(now);
            if self.ring_tick(b, now)? {
                return Ok(());
            }
            self.back_pos -= f64::from(self.magnitude()) * dt;
            if self.back_pos <= 0.0 {
                self.back_pos = 0.0;
                self.next_exact = true;
                self.seeks.request(0.0);
                self.pump(b, now)?;
                // The start is reached: stop there. This also sends a rate-limited seek to 0.
                return self.set(b, Shuttle::Stopped, now);
            }
            let aim = self.aim(self.back_pos);
            if self.last_chase != Some(aim) {
                self.last_chase = Some(aim);
                let keyframes =
                    self.slow_chases >= SLOW_CHASES && self.magnitude() > MAX_EXACT_BACK_SPEED;
                self.next_exact = !keyframes;
                self.chase_keyframes = keyframes;
                let target = if keyframes { self.back_pos } else { aim };
                self.seeks.request_chase(target, self.gop_s);
            }
        }
        self.pump(b, now)
    }

    /// Moves the ring, or starts one that is due. False when the seek chain makes the picture.
    fn ring_tick(&mut self, b: &impl Backend, now: f64) -> Result<bool, Error> {
        let speed = f64::from(self.magnitude());
        if self.ring.playing() {
            match self.ring.tick(b, &mut self.back_pos, speed, now)? {
                Step::Running => return Ok(true),
                Step::AtStart => {
                    self.set(b, Shuttle::Stopped, now)?;
                    return Ok(true);
                }
                Step::Leave { .. } => {
                    let took_over = self.ring.showing();
                    let shown = self.ring.leave(b, now)?;
                    self.back_pos = match (took_over, self.trial_from) {
                        // The chain keeps its time: a trial is one more slow seek to it.
                        (false, Some((at, since))) => (at - speed * (now - since)).max(0.0),
                        // The chain goes on from the picture on screen.
                        _ => shown.unwrap_or(self.back_pos),
                    };
                    self.last_chase = None;
                    return Ok(false);
                }
            }
        }
        if let Some(frame_s) = self.frame_s
            && self.ring.is_due()
            && let end = (self.loop_range.map(|l| l.1))
                .or_else(|| b.property_f64("duration"))
                .unwrap_or(f64::INFINITY)
            && let Some(shown) = self.ring.start_due(b, frame_s, end, now)?
        {
            self.trial_from = Some((self.back_pos, now));
            self.back_pos = shown;
            self.seeks.clear();
            // The first chunk is asked for in the next update.
            return Ok(true);
        }
        Ok(self.ring.is_due())
    }

    fn pump(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        if self.last_chase.is_some() && self.ring.waits_for_chain() {
            return Ok(());
        }
        if let Some(t) = self.seeks.poll(now) {
            self.seeks_sent += 1;
            let chase = matches!(self.shuttle, Shuttle::Backward(_)) && self.next_exact;
            // A replaced chase keeps its start, so the wait for a picture still counts as slow.
            // The first seek after a ring also waits for what mpv still does for it.
            let timed = chase && !self.ring.busy();
            self.exact_chase_since = timed.then(|| self.exact_chase_since.unwrap_or(now));
            if chase {
                self.ring.chase_sent(t);
            }
            let how = if self.next_exact {
                "absolute+exact"
            } else {
                "absolute+keyframes"
            };
            b.command(&["seek", &format!("{t:.6}"), how])?;
        }
        Ok(())
    }

    /// Feed every core event here.
    pub fn on_event(&mut self, b: &impl Backend, ev: &Event, now: f64) -> Result<(), Error> {
        match ev {
            Event::FileLoaded => self.file_loaded(b),
            Event::Seek => {
                self.mpv_seek = Some(now);
                self.seek_seen = true;
                self.ring.seek_begins();
            }
            // A filter came or went, as when mpv drops a LUT filter that failed.
            Event::VideoReconfig => self.ring.invalidate(),
            Event::PlaybackRestart => {
                self.seek_seen |= self.mpv_seek.take().is_some();
                let frame_s = self.frame_s.unwrap_or(0.04);
                self.ring.restarted(b, frame_s);
                if self.ring.playing() {
                    return Ok(());
                }
                self.seeks.restarted();
                if let Some(since) = self.exact_chase_since.take() {
                    if self.slow_chases < SLOW_CHASES {
                        let slow = now - since > SLOW_CHASE_S;
                        self.slow_chases = if slow { self.slow_chases + 1 } else { 0 };
                    }
                    let speed = self.magnitude();
                    if self.backward_mode == BackwardMode::Auto
                        && self.last_chase.is_some()
                        && speed <= MAX_EXACT_BACK_SPEED
                    {
                        let speed = f64::from(speed);
                        self.ring.chase_landed(b, now - since, frame_s, speed);
                    }
                }
                if !self.ring.is_due() {
                    self.pump(b, now)?;
                }
            }
            Event::Property {
                name,
                value: PropValue::Flag(true),
            } if name == "eof-reached" && self.shuttle.is_playing() && !self.ring.busy() => {
                match self.loop_range {
                    // A loop whose OUT is the end of the file: mpv reaches the end first.
                    Some((a, _)) if matches!(self.shuttle, Shuttle::Forward(_)) => {
                        self.seeks_sent += 1;
                        b.command(&["seek", &format!("{a:.6}"), "absolute+exact"])?;
                        b.set_property("pause", "no")?;
                    }
                    _ => self.set(b, Shuttle::Stopped, now)?,
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// +1 FRAME. Stops the shuttle first. Frame steps have no sound.
    pub fn step_forward(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.step(b, 1.0, "frame-step", now)
    }

    /// -1 FRAME.
    pub fn step_back(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.step(b, -1.0, "frame-back-step", now)
    }

    /// After a ring, mpv's own frame steps would count from a landing seek that may still run: a
    /// seek to the neighbor of the frame on screen is exact either way.
    fn step(
        &mut self,
        b: &impl Backend,
        frames: f64,
        command: &str,
        now: f64,
    ) -> Result<(), Error> {
        let from = self.ring.position().zip(self.frame_s);
        self.set(b, Shuttle::Stopped, now)?;
        let Some((at, frame)) = from else {
            return b.command(&[command]);
        };
        let to = (at + frames * frame).max(0.0);
        self.ring.hold_at(to);
        self.seeks_sent += 1;
        b.command(&["seek", &format!("{:.6}", self.aim(to)), "absolute+exact"])
    }

    pub fn go_to_start(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.set(b, Shuttle::Stopped, now)?;
        self.seeks_sent += 1;
        b.command(&["seek", "0", "absolute+exact"])
    }

    /// Return: the first frame of the file (not IN), and the play state and speed stay. A backward
    /// play is at the start at once, so its next tick stops there.
    pub fn restart(&mut self, b: &impl Backend, now: f64) -> Result<(), Error> {
        self.leave_ring_for(b, 0.0, now)?;
        self.seeks.clear();
        self.last_chase = None;
        self.back_pos = 0.0;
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
    use crate::gop_ring::Screen;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Mock {
        log: RefCell<Vec<String>>,
        time_pos: f64,
        fps: f64,
        duration: Option<f64>,
        format: &'static str,
        /// Other numeric properties, such as `video-bitrate`, `width` and `height`.
        props: Vec<(&'static str, f64)>,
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
                "duration" => self.duration,
                n => self.props.iter().find(|(k, _)| *k == n).map(|(_, v)| *v),
            }
        }
        fn property_str(&self, name: &str) -> Option<String> {
            (name == "file-format").then(|| self.format.to_owned())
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
    fn forward_press_steps_1_2_4() {
        let m = mock();
        let mut t = Transport::new();
        let mut seen = Vec::new();
        for i in 0..4 {
            t.press_l(&m, f64::from(i)).unwrap();
            seen.push(t.speed());
        }
        assert_eq!(seen, [1.0, 2.0, 4.0, 8.0]);
        assert_eq!(m.last_set("speed").as_deref(), Some("8"));
    }

    #[test]
    fn backward_press_steps_in_reverse() {
        let m = mock();
        let mut t = Transport::new();
        let mut seen = Vec::new();
        for i in 0..4 {
            t.press_j(&m, f64::from(i)).unwrap();
            seen.push(t.speed());
        }
        assert_eq!(seen, [-1.0, -2.0, -4.0, -8.0]);
    }

    #[test]
    fn opposite_press_slows_then_stops_then_reverses() {
        // Forward at 4x, then J: 2x, 1x, stopped, and only then backward at 1x.
        let m = mock();
        let mut t = Transport::new();
        for i in 0..3 {
            t.press_l(&m, f64::from(i)).unwrap();
        }
        assert_eq!(t.shuttle(), Shuttle::Forward(4));
        let mut seen = Vec::new();
        for i in 0..4 {
            t.press_j(&m, 3.0 + f64::from(i)).unwrap();
            seen.push(t.shuttle());
        }
        assert_eq!(
            seen,
            [
                Shuttle::Forward(2),
                Shuttle::Forward(1),
                Shuttle::Stopped,
                Shuttle::Backward(1)
            ]
        );
        // The same rule the other way.
        t.press_j(&m, 8.0).unwrap();
        t.press_j(&m, 9.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Backward(4));
        let mut seen = Vec::new();
        for i in 0..4 {
            t.press_l(&m, 10.0 + f64::from(i)).unwrap();
            seen.push(t.shuttle());
        }
        assert_eq!(
            seen,
            [
                Shuttle::Backward(2),
                Shuttle::Backward(1),
                Shuttle::Stopped,
                Shuttle::Forward(1)
            ]
        );
    }

    #[test]
    fn opposite_press_from_a_set_speed_slows_below_it() {
        let m = mock();
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        t.set_speed(&m, 2.5, 0.0).unwrap();
        t.press_j(&m, 1.0).unwrap();
        assert_eq!(t.speed(), 2.0);
        t.set_speed(&m, 0.5, 2.0).unwrap();
        t.press_j(&m, 3.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped, "nothing is slower than 0.5x");
        assert_eq!(t.speed(), 1.0, "a stop clears the set speed");
    }

    #[test]
    fn pause_press_while_paused_plays_forward() {
        let m = mock();
        let mut t = Transport::new();
        t.toggle(&m, 0.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Forward(1));
        t.toggle(&m, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
        t.toggle(&m, 2.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Forward(1));
        // A backward play pauses too, and the next press goes forward.
        t.press_j(&m, 3.0).unwrap();
        t.press_j(&m, 3.5).unwrap();
        t.toggle(&m, 4.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        t.toggle(&m, 5.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Forward(1));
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
        // The last request still goes out once mpv has the picture, and it is the last one asked for.
        t.on_event(&m, &Event::PlaybackRestart, 0.1).unwrap();
        for i in 0..10 {
            t.tick(&m, 0.1 + f64::from(i) * 0.05).unwrap();
        }
        let last = m.seeks().pop().unwrap();
        let want = t.aim(1.0 + 99.0 * 0.01);
        assert_eq!(last, format!("seek {want:.6} absolute+exact"));
        assert!(m.seeks().len() <= 4);
    }

    #[test]
    fn a_seek_outside_the_coalescer_counts_as_a_seek() {
        let m = mock();
        let mut t = Transport::new();
        t.go_to_end(&m, 0.0).unwrap();
        t.on_event(&m, &Event::Seek, 0.1).unwrap();
        assert!(t.seeking());
        t.on_event(&m, &Event::PlaybackRestart, 0.2).unwrap();
        assert!(!t.seeking());
        // The start and the end can both come before the next update of the drop counter.
        assert!(t.take_seek_seen());
        assert!(!t.take_seek_seen());
        // A lost restart does not keep the gate closed.
        t.on_event(&m, &Event::Seek, 1.0).unwrap();
        t.tick(&m, 1.1).unwrap();
        assert!(t.seeking());
        t.tick(&m, 1.0 + MPV_SEEK_LIMIT).unwrap();
        assert!(!t.seeking());
        // Nor does it outlive its file.
        t.on_event(&m, &Event::Seek, 40.0).unwrap();
        t.on_event(&m, &Event::FileLoaded, 40.1).unwrap();
        assert!(!t.seeking());
    }

    #[test]
    fn a_slow_seek_keeps_the_gate_closed_to_its_end() {
        let m = mock();
        let mut t = Transport::new();
        t.on_event(&m, &Event::Seek, 1.0).unwrap();
        assert!(t.take_seek_seen());
        t.tick(&m, 6.0).unwrap();
        assert!(t.seeking(), "a UHD seek of a long GOP takes seconds");
        t.on_event(&m, &Event::PlaybackRestart, 6.1).unwrap();
        assert!(!t.seeking());
        assert!(t.take_seek_seen(), "the settle time counts from the end");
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
    fn coalescer_limits_hold_hours_after_the_start() {
        let t0 = 7200.0;
        let mut c = SeekCoalescer::default();
        assert!(!c.busy());
        c.request_scrub(1.0);
        assert_eq!(c.poll(t0), Some(1.0));
        assert!(c.busy(), "in flight");
        c.request_scrub(2.0);
        assert_eq!(c.poll(t0 + 0.2), None, "the first seek is still in flight");
        assert_eq!(c.poll(t0 + SeekCoalescer::MAX_WAIT + 0.01), Some(2.0));
        c.restarted();
        assert!(!c.busy());
        c.request_scrub(3.0);
        assert!(c.busy(), "waiting");
        let soon = t0 + SeekCoalescer::MAX_WAIT + 0.01 + SeekCoalescer::MIN_INTERVAL / 2.0;
        assert_eq!(c.poll(soon), None, "too soon after the last seek");
        assert_eq!(c.poll(soon + SeekCoalescer::MIN_INTERVAL), Some(3.0));
    }

    #[test]
    fn backward_play_shows_the_first_frame_right_after_another_seek() {
        let m = Mock {
            time_pos: 0.5,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        for _ in 0..4 {
            t.press_j(&m, 0.0).unwrap();
        }
        // At 8x the play is on frame 1, then at the start 10 ms later: too soon for a step of the
        // chase, but the stop sends its last seek at once.
        t.tick(&m, 0.055).unwrap();
        assert_eq!(m.seeks(), ["seek 0.030000 absolute+exact"]);
        t.tick(&m, 0.065).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        t.tick(&m, 0.1).unwrap();
        assert_eq!(
            m.seeks(),
            [
                "seek 0.030000 absolute+exact",
                "seek 0.000000 absolute+exact"
            ]
        );
    }

    #[test]
    fn a_new_file_starts_with_its_own_rate_and_no_old_seek() {
        let mut t = Transport::new();
        let old = mock();
        t.on_event(&old, &Event::FileLoaded, 0.0).unwrap();
        assert!(!t.seeking());
        t.seek(&old, 1.0, 1.0).unwrap();
        t.seek(&old, 2.0, 1.001).unwrap();
        assert!(t.seeking());

        let new = Mock {
            fps: 50.0,
            ..mock()
        };
        t.on_event(&new, &Event::FileLoaded, 2.0).unwrap();
        assert_eq!(t.frame_duration(), Some(0.02));
        t.tick(&new, 9.0).unwrap();
        assert!(new.seeks().is_empty(), "{:?}", new.seeks());
        assert!(!t.seeking());
        // A speed that is not one leaves the next play at 1x.
        for speed in [0.0, f32::NAN, f32::INFINITY] {
            t.set_speed(&new, speed, 9.0).unwrap();
            assert_eq!(t.speed(), 1.0, "{speed}");
        }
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
    fn scrub_drops_stale_seeks() {
        let (m, mut t) = loaded();
        t.scrub(&m, 1.0, 0.0).unwrap();
        // The pointer keeps moving while the first seek runs: 50 steps, none goes out.
        for i in 1..=50 {
            t.scrub(&m, 1.0 + f64::from(i) * 0.1, f64::from(i) * 0.01)
                .unwrap();
        }
        assert_eq!(m.seeks().len(), 1, "{:?}", m.seeks());
        // When mpv has the first picture, only the newest step goes out.
        t.on_event(&m, &Event::PlaybackRestart, 0.6).unwrap();
        let seeks = m.seeks();
        assert_eq!(seeks.len(), 2, "{seeks:?}");
        assert_eq!(seeks[1], "seek 6.000000 absolute+keyframes");
        // Nothing older is left behind it.
        t.on_event(&m, &Event::PlaybackRestart, 0.7).unwrap();
        assert_eq!(m.seeks().len(), 2);
    }

    #[test]
    fn a_slow_scrub_seek_is_not_cut_short() {
        let mut c = SeekCoalescer::default();
        c.request_scrub(1.0);
        assert_eq!(c.poll(0.0), Some(1.0));
        c.request_scrub(2.0);
        // A UHD seek of a long GOP: 1.5 s later it still runs, and a new step must not cancel it.
        assert_eq!(c.poll(1.5), None);
        c.restarted();
        assert_eq!(c.poll(1.5), Some(2.0));
    }

    #[test]
    fn a_release_replaces_a_scrub_step_in_flight() {
        let mut c = SeekCoalescer::default();
        c.request_scrub(1.0);
        assert_eq!(c.poll(0.0), Some(1.0));
        c.request(2.0);
        assert_eq!(c.poll(SeekCoalescer::MIN_INTERVAL + 0.001), Some(2.0));
        // Two clicks in a row still wait for each other.
        c.request(3.0);
        assert_eq!(c.poll(0.1), None);
    }

    #[test]
    fn backward_chase_asks_once_for_each_frame() {
        let (m, mut t) = loaded();
        t.press_j(&m, 0.0).unwrap();
        t.seek(&m, 5.0, 0.0).unwrap();
        t.on_event(&m, &Event::PlaybackRestart, 0.02).unwrap();
        // 60 ticks a second at 1x backward over one second: 25 frames of 25 fps, not 60 seeks.
        for i in 1..=60 {
            let now = f64::from(i) / 60.0;
            t.tick(&m, now).unwrap();
            t.on_event(&m, &Event::PlaybackRestart, now).unwrap();
        }
        let n = m.seeks().len();
        assert!((24..=27).contains(&n), "{n} seeks: {:?}", m.seeks());
        let targets: std::collections::HashSet<_> = m.seeks().into_iter().collect();
        assert_eq!(targets.len(), n, "no frame twice");
    }

    fn loaded() -> (Mock, Transport) {
        let m = mock();
        let mut t = Transport::new();
        t.file_loaded(&m);
        (m, t)
    }

    #[test]
    fn scrub_drag_uses_keyframe_seeks() {
        let (m, mut t) = loaded();
        for (i, x) in [1.0, 2.0, 3.0].into_iter().enumerate() {
            t.scrub(&m, x, 1.0 + i as f64).unwrap();
            t.on_event(&m, &Event::PlaybackRestart, 1.0 + i as f64)
                .unwrap();
        }
        let seeks = m.seeks();
        assert_eq!(seeks.len(), 3);
        assert!(
            seeks.iter().all(|s| s.ends_with("absolute+keyframes")),
            "{seeks:?}"
        );
    }

    #[test]
    fn scrub_release_does_one_exact_seek() {
        let (m, mut t) = loaded();
        t.scrub(&m, 1.0, 1.0).unwrap();
        t.on_event(&m, &Event::PlaybackRestart, 1.0).unwrap();
        t.scrub(&m, 2.0, 1.1).unwrap();
        t.on_event(&m, &Event::PlaybackRestart, 1.1).unwrap();
        t.seek(&m, 2.5, 1.2).unwrap();
        let exact: Vec<_> = m
            .seeks()
            .into_iter()
            .filter(|s| s.ends_with("absolute+exact"))
            .collect();
        assert_eq!(exact.len(), 1, "{exact:?}");
        assert!(exact[0].starts_with("seek 2.47"), "{exact:?}");
    }

    #[test]
    fn coalescer_limits_hold_during_a_drag() {
        let (m, mut t) = loaded();
        t.scrub(&m, 1.0, 0.0).unwrap();
        // Within the minimum interval nothing goes out, and only the last target is kept.
        t.scrub(&m, 2.0, 0.01).unwrap();
        t.scrub(&m, 3.0, 0.02).unwrap();
        assert_eq!(m.seeks().len(), 1);
        t.on_event(&m, &Event::PlaybackRestart, 0.01).unwrap();
        t.tick(&m, 0.015).unwrap();
        assert_eq!(m.seeks().len(), 1, "16 ms minimum");
        t.tick(&m, 0.017).unwrap();
        assert_eq!(m.seeks().len(), 2);
        assert!(m.seeks()[1].starts_with("seek 3.0"));
        // A lost restart does not block for ever: 3 s maximum wait.
        t.scrub(&m, 4.0, 0.1).unwrap();
        assert_eq!(m.seeks().len(), 2);
        t.tick(&m, 2.0).unwrap();
        assert_eq!(m.seeks().len(), 2);
        t.tick(&m, 3.1).unwrap();
        assert_eq!(m.seeks().len(), 3);
    }

    #[test]
    fn scrub_setting_defaults_to_fast() {
        assert_eq!(ScrubMode::default(), ScrubMode::Speed);
        let (m, mut t) = loaded();
        t.scrub(&m, 1.0, 0.0).unwrap();
        assert!(m.seeks()[0].ends_with("keyframes"));
    }

    #[test]
    fn scrub_setting_exact_uses_exact_seeks() {
        let (m, mut t) = loaded();
        t.set_scrub_mode(ScrubMode::Quality);
        t.scrub(&m, 1.0, 0.0).unwrap();
        assert!(m.seeks()[0].ends_with("absolute+exact"), "{:?}", m.seeks());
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
    fn aim_finds_each_frame_from_its_own_time_at_every_rate() {
        for (num, den) in [
            (24000, 1001),
            (24, 1),
            (25, 1),
            (30000, 1001),
            (50, 1),
            (60000, 1001),
        ] {
            let m = Mock {
                fps: f64::from(num) / f64::from(den),
                ..mock()
            };
            let mut t = Transport::new();
            t.file_loaded(&m);
            let fd = t.frame_duration().unwrap();
            // The first minute and a minute after two hours, as a rounding fault grows with time.
            let hour_2 = 2 * 3600 * num / den;
            for n in (1..=60 * num / den).chain(hour_2..=hour_2 + 60 * num / den) {
                let start = f64::from(n) * f64::from(den) / f64::from(num);
                for x in [start, start + fd * 0.9] {
                    let early = (start - t.aim(x)) / fd;
                    assert!(
                        (early - 0.25).abs() < 0.01,
                        "{num}/{den} frame {n} at {x}: {early} frames early"
                    );
                }
            }
        }
    }

    #[test]
    fn aim_finds_each_frame_from_a_time_in_whole_ms() {
        for (num, den) in [(24000, 1001), (30000, 1001), (60000, 1001), (120, 1)] {
            let m = Mock {
                fps: f64::from(num) / f64::from(den),
                format: "mkv",
                ..mock()
            };
            let mut t = Transport::new();
            t.file_loaded(&m);
            let fd = t.frame_duration().unwrap();
            let ms = |s: f64| (s * 1000.0).round() / 1000.0;
            // An AAC track moves the first picture off zero, and that time is rounded too.
            for first in [0.0, 0.0214] {
                t.set_first_frame(ms(first));
                for n in 1..=60 * num / den {
                    let start = |n: i32| ms(first + f64::from(n) * fd);
                    let aim = t.aim(start(n));
                    assert!(
                        aim > start(n - 1) && aim < start(n),
                        "{num}/{den} from {first}: frame {n} at {} aims at {aim}",
                        start(n)
                    );
                }
            }
        }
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

    #[test]
    fn set_speed_sets_core_speed_and_mute() {
        let m = mock();
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        for (speed, mpv, mute) in [
            (0.25, "0.25", "no"),
            (1.75, "1.75", "no"),
            (2.0, "2", "no"),
            (2.25, "2.25", "yes"),
            (4.0, "4", "yes"),
        ] {
            t.set_speed(&m, speed, 1.0).unwrap();
            assert_eq!(m.last_set("speed").as_deref(), Some(mpv), "{speed}");
            assert_eq!(m.last_set("mute").as_deref(), Some(mute), "{speed}");
            assert_eq!(m.last_set("pause").as_deref(), Some("no"), "{speed}");
            assert_eq!(t.speed(), speed);
            assert_eq!(t.audio_on(), mute == "no");
        }
        // Out of range and not a number: clamped, or ignored.
        t.set_speed(&m, 99.0, 2.0).unwrap();
        assert_eq!(t.speed(), MAX_SET_SPEED);
        t.set_speed(&m, 0.01, 2.0).unwrap();
        assert_eq!(t.speed(), MIN_SET_SPEED);
        t.set_speed(&m, f32::NAN, 2.0).unwrap();
        t.set_speed(&m, 0.0, 2.0).unwrap();
        assert_eq!(t.speed(), MIN_SET_SPEED);
    }

    #[test]
    fn set_speed_while_stopped_waits_for_play() {
        let m = mock();
        let mut t = Transport::new();
        t.set_speed(&m, 0.5, 0.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped, "a speed alone does not play");
        assert_eq!(
            t.speed(),
            0.5,
            "the readout shows the speed for the next play"
        );
        assert_ne!(m.last_set("pause").as_deref(), Some("no"));
        t.play(&m, 1.0).unwrap();
        assert_eq!(m.last_set("speed").as_deref(), Some("0.5"));
        assert_eq!(m.last_set("pause").as_deref(), Some("no"));
        // STOP and Space keep it.
        t.stop(&m, 2.0).unwrap();
        assert_eq!(t.speed(), 0.5);
        t.toggle(&m, 3.0).unwrap();
        assert_eq!(m.last_set("speed").as_deref(), Some("0.5"));
        assert!(t.shuttle().is_playing());
        // PLAY during a forward play changes nothing.
        t.play(&m, 4.0).unwrap();
        assert_eq!(t.speed(), 0.5);
        // A new file starts at 1x.
        t.file_loaded(&m);
        assert_eq!(t.speed(), 1.0);
    }

    #[test]
    fn set_speed_backward_moves_the_playhead_at_that_rate() {
        let m = Mock {
            time_pos: 10.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.press_j(&m, 0.0).unwrap();
        t.set_speed(&m, -2.5, 0.0).unwrap();
        assert_eq!(t.speed(), -2.5);
        assert!(!t.audio_on());
        t.tick(&m, 1.0).unwrap();
        // 10 s less 2.5 s is frame 187, aimed a quarter frame early at 25 fps.
        assert_eq!(m.seeks().last().unwrap(), "seek 7.470000 absolute+exact");
        // A positive speed during a backward play plays forward.
        t.set_speed(&m, 1.5, 2.0).unwrap();
        assert!(matches!(t.shuttle(), Shuttle::Forward(_)));
        assert_eq!(t.speed(), 1.5);
        assert_eq!(m.last_set("speed").as_deref(), Some("1.5"));
    }

    #[test]
    fn shuttle_keys_update_speed_readout() {
        let m = mock();
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        t.set_speed(&m, 0.5, 0.0).unwrap();
        // L keeps its own steps: the next step above the set speed, then on up.
        let mut seen = Vec::new();
        for i in 0..4 {
            t.press_l(&m, f64::from(i)).unwrap();
            seen.push((t.speed(), m.last_set("speed").unwrap()));
        }
        let s = |v: f32, mpv: &str| (v, mpv.to_string());
        assert_eq!(seen, [s(1.0, "1"), s(2.0, "2"), s(4.0, "4"), s(8.0, "8")]);
        t.set_speed(&m, 1.5, 5.0).unwrap();
        t.press_l(&m, 6.0).unwrap();
        assert_eq!(t.speed(), 2.0);
        // J slows the forward play to 1x, stops it, then goes backward. The readout follows each.
        t.press_j(&m, 7.0).unwrap();
        assert_eq!(t.speed(), 1.0);
        assert!(t.shuttle().is_playing());
        t.press_j(&m, 7.5).unwrap();
        assert!(!t.shuttle().is_playing());
        t.press_j(&m, 7.8).unwrap();
        assert_eq!(t.speed(), -1.0);
        t.press_j(&m, 8.0).unwrap();
        assert_eq!(t.speed(), -2.0);
        t.set_speed(&m, -1.25, 9.0).unwrap();
        t.press_j(&m, 10.0).unwrap();
        assert_eq!(t.speed(), -2.0);
        t.stop(&m, 11.0).unwrap();
        assert_eq!(t.speed(), 1.0);
        // L from a held speed plays at 1x, as the PLAY row of SPEC 4.3 says.
        t.set_speed(&m, 0.25, 12.0).unwrap();
        t.press_l(&m, 13.0).unwrap();
        assert_eq!(t.speed(), 1.0);
    }

    #[test]
    fn loop_points_reach_mpv_and_clear() {
        let m = mock();
        let mut t = Transport::new();
        t.set_loop(&m, Some((10.0, 20.5))).unwrap();
        assert_eq!(m.last_set("ab-loop-a").as_deref(), Some("10.000000"));
        assert_eq!(m.last_set("ab-loop-b").as_deref(), Some("20.500000"));
        t.set_loop(&m, None).unwrap();
        assert_eq!(m.last_set("ab-loop-a").as_deref(), Some("no"));
        assert_eq!(m.last_set("ab-loop-b").as_deref(), Some("no"));
    }

    #[test]
    fn end_of_file_inside_a_loop_goes_back_to_in() {
        let m = mock();
        let mut t = Transport::new();
        t.set_loop(&m, Some((10.0, 100.0))).unwrap();
        t.play(&m, 0.0).unwrap();
        let eof = Event::Property {
            name: "eof-reached".into(),
            value: PropValue::Flag(true),
        };
        t.on_event(&m, &eof, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Forward(1));
        assert_eq!(m.last_set("pause").as_deref(), Some("no"));
        t.set_loop(&m, None).unwrap();
        t.on_event(&m, &eof, 2.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
    }

    #[test]
    fn play_outside_the_loop_starts_at_in() {
        for (pos, starts_at_in) in [
            (3.0, true),
            (20.0, true),
            (25.0, true),
            (10.0, false),
            (15.0, false),
        ] {
            let m = Mock {
                time_pos: pos,
                ..mock()
            };
            let mut t = Transport::new();
            t.set_loop(&m, Some((10.0, 20.0))).unwrap();
            t.play(&m, 0.0).unwrap();
            let seeks = m.seeks();
            if starts_at_in {
                assert_eq!(seeks, ["seek 10.000000 absolute+exact"], "from {pos}");
            } else {
                assert!(seeks.is_empty(), "from {pos}");
            }
            assert_eq!(m.last_set("pause").as_deref(), Some("no"));
        }
        // With the loop off a play starts where it is.
        let m = Mock {
            time_pos: 3.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.set_loop(&m, None).unwrap();
        t.toggle(&m, 0.0).unwrap();
        assert!(m.seeks().is_empty());
    }

    fn at_last_frame() -> (Mock, Transport) {
        let m = Mock {
            time_pos: 9.96,
            duration: Some(10.0),
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        (m, t)
    }

    #[test]
    fn play_on_the_last_frame_restarts_from_the_first() {
        for press in ["play", "toggle", "press_l"] {
            let (m, mut t) = at_last_frame();
            match press {
                "play" => t.play(&m, 0.0),
                "toggle" => t.toggle(&m, 0.0),
                _ => t.press_l(&m, 0.0),
            }
            .unwrap();
            assert_eq!(m.seeks(), ["seek 0 absolute+exact"], "{press}");
            assert_eq!(t.shuttle(), Shuttle::Forward(1), "{press}");
            assert_eq!(m.last_set("pause").as_deref(), Some("no"), "{press}");
        }
        // Two frames before the end is not the last frame.
        let m = Mock {
            time_pos: 9.9,
            duration: Some(10.0),
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.play(&m, 0.0).unwrap();
        assert!(m.seeks().is_empty());
        // A play that already runs does not restart.
        let (m, mut t) = at_last_frame();
        t.play(&m, 0.0).unwrap();
        t.press_l(&m, 1.0).unwrap();
        assert_eq!(m.seeks().len(), 1);
    }

    #[test]
    fn play_on_the_last_frame_with_a_loop_restarts_from_in() {
        let (m, mut t) = at_last_frame();
        // OUT is the end of the file, so the play position is inside the range.
        t.set_loop(&m, Some((2.0, 10.0))).unwrap();
        t.play(&m, 0.0).unwrap();
        assert_eq!(m.seeks(), ["seek 2.000000 absolute+exact"]);
        assert_eq!(t.shuttle(), Shuttle::Forward(1));
    }

    #[test]
    fn pause_while_paused_stops_at_the_first_frame() {
        let m = Mock {
            time_pos: 5.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.play(&m, 0.0).unwrap();
        t.stop(&m, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert!(m.seeks().is_empty(), "the first press only pauses");
        t.stop(&m, 2.0).unwrap();
        assert_eq!(m.seeks(), ["seek 0 absolute+exact"]);
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
        // A backward play pauses on the first press as well.
        t.press_j(&m, 3.0).unwrap();
        t.stop(&m, 4.0).unwrap();
        assert_eq!(m.seeks().len(), 1);
    }

    #[test]
    fn k_only_pauses_and_never_goes_to_the_first_frame() {
        let m = Mock {
            time_pos: 5.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.play(&m, 0.0).unwrap();
        t.pause(&m, 1.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        t.pause(&m, 2.0).unwrap();
        assert!(m.seeks().is_empty(), "K never seeks");
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
    }

    #[test]
    fn pause_while_paused_with_a_range_stops_at_in() {
        let m = mock();
        let mut t = Transport::new();
        t.set_loop(&m, Some((12.5, 20.0))).unwrap();
        t.stop(&m, 0.0).unwrap();
        assert_eq!(m.seeks(), ["seek 12.500000 absolute+exact"]);
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
    }

    #[test]
    fn space_still_toggles_pause_and_play() {
        let m = mock();
        let mut t = Transport::new();
        for n in 0..3 {
            t.toggle(&m, f64::from(n) * 2.0).unwrap();
            assert_eq!(t.shuttle(), Shuttle::Forward(1));
            t.toggle(&m, f64::from(n) * 2.0 + 1.0).unwrap();
            assert_eq!(t.shuttle(), Shuttle::Stopped);
        }
        assert!(m.seeks().is_empty(), "Space never goes to the first frame");
    }

    #[test]
    fn return_goes_to_the_first_frame_and_keeps_the_play_state() {
        // Forward at 2x keeps playing at 2x.
        let m = Mock {
            time_pos: 7.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.press_l(&m, 0.0).unwrap();
        t.press_l(&m, 0.5).unwrap();
        t.restart(&m, 1.0).unwrap();
        assert_eq!(m.seeks(), ["seek 0 absolute+exact"]);
        assert_eq!(t.shuttle(), Shuttle::Forward(2));
        assert_eq!(m.last_set("pause").as_deref(), Some("no"));
        assert_eq!(m.last_set("speed").as_deref(), Some("2"));

        // Paused stays paused, and a range does not matter: it is frame 1, not IN.
        let m = mock();
        let mut t = Transport::new();
        t.set_loop(&m, Some((12.5, 20.0))).unwrap();
        t.restart(&m, 0.0).unwrap();
        assert_eq!(m.seeks(), ["seek 0 absolute+exact"]);
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(m.last_set("pause"), None);

        // Backward holds at the start on the next tick, by the rule for a backward play.
        let m = Mock {
            time_pos: 30.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.press_j(&m, 0.0).unwrap();
        t.tick(&m, 0.1).unwrap();
        t.restart(&m, 0.2).unwrap();
        assert_eq!(
            t.shuttle(),
            Shuttle::Backward(1),
            "still backward until the tick"
        );
        t.tick(&m, 0.3).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert_eq!(
            m.seeks().last().map(String::as_str),
            Some("seek 0.000000 absolute+exact")
        );
    }

    /// A backward play at `speed` whose exact chase seeks each take `seek_s` to restart.
    fn rewind_with_slow_seeks(m: &Mock, t: &mut Transport, speed: u32, seek_s: f64) -> f64 {
        rewind_with_seeks(m, t, speed, |_| seek_s)
    }

    /// `seek_s` gives the time of each seek by its number.
    fn rewind_with_seeks(
        m: &Mock,
        t: &mut Transport,
        speed: u32,
        seek_s: impl Fn(u64) -> f64,
    ) -> f64 {
        for _ in 0..speed.ilog2() + 1 {
            t.press_j(m, 0.0).unwrap();
        }
        let mut now = 0.0;
        let mut restart_at = f64::INFINITY;
        let mut sent = t.seeks_sent();
        while now < 1.5 {
            now += 0.02;
            if now >= restart_at {
                t.on_event(m, &Event::PlaybackRestart, now).unwrap();
                restart_at = f64::INFINITY;
            }
            t.tick(m, now).unwrap();
            if t.seeks_sent() != sent {
                sent = t.seeks_sent();
                restart_at = now + seek_s(sent);
            }
        }
        now
    }

    #[test]
    fn backward_fast_shuttle_lands_exact_on_stop() {
        for stop in ["stop", "pause", "toggle"] {
            let m = Mock {
                time_pos: 60.0,
                ..mock()
            };
            let mut t = Transport::new();
            t.file_loaded(&m);
            // 4x backward on a file whose exact seeks take 300 ms: the chase goes to keyframes.
            let now = rewind_with_slow_seeks(&m, &mut t, 4, 0.3);
            let seeks = m.seeks();
            assert!(seeks[0].ends_with("absolute+exact"), "{seeks:?}");
            assert!(
                seeks.last().unwrap().ends_with("absolute+keyframes"),
                "{stop}: {seeks:?}"
            );
            let before = seeks.len();
            match stop {
                "stop" => t.stop(&m, now + 0.5),
                "pause" => t.pause(&m, now + 0.5),
                _ => t.toggle(&m, now + 0.5),
            }
            .unwrap();
            assert_eq!(t.shuttle(), Shuttle::Stopped);
            for i in 0..5 {
                t.tick(&m, now + 0.6 + f64::from(i) * 0.02).unwrap();
            }
            let seeks = m.seeks();
            assert_eq!(seeks.len(), before + 1, "{stop}: one landing seek");
            // The playhead moved 4 s a second, from 60 s.
            let want = t.aim(60.0 - 4.0 * now);
            assert_eq!(
                seeks.last().unwrap(),
                &format!("seek {want:.6} absolute+exact"),
                "{stop}"
            );
        }
    }

    #[test]
    fn fast_backward_stays_exact_while_the_chase_keeps_up() {
        let m = Mock {
            time_pos: 60.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        rewind_with_slow_seeks(&m, &mut t, 4, 0.03);
        assert!(m.seeks().iter().all(|s| s.ends_with("absolute+exact")));
        t.stop(&m, 2.0).unwrap();
        let n = m.seeks().len();
        t.tick(&m, 2.1).unwrap();
        assert_eq!(m.seeks().len(), n, "an exact chase needs no landing seek");
    }

    #[test]
    fn a_slow_seek_now_and_then_keeps_fast_backward_exact() {
        let m = Mock {
            time_pos: 60.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        // Two slow seeks in each four.
        rewind_with_seeks(&m, &mut t, 4, |n| if n % 4 < 2 { 0.15 } else { 0.03 });
        let seeks = m.seeks();
        assert!(seeks.len() > 8, "{seeks:?}");
        assert!(
            seeks.iter().all(|s| s.ends_with("absolute+exact")),
            "{seeks:?}"
        );
    }

    #[test]
    fn slow_backward_at_2x_stays_exact() {
        let m = Mock {
            time_pos: 60.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        rewind_with_slow_seeks(&m, &mut t, 2, 0.3);
        assert!(m.seeks().iter().all(|s| s.ends_with("absolute+exact")));
    }

    #[test]
    fn backward_cache_stays_under_cap() {
        use crate::options::BACKWARD_MAX_BACK_BYTES;
        for bitrate in [
            None,
            Some(1e6),
            Some(400e6),
            Some(1e12),
            Some(f64::NAN),
            Some(-1.0),
        ] {
            for gop in [None, Some(0.04), Some(10.0), Some(1e9)] {
                let m = Mock {
                    time_pos: 30.0,
                    props: bitrate
                        .map(|b| vec![("video-bitrate", b)])
                        .unwrap_or_default(),
                    ..mock()
                };
                let mut t = Transport::new();
                t.file_loaded(&m);
                t.set_gop(gop);
                for _ in 0..4 {
                    t.press_j(&m, 0.0).unwrap();
                    let back: u64 = m
                        .last_set("demuxer-max-back-bytes")
                        .unwrap()
                        .parse()
                        .unwrap();
                    assert!(
                        (DEMUXER_MAX_BACK_BYTES..=BACKWARD_MAX_BACK_BYTES).contains(&back),
                        "{bitrate:?} {gop:?}: {back}"
                    );
                }
                // Each way out of the backward play gives the normal size back.
                t.stop(&m, 1.0).unwrap();
                assert_eq!(
                    m.last_set("demuxer-max-back-bytes"),
                    Some(DEMUXER_MAX_BACK_BYTES.to_string())
                );
            }
        }
        let m = Mock {
            time_pos: 30.0,
            ..mock()
        };
        let mut t = Transport::new();
        for leave in ["play", "file", "start"] {
            t.file_loaded(&m);
            t.press_j(&m, 0.0).unwrap();
            assert_eq!(
                m.last_set("demuxer-max-back-bytes"),
                Some(BACKWARD_MAX_BACK_BYTES.to_string())
            );
            match leave {
                "play" => t.play(&m, 1.0).unwrap(),
                "file" => t.file_loaded(&m),
                _ => t.restart(&m, 1.0).and_then(|_| t.tick(&m, 1.1)).unwrap(),
            }
            assert_eq!(
                m.last_set("demuxer-max-back-bytes"),
                Some(DEMUXER_MAX_BACK_BYTES.to_string()),
                "{leave}"
            );
        }
    }

    #[test]
    fn a_far_chase_target_replaces_a_stale_seek() {
        let mut c = SeekCoalescer::default();
        c.request_chase(20.0, Some(2.0));
        assert_eq!(c.poll(0.0), Some(20.0));
        // Inside one GOP the chase in flight is kept.
        c.request_chase(18.5, Some(2.0));
        assert_eq!(c.poll(0.5), None);
        // More than a GOP back it is stale: the new target goes out.
        c.request_chase(17.9, Some(2.0));
        assert_eq!(c.poll(0.6), Some(17.9));
        // Without a GOP length a chase never cuts one in flight.
        c.request_chase(5.0, None);
        assert_eq!(c.poll(1.0), None);
        // A plain scrub step never does either.
        c.request_scrub(1.0);
        assert_eq!(c.poll(1.1), None);
    }

    /// A 4x backward play that passes a 0.2 s GOP every 50 ms.
    fn rewind_past_short_gops(m: &Mock) -> Transport {
        let mut t = Transport::new();
        t.file_loaded(m);
        t.set_gop(Some(0.2));
        for _ in 0..3 {
            t.press_j(m, 0.0).unwrap();
        }
        t
    }

    #[test]
    fn stale_seek_is_replaced_when_gop_known() {
        let m = Mock {
            time_pos: 60.0,
            ..mock()
        };
        let mut t = rewind_past_short_gops(&m);
        t.tick(&m, 0.02).unwrap();
        assert_eq!(m.seeks().len(), 1, "{:?}", m.seeks());
        t.tick(&m, 0.04).unwrap();
        assert_eq!(m.seeks().len(), 1, "inside one GOP: {:?}", m.seeks());
        t.tick(&m, 0.12).unwrap();
        assert_eq!(m.seeks().len(), 2, "past one GOP: {:?}", m.seeks());
    }

    #[test]
    fn seek_that_replaced_a_stale_one_runs_to_its_picture() {
        let m = Mock {
            time_pos: 60.0,
            ..mock()
        };
        let mut t = rewind_past_short_gops(&m);
        for i in 1..=30 {
            t.tick(&m, f64::from(i) * 0.02).unwrap();
        }
        assert_eq!(m.seeks().len(), 2, "one replacement: {:?}", m.seeks());
        t.on_event(&m, &Event::PlaybackRestart, 0.61).unwrap();
        assert_eq!(t.slow_chases, 1, "0.6 s from the first seek is slow");
    }

    #[test]
    fn backward_chase_uses_the_gop_to_drop_a_stale_seek() {
        let m = Mock {
            time_pos: 10.0,
            ..mock()
        };
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.set_gop(Some(1.0));
        t.seek(&m, 10.0, 0.0).unwrap();
        t.on_event(&m, &Event::PlaybackRestart, 0.01).unwrap();
        t.press_j(&m, 0.02).unwrap();
        t.press_j(&m, 0.02).unwrap();
        // 2x and no restart: the first chase seek stays in flight until 1 s of play is passed.
        let mut now = 0.02;
        while now < 0.5 {
            now += 0.02;
            t.tick(&m, now).unwrap();
        }
        assert_eq!(m.seeks().len(), 2, "{:?}", m.seeks());
        while now < 0.7 {
            now += 0.02;
            t.tick(&m, now).unwrap();
        }
        assert_eq!(m.seeks().len(), 3, "{:?}", m.seeks());
    }

    fn sized(w: f64, h: f64) -> Mock {
        Mock {
            time_pos: 5.0,
            props: vec![("width", w), ("height", h)],
            ..mock()
        }
    }

    #[test]
    fn mpv_reverse_mode_plays_backward_and_restores_forward() {
        let m = sized(1920.0, 1080.0);
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.set_gop(Some(1.2));
        t.set_backward_mode(BackwardMode::Mpv);
        t.press_j(&m, 0.0).unwrap();
        assert!(t.mpv_reverse());
        assert_eq!(m.last_set("play-direction").as_deref(), Some("backward"));
        assert_eq!(
            m.last_set("video-reversal-buffer"),
            Some((1920 * 1080 * 3 * 31).to_string())
        );
        assert_eq!(m.last_set("pause").as_deref(), Some("no"));
        t.press_j(&m, 0.1).unwrap();
        assert_eq!(m.last_set("speed").as_deref(), Some("2"));
        for i in 0..20 {
            t.tick(&m, 0.2 + f64::from(i) * 0.05).unwrap();
        }
        assert!(m.seeks().is_empty(), "mpv moves the playhead: no chase");
        // The start of the file is an EOF for mpv's reverse play.
        let eof = Event::Property {
            name: "eof-reached".into(),
            value: PropValue::Flag(true),
        };
        t.on_event(&m, &eof, 2.0).unwrap();
        assert_eq!(t.shuttle(), Shuttle::Stopped);
        assert!(!t.mpv_reverse());
        assert_eq!(m.last_set("play-direction").as_deref(), Some("forward"));
        assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
    }

    #[test]
    fn mpv_reverse_mode_falls_back_to_seeks_when_a_gop_does_not_fit() {
        for (m, gop) in [
            (sized(3840.0, 2160.0), Some(10.0)),
            (sized(1920.0, 1080.0), None),
            (mock(), Some(1.2)),
        ] {
            let mut t = Transport::new();
            t.file_loaded(&m);
            t.set_gop(gop);
            t.set_backward_mode(BackwardMode::Mpv);
            t.press_j(&m, 0.0).unwrap();
            assert!(!t.mpv_reverse(), "{gop:?}");
            assert_eq!(m.last_set("play-direction"), None);
            assert_eq!(m.last_set("pause").as_deref(), Some("yes"));
        }
    }

    #[test]
    fn a_file_of_one_frame_does_not_play() {
        for (duration, plays) in [(0.04, false), (0.08, true)] {
            let m = Mock {
                duration: Some(duration),
                ..mock()
            };
            let mut t = Transport::new();
            t.file_loaded(&m);
            t.play(&m, 0.0).unwrap();
            assert_eq!(t.shuttle().is_playing(), plays, "{duration} s forward");
            t.pause(&m, 1.0).unwrap();
            t.press_j(&m, 2.0).unwrap();
            assert_eq!(t.shuttle().is_playing(), plays, "{duration} s backward");
        }
    }

    #[test]
    fn a_click_aims_at_the_frame_under_it_off_the_grid() {
        let m = mock();
        let mut t = Transport::new();
        t.file_loaded(&m);
        t.set_first_frame(0.02);
        // The frames start at 2.02 and 2.06: the target is between the frame before and this one.
        for (click, start) in [(2.045, 2.02), (2.02, 2.02), (2.0599, 2.02), (2.06, 2.06)] {
            let aim = t.aim(click);
            assert!(aim < start && aim > start - 0.04, "{click}: {aim}");
        }
        assert_eq!(t.aim(0.0), 0.0);
    }

    /// mpv, the renderer and the screen of a 25 fps file with a decode speed that the test sets.
    /// The clock is the test's, so a slow machine changes nothing.
    struct Reel {
        link: RingLink,
        now: Cell<f64>,
        /// Seconds of a seek and of a frame step.
        seek_s: Cell<f64>,
        step_s: Cell<f64>,
        /// Updates that the frame of a seek trails its restart by.
        late: Cell<u32>,
        /// The events of a seek come together, one update after its frame, as in a slow window.
        slow_events: Cell<bool>,
        landed: Cell<bool>,
        /// Seconds of the first frame, and of each frame.
        first: f64,
        frame: f64,
        at: Cell<f64>,
        /// The picture that mpv drew last, and whether the renderer has not seen it yet.
        picture: Cell<f64>,
        fresh: Cell<bool>,
        seeking: Cell<Option<(f64, f64)>>,
        stepping: Cell<Option<f64>>,
        /// mpv has taken a seek and says so with its next events.
        begins: Cell<bool>,
        trailing: Cell<Option<u32>>,
        kept: RefCell<Vec<f64>>,
        most_kept: Cell<usize>,
        log: RefCell<Vec<String>>,
        /// Each change of the picture on screen: when, and the seconds of the picture.
        screen: RefCell<Vec<(f64, f64)>>,
        /// What the readout showed at each update.
        readout: RefCell<Vec<f64>>,
        last_mode: Cell<Screen>,
    }

    impl Backend for Reel {
        fn command(&self, args: &[&str]) -> Result<(), Error> {
            self.log.borrow_mut().push(args.join(" "));
            match args {
                ["seek", to, _] => {
                    let n = (to.parse::<f64>().unwrap() - self.first) / self.frame;
                    let to = self.first + n.ceil().max(0.0) * self.frame;
                    self.seeking
                        .set(Some((to, self.now.get() + self.seek_s.get())));
                    self.stepping.set(None);
                    self.trailing.set(None);
                    self.begins.set(true);
                }
                ["frame-step"] => {
                    let done = self.now.get() + self.step_s.get();
                    self.stepping.set(Some(done));
                }
                _ => {}
            }
            Ok(())
        }
        fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
            if (name, value) == ("pause", "yes") {
                self.stepping.set(None);
            }
            self.log.borrow_mut().push(format!("set {name} {value}"));
            Ok(())
        }
        fn property_f64(&self, name: &str) -> Option<f64> {
            match name {
                "time-pos" => Some(self.seeking.get().map_or(self.at.get(), |s| s.0)),
                "container-fps" => Some(1.0 / self.frame),
                _ => None,
            }
        }
        fn property_str(&self, name: &str) -> Option<String> {
            let yes = self.seeking.get().is_some();
            (name == "seeking").then(|| if yes { "yes" } else { "no" }.to_owned())
        }
    }

    const UPDATE_S: f64 = 0.005;

    /// A reel at `from` seconds whose seeks and steps take this long, and its transport.
    fn reel_of(slots: usize, from: f64, seek_s: f64, step_s: f64) -> (Reel, Transport) {
        let link = RingLink::default();
        link.set_picture((1920, 1080), slots);
        let reel = Reel {
            link: link.clone(),
            now: Cell::new(0.0),
            seek_s: Cell::new(seek_s),
            step_s: Cell::new(step_s),
            late: Cell::new(0),
            slow_events: Cell::default(),
            landed: Cell::default(),
            first: 0.0,
            frame: 0.04,
            at: Cell::new(from),
            picture: Cell::new(from),
            fresh: Cell::new(false),
            seeking: Cell::new(None),
            stepping: Cell::new(None),
            begins: Cell::default(),
            trailing: Cell::new(None),
            kept: RefCell::new(vec![f64::NAN; slots]),
            most_kept: Cell::new(0),
            log: RefCell::default(),
            screen: RefCell::new(vec![(0.0, from)]),
            readout: RefCell::default(),
            last_mode: Cell::new(Screen::Mpv),
        };
        let mut t = Transport::new();
        t.file_loaded(&reel);
        t.set_ring_link(link);
        (reel, t)
    }

    impl Reel {
        /// UI updates for `secs`: what mpv finished, its events, the tick, the paint.
        fn run(&self, t: &mut Transport, secs: f64) {
            for _ in 0..(secs / UPDATE_S).round() as u32 {
                self.mpv(t);
                t.tick(self, self.now.get()).unwrap();
                self.paint();
                let at = t.position(self.property_f64("time-pos")).unwrap();
                self.readout.borrow_mut().push(at);
            }
        }

        fn run_until(&self, t: &mut Transport, secs: f64, done: impl Fn(&Transport) -> bool) {
            let end = self.now.get() + secs;
            while !done(t) {
                assert!(self.now.get() < end, "not in {secs} s: {:?}", self.log);
                self.run(t, UPDATE_S);
            }
        }

        fn mpv(&self, t: &mut Transport) {
            let now = self.now.get() + UPDATE_S;
            self.now.set(now);
            let draw = || {
                self.picture.set(self.at.get());
                self.fresh.set(true);
            };
            if self.landed.take() {
                self.begins.set(false);
                t.on_event(self, &Event::Seek, now).unwrap();
                t.on_event(self, &Event::PlaybackRestart, now).unwrap();
            }
            if !self.slow_events.get() && self.begins.take() {
                t.on_event(self, &Event::Seek, now).unwrap();
            }
            if let Some((to, _)) = self.seeking.get().filter(|s| now >= s.1) {
                self.seeking.set(None);
                self.at.set(to);
                match self.late.get() {
                    0 => draw(),
                    n => self.trailing.set(Some(n)),
                }
                if self.slow_events.get() {
                    self.landed.set(true);
                } else {
                    t.on_event(self, &Event::PlaybackRestart, now).unwrap();
                }
            } else if let Some(n) = self.trailing.get() {
                self.trailing.set((n > 1).then(|| n - 1));
                if n == 1 {
                    draw();
                }
            }
            if self.stepping.get().is_some_and(|done| now >= done) {
                self.stepping.set(None);
                self.at.set(self.at.get() + self.frame);
                draw();
            }
        }

        fn paint(&self) {
            let new = self.fresh.take();
            let mode = self.link.screen();
            let slot = self.link.painted(new);
            if let Some(slot) = slot {
                self.kept.borrow_mut()[slot] = self.picture.get();
                self.link.copied(self).unwrap();
            }
            if mode != Screen::Kept {
                self.kept.borrow_mut().fill(f64::NAN);
            }
            let kept = self.kept.borrow().iter().filter(|p| !p.is_nan()).count();
            self.most_kept.set(self.most_kept.get().max(kept));
            let forced = self.last_mode.replace(mode) != mode;
            let shows = match mode {
                Screen::Mpv => (new || forced).then(|| self.picture.get()),
                Screen::Kept => self.link.shown().map(|s| self.kept.borrow()[s]),
                Screen::Hold => None,
            };
            if let Some(p) = shows
                && (self.screen.borrow().last().unwrap().1 - p).abs() > self.frame / 2.0
            {
                self.screen.borrow_mut().push((self.now.get(), p));
            }
        }

        /// The frame numbers that came on screen since `from` seconds of the clock.
        fn frames(&self, from: f64) -> Vec<i64> {
            let screen = self.screen.borrow();
            let shown = screen.iter().filter(|s| s.0 >= from);
            shown.map(|s| (s.1 / self.frame).round() as i64).collect()
        }

        fn never_forward(&self) {
            let frames = self.frames(0.0);
            assert!(frames.windows(2).all(|w| w[1] < w[0]), "{frames:?}");
            let readout = self.readout.borrow();
            let back = readout.windows(2).all(|w| w[1] <= w[0] + 1e-9);
            assert!(back, "the readout went forward: {readout:?}");
        }
    }

    fn in_order(frames: &[i64]) -> bool {
        frames.windows(2).all(|w| w[1] == w[0] - 1)
    }

    /// A long GOP on a machine with hardware decode: 12 pictures a second from the chain.
    fn fast() -> (Reel, Transport) {
        reel_of(44, 20.0, 0.085, 0.015)
    }

    #[test]
    fn the_seek_chain_starts_at_once_and_the_ring_takes_over() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 0.1);
        assert!(!t.ring_play());
        assert_eq!(reel.frames(0.0).len(), 2, "the chain has shown a picture");
        reel.run_until(&mut t, 1.0, Transport::ring_play);
        let took_over = reel.now.get();
        reel.run(&mut t, 6.0);
        assert!(t.ring_play());
        reel.never_forward();
        // From the takeover on, no frame is left out, at the rate of the file.
        let frames = reel.frames(took_over);
        assert!(in_order(&frames), "{frames:?}");
        assert!((145..=151).contains(&frames.len()), "{}", frames.len());
        let screen = reel.screen.borrow();
        let gap = screen
            .windows(2)
            .map(|w| w[1].0 - w[0].0)
            .fold(0.0, f64::max);
        assert!(gap < 0.35, "the picture stood still for {gap} s");
    }

    #[test]
    fn the_first_ring_picture_is_the_frame_below_the_one_on_screen() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run_until(&mut t, 1.0, Transport::ring_play);
        reel.run(&mut t, 0.2);
        let screen = reel.frames(0.0);
        let ring = reel.log.borrow().iter().position(|l| l == "frame-step");
        assert!(ring.is_some());
        let tail = &screen[screen.len() - 4..];
        assert!(in_order(tail), "{screen:?}");
    }

    #[test]
    fn a_slow_machine_stays_on_the_seek_chain() {
        // As a CI runner with no hardware decode: the ring would give 7 pictures a second.
        let (reel, mut t) = reel_of(44, 20.0, 0.09, 0.13);
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 8.0);
        assert!(!t.ring_play());
        let log = reel.log.borrow();
        let steps = log.iter().filter(|l| *l == "frame-step").count();
        assert!((1..=2).contains(&steps), "one trial, cut short: {steps}");
        reel.never_forward();
        let screen = reel.screen.borrow();
        let gap = screen
            .windows(2)
            .map(|w| w[1].0 - w[0].0)
            .fold(0.0, f64::max);
        assert!(gap < 0.4, "the trial stopped the picture for {gap} s");
        assert!(screen.len() > 70, "{} pictures in 8 s", screen.len());
    }

    #[test]
    fn seeks_that_are_too_slow_for_any_chunk_start_no_trial() {
        let (reel, mut t) = reel_of(44, 20.0, 1.2, 0.001);
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 10.0);
        let log = reel.log.borrow();
        assert!(
            !log.iter()
                .any(|l| l == "frame-step" || l.contains("untimed"))
        );
    }

    #[test]
    fn a_short_gop_that_keeps_up_is_as_before() {
        let play = |mode| {
            let (reel, mut t) = reel_of(44, 10.0, 0.03, 0.005);
            t.set_backward_mode(mode);
            for _ in 0..2 {
                t.press_j(&reel, reel.now.get()).unwrap();
                reel.run(&mut t, 2.0);
            }
            t.pause(&reel, reel.now.get()).unwrap();
            reel.run(&mut t, 0.5);
            reel.log.take()
        };
        assert_eq!(play(BackwardMode::Auto), play(BackwardMode::Seeks));
    }

    /// At 1.5 frames a seek the chain shows two of three frames, and a trial could cost more.
    #[test]
    fn a_chain_that_is_a_little_slow_starts_no_trial() {
        let (reel, mut t) = reel_of(44, 20.0, 0.06, 0.005);
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 5.0);
        assert!(!reel.log.borrow().iter().any(|l| l.contains("untimed")));
        reel.never_forward();
    }

    #[test]
    fn a_window_that_reads_the_events_late_still_gets_the_ring() {
        let (reel, mut t) = fast();
        reel.slow_events.set(true);
        t.press_j(&reel, 0.0).unwrap();
        reel.run_until(&mut t, 3.0, Transport::ring_play);
        reel.run(&mut t, 2.0);
        assert!(t.ring_play());
        reel.never_forward();
    }

    #[test]
    fn one_slow_seek_starts_no_trial() {
        let (reel, mut t) = reel_of(44, 20.0, 0.03, 0.005);
        t.press_j(&reel, 0.0).unwrap();
        for _ in 0..10 {
            reel.run(&mut t, 0.3);
            reel.seek_s.set(0.2);
            // Until the slow seek is out and has landed.
            reel.run_until(&mut t, 1.0, |_| {
                reel.seeking
                    .get()
                    .is_some_and(|s| s.1 > reel.now.get() + 0.1)
            });
            reel.seek_s.set(0.03);
        }
        assert!(!reel.log.borrow().iter().any(|l| l == "frame-step"));
    }

    #[test]
    fn a_ring_that_falls_behind_goes_back_with_no_jump_and_stays_there() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 4.0);
        assert!(t.ring_play());
        reel.step_s.set(0.06);
        reel.run_until(&mut t, 6.0, |t| !t.ring_play());
        let at = reel.frames(0.0).pop().unwrap();
        let left = reel.now.get();
        reel.run(&mut t, 0.5);
        let next = reel.frames(left)[0];
        assert!((1..=4).contains(&(at - next)), "from {at} to {next}");
        // The machine is fast again, but this play does not change again.
        reel.step_s.set(0.015);
        let steps = |r: &Reel| r.log.borrow().iter().filter(|l| *l == "frame-step").count();
        let before = steps(&reel);
        reel.run(&mut t, 5.0);
        assert_eq!(steps(&reel), before);
        reel.never_forward();
    }

    /// With a GOP of one frame each chase seek may replace the one before, and the first picture
    /// after a refused trial must still reach the screen.
    #[test]
    fn a_refused_trial_does_not_hold_up_the_chain() {
        let (reel, mut t) = reel_of(44, 40.0, 0.15, 0.07);
        t.set_gop(Some(reel.frame));
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 4.0);
        assert!(!t.ring_play());
        assert!(
            reel.log.borrow().iter().any(|l| l == "frame-step"),
            "no trial"
        );
        let mut times: Vec<f64> = reel.screen.borrow().iter().map(|s| s.0).collect();
        times.push(reel.now.get());
        let worst = times.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        // The trial's seek, its steps up to the limit, and up to two seeks of the chain.
        assert!(
            worst < 0.15 + 0.2 + 2.0 * 0.15,
            "{worst:.3} s: {:?}",
            reel.screen
        );
        reel.never_forward();
    }

    /// Steps a little over the limit end the three timed ones, with no seek for a run. The chain
    /// then goes on where the playhead is by then.
    #[test]
    fn a_refused_trial_is_short_and_loses_no_time() {
        for step_s in [0.034, 0.2] {
            let (reel, mut t) = reel_of(44, 40.0, 0.1, step_s);
            t.press_j(&reel, 0.0).unwrap();
            reel.run(&mut t, 3.0);
            let steps = reel
                .log
                .borrow()
                .iter()
                .filter(|l| *l == "frame-step")
                .count();
            assert!((1..=3).contains(&steps), "{steps} steps of {step_s} s");
            let screen = reel.screen.borrow();
            let worst = screen
                .windows(2)
                .map(|w| w[1].0 - w[0].0)
                .fold(0.0, f64::max);
            // The timed steps, then one seek.
            assert!(
                worst < 0.1 + 0.1 + 0.03,
                "{worst:.3} s for steps of {step_s} s"
            );
            // One seek behind the time, as without a trial.
            let at = screen.last().unwrap().1;
            assert!((36.9..=37.3).contains(&at), "after 3 s from 40 s: {at}");
            drop(screen);
            reel.never_forward();
        }
    }

    #[test]
    fn a_file_gets_two_tries_until_it_is_opened_again() {
        let (reel, mut t) = reel_of(44, 40.0, 0.09, 0.13);
        let steps = |r: &Reel| r.log.borrow().iter().filter(|l| *l == "frame-step").count();
        let mut tried = Vec::new();
        for _ in 0..4 {
            let before = steps(&reel);
            t.press_j(&reel, reel.now.get()).unwrap();
            reel.run(&mut t, 2.0);
            t.pause(&reel, reel.now.get()).unwrap();
            reel.run(&mut t, 0.5);
            tried.push(steps(&reel) > before);
        }
        assert_eq!(tried, [true, true, false, false]);
        t.file_loaded(&reel);
        t.press_j(&reel, reel.now.get()).unwrap();
        let before = steps(&reel);
        reel.run(&mut t, 2.0);
        assert!(steps(&reel) > before, "a new file");
    }

    #[test]
    fn a_ring_a_little_slow_does_not_change_back_and_forth() {
        // Around the limit of the gate, in steps of 1 ms.
        for ms in 20..45 {
            let (reel, mut t) = reel_of(44, 30.0, 0.085, f64::from(ms) / 1000.0);
            t.press_j(&reel, 0.0).unwrap();
            let (mut changes, mut on) = (0, false);
            for _ in 0..200 {
                reel.run(&mut t, 0.1);
                if t.ring_play() != on {
                    on = !on;
                    changes += 1;
                }
            }
            assert!(changes <= 2, "{ms} ms: {changes} changes");
            reel.never_forward();
        }
    }

    #[test]
    fn a_stop_or_a_step_lands_on_the_frame_on_screen() {
        for how in ["stop", "pause", "space", "step back", "step forward"] {
            // At each phase of a chunk: seek, step and the time between two chunks.
            for wait in 0..40 {
                let (reel, mut t) = fast();
                reel.late.set(wait % 3);
                t.press_j(&reel, 0.0).unwrap();
                reel.run_until(&mut t, 1.0, Transport::ring_play);
                reel.run(&mut t, 0.5 + 0.03 * f64::from(wait));
                assert!(t.ring_play());
                let on_screen = reel.frames(0.0).pop().unwrap();
                let since = reel.now.get();
                let now = reel.now.get();
                let want = match how {
                    "stop" => t.stop(&reel, now).map(|()| on_screen),
                    "pause" => t.pause(&reel, now).map(|()| on_screen),
                    "space" => t.toggle(&reel, now).map(|()| on_screen),
                    "step back" => t.step_back(&reel, now).map(|()| on_screen - 1),
                    _ => t.step_forward(&reel, now).map(|()| on_screen + 1),
                }
                .unwrap();
                assert_eq!(reel.link.screen(), Screen::Hold);
                reel.run(&mut t, 0.5);
                assert_eq!(reel.link.screen(), Screen::Mpv);
                assert_eq!((reel.at.get() / 0.04).round() as i64, want, "{how} {wait}");
                // No frame of the chunk that was on its way shows.
                let after: Vec<i64> = reel.frames(since + UPDATE_S / 2.0);
                let shown = if want == on_screen {
                    vec![]
                } else {
                    vec![want]
                };
                assert_eq!(after, shown, "{how} {wait} from {on_screen}");
                assert_eq!(t.position(Some(reel.at.get())), Some(reel.at.get()));
            }
        }
    }

    #[test]
    fn a_play_forward_goes_on_from_the_frame_on_screen() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 3.0);
        let on_screen = t.position(None).unwrap();
        reel.log.borrow_mut().clear();
        t.play(&reel, reel.now.get()).unwrap();
        let log = reel.log.borrow();
        let seek = format!("seek {:.6} absolute+exact", t.aim(on_screen));
        let seek_at = log
            .iter()
            .position(|l| *l == seek)
            .expect("the landing seek");
        let play_at = log.iter().position(|l| l == "set pause no").unwrap();
        assert!(seek_at < play_at, "{log:?}");
        assert!(log.contains(&"set untimed no".to_owned()));
    }

    #[test]
    fn everything_that_leaves_the_ring_frees_it_at_once() {
        type Leave = fn(&mut Transport, &Reel, f64);
        let ways: [(&str, Leave); 10] = [
            ("pause", |t, r, n| t.pause(r, n).unwrap()),
            ("play", |t, r, n| t.play(r, n).unwrap()),
            ("seek", |t, r, n| t.seek(r, 3.0, n).unwrap()),
            ("scrub", |t, r, n| t.scrub(r, 3.0, n).unwrap()),
            ("restart", |t, r, n| t.restart(r, n).unwrap()),
            ("start", |t, r, n| t.go_to_start(r, n).unwrap()),
            ("end", |t, r, n| t.go_to_end(r, n).unwrap()),
            ("4x", |t, r, n| {
                t.press_j(r, n).unwrap();
                t.press_j(r, n).unwrap();
            }),
            ("new file", |t, r, _| t.file_loaded(r)),
            ("hidden", |t, r, n| {
                t.set_hidden(true);
                t.tick(r, n).unwrap();
            }),
        ];
        for (name, leave) in ways {
            for wait in [0.0, 0.3, 1.0, 3.0] {
                let (reel, mut t) = fast();
                t.press_j(&reel, 0.0).unwrap();
                reel.run_until(&mut t, 1.0, |t| t.ring.playing());
                reel.run(&mut t, wait);
                assert_eq!(reel.link.screen(), Screen::Kept, "{name} {wait}");
                leave(&mut t, &reel, reel.now.get());
                assert_ne!(reel.link.screen(), Screen::Kept, "{name} {wait}");
                assert!(!t.ring_play());
            }
        }
        // The file closes: the transport goes, and with it what it asked of the renderer.
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 2.0);
        assert_eq!(reel.link.screen(), Screen::Kept);
        drop(t);
        assert_eq!(reel.link.screen(), Screen::Mpv);
    }

    #[test]
    fn a_seek_during_the_ring_goes_on_backward_from_there() {
        for target in [4.0, 30.0] {
            let (reel, mut t) = fast();
            t.press_j(&reel, 0.0).unwrap();
            reel.run(&mut t, 2.0);
            t.seek(&reel, target, reel.now.get()).unwrap();
            assert_eq!(
                t.position(Some(1.0)),
                Some(target),
                "the readout is there at once"
            );
            let since = reel.now.get();
            reel.run(&mut t, 2.5);
            let frames = reel.frames(since + UPDATE_S / 2.0);
            let top = (target / 0.04).round() as i64;
            assert!((top - 6..=top).contains(&frames[0]), "{target}: {frames:?}");
            assert!(frames.windows(2).all(|w| w[1] < w[0]), "{frames:?}");
            assert!(t.ring_play(), "the ring comes back");
        }
    }

    /// Zoom, the LUT and captions change the picture, so the copies made before must not show.
    #[test]
    fn stale_pictures_never_show() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 2.0);
        reel.link.invalidate();
        reel.run(&mut t, UPDATE_S);
        assert_eq!(reel.link.screen(), Screen::Hold);
        reel.run(&mut t, 2.0);
        assert!(t.ring_play(), "no failure of the ring");
        reel.never_forward();
    }

    #[test]
    fn the_ring_stops_on_the_first_frame() {
        for first in [0.0, 0.4] {
            let (mut reel, mut t) = reel_of(44, 4.0, 0.085, 0.015);
            reel.first = first;
            t.press_j(&reel, 0.0).unwrap();
            reel.run(&mut t, 7.0);
            assert_eq!(t.shuttle(), Shuttle::Stopped);
            let frames = reel.frames(0.0);
            assert_eq!(frames.last(), Some(&((first / 0.04) as i64)), "{frames:?}");
        }
    }

    #[test]
    fn the_ring_never_has_more_pictures_than_the_renderer_allows() {
        use crate::options::{RING_PICTURE_BYTES, ring_slots};
        for (w, h) in [(640, 360), (1920, 1080), (3456, 1944), (3840, 2160)] {
            let pictures = ring_slots(w, h) as u64 + 1;
            let bytes = pictures * 4 * w as u64 * h as u64;
            assert!(bytes <= RING_PICTURE_BYTES, "{w}x{h}: {bytes}");
            assert!(ring_slots(w, h) >= crate::gop_ring::MIN_SLOTS, "{w}x{h}");
        }
        assert_eq!(ring_slots(7680, 4320), 0, "8K stays on the seek chain");
        for slots in 8..50 {
            // Fast enough for the shortest chunk. `kept` has no more slots, so one more panics.
            let (reel, mut t) = reel_of(slots, 20.0, 0.075, 0.005);
            t.press_j(&reel, 0.0).unwrap();
            reel.run(&mut t, 5.0);
            assert!(t.ring_play(), "{slots} slots");
            assert!(reel.most_kept.get() <= slots);
            reel.never_forward();
        }
        let (reel, mut t) = reel_of(0, 20.0, 0.085, 0.001);
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 3.0);
        assert!(!reel.log.borrow().iter().any(|l| l == "frame-step"));
    }

    /// A covered window stops the paints, and a busy machine stops the ticks. Neither says that
    /// the ring cannot play the file.
    #[test]
    fn a_covered_window_or_a_stall_is_no_failure() {
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 2.0);
        for _ in 0..2000 {
            reel.mpv(&mut t);
            t.tick(&reel, reel.now.get()).unwrap();
        }
        assert!(t.ring_play(), "covered");
        reel.now.set(reel.now.get() + 30.0);
        reel.run(&mut t, 2.0);
        assert!(t.ring_play(), "stalled");
        reel.never_forward();
    }

    #[test]
    fn a_second_speed_is_judged_by_what_the_ring_measured() {
        // 15 ms a picture: enough for 40 ms at 1x, not for 20 ms at 2x with the seeks.
        let (reel, mut t) = fast();
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 2.0);
        assert!(t.ring_play());
        t.press_j(&reel, reel.now.get()).unwrap();
        assert!(!t.ring_play());
        // A faster machine keeps it.
        let (reel, mut t) = reel_of(44, 20.0, 0.085, 0.005);
        t.press_j(&reel, 0.0).unwrap();
        reel.run(&mut t, 2.0);
        t.press_j(&reel, reel.now.get()).unwrap();
        reel.run(&mut t, 2.0);
        assert!(t.ring_play());
        reel.never_forward();
    }
}
