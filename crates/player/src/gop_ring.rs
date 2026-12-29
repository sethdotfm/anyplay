//! Backward play from kept pictures (SPEC 7.12). A chunk of frames below the picture on screen is
//! decoded forward with `frame-step`, copied by the renderer and shown in reverse, while the chunk
//! below it is decoded. mpv hands out only the picture on screen, so the renderer keeps the copies.
//!
//! The ring and the seek chain use one core, so both show the same LUT, captions and framing. The
//! first chunk is a trial: the chain's last picture stays on screen until the measured times say
//! that the ring keeps up.

use crate::core::Error;
use crate::transport::Backend;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

/// The fewest pictures a ring works with.
pub const MIN_SLOTS: usize = 8;
/// The most pictures of one chunk. A longer chunk only costs memory.
pub const MAX_CHUNK: usize = 32;
/// The trial is short: the picture on screen stands still for it.
const TRIAL_CHUNK: usize = 5;
/// Frame steps up from the chain's picture that are timed before a trial. They need no seek, so a
/// slow machine is refused at a small cost.
const PROBE_STEPS: usize = 3;
/// Chase seeks in a row that must be slow before a trial. One slow seek is a hiccup.
const SLOW_SEEKS: u32 = 3;
/// Trials and rings of one file that may fail before the file stays on the seek chain.
const MAX_FAILURES: u8 = 2;
/// Seconds. Only a lost restart ends the wait for a seek: a UHD seek of a long GOP takes seconds.
const SEEK_PATIENCE_S: f64 = 10.0;
/// The most one update adds to a measured time, so a stall of the UI does not count as decode.
const MAX_WAIT_STEP_S: f64 = 0.1;
/// Share of the played time that lateness is forgiven.
const LATE_DECAY: f64 = 0.1;
/// Updates that a trial waits for the renderer to draw the chain's picture.
const DRAW_WAIT: u8 = 4;

/// The limits of the gate (SPEC 7.12).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingRule {
    /// A chase seek longer than this many frames is slow. The chain also shows most frames a
    /// little under it, and a trial could then cost more than the ring wins.
    pub slow_seek_frames: f64,
    /// Share of the time on screen of a chunk that the decode of the next one may take.
    pub headroom: f64,
    /// Seconds that the steps of a trial may be behind that share before it ends.
    pub trial_slack_s: f64,
    /// Seconds. A ring that is later than this goes back to the seek chain.
    pub max_late_s: f64,
}

impl Default for RingRule {
    fn default() -> Self {
        RingRule {
            slow_seek_frames: 1.75,
            headroom: 0.8,
            trial_slack_s: 0.06,
            max_late_s: 0.5,
        }
    }
}

impl RingRule {
    /// Runs the ring on any machine, for the tests of its pictures on a runner that is too slow.
    pub fn always() -> Self {
        RingRule {
            slow_seek_frames: 0.0,
            headroom: f64::INFINITY,
            trial_slack_s: f64::INFINITY,
            max_late_s: f64::INFINITY,
        }
    }

    /// `seek_s` for the seek and `picture_s` for each picture, against `need_s` on screen for each.
    pub fn keeps_up(&self, seek_s: f64, picture_s: f64, pictures: usize, need_s: f64) -> bool {
        let n = pictures as f64;
        seek_s + n * picture_s <= self.headroom * n * need_s
    }
}

/// The pictures of one chunk for a ring of `slots`. The rest of the slots hold what is on screen
/// while the chunk is decoded.
pub fn chunk_of(slots: usize) -> usize {
    (slots * 3 / 4).saturating_sub(1).min(MAX_CHUNK)
}

/// What the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// Each picture that mpv draws.
    #[default]
    Mpv,
    /// The kept picture of `shown`. What mpv draws is for the ring only.
    Kept,
    /// The picture that is there, until the seek after a ring lands. The copies are free.
    Hold,
}

#[derive(Debug, Default)]
struct Io {
    size: (i32, i32),
    slots: usize,
    /// Moves when the kept pictures no longer fit what the renderer draws.
    epoch: u64,
    screen: Screen,
    /// Slot to copy into, and whether a picture drawn earlier will do, if `fresh`.
    want: Option<(usize, bool)>,
    /// mpv drew a new frame since the last seek. A seek's restart can come before its frame.
    fresh: bool,
    show: Option<usize>,
    /// New frames that the renderer drew.
    frames: u64,
    /// Paints so far. A covered window has none, and then nothing is waited for.
    paints: u64,
    frame_s: f64,
    /// Slots with no picture that is needed.
    free: Vec<usize>,
    fill: Option<Fill>,
}

/// One chunk on its way.
#[derive(Debug)]
struct Fill {
    /// Seconds the chunk's seek asked for.
    from: f64,
    /// Seconds: the chunk ends below the picture of this time.
    top: f64,
    /// Pictures the chunk may hold.
    len: usize,
    /// Seconds and slot, in file order.
    got: Vec<(f64, usize)>,
    /// The slot of the picture asked for. `None` while every slot holds a picture.
    slot: Option<usize>,
    /// The seek to `from` has not restarted yet.
    seeking: bool,
    /// Only the time counts: it ends after `len` pictures, and none of them is shown.
    probe: bool,
    /// mpv is at `top`: the chunk is complete.
    whole: bool,
    /// The lowest pictures went, so the chunk does not reach down to `from`.
    cut: bool,
    /// Measured seconds of the seek, and of the pictures after it.
    seek_s: f64,
    pictures_s: f64,
}

/// What the transport and the renderer share. The transport asks for chunks and picks the picture
/// on screen; the renderer makes the copies.
#[derive(Clone, Debug, Default)]
pub struct RingLink(Arc<Mutex<Io>>);

impl RingLink {
    fn io(&self) -> MutexGuard<'_, Io> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The renderer, before each paint: the size of the picture and how many it can keep.
    pub fn set_picture(&self, size: (i32, i32), slots: usize) {
        let mut io = self.io();
        if (io.size, io.slots) != (size, slots) {
            (io.size, io.slots) = (size, slots);
            io.epoch += 1;
        }
    }

    /// The picture changed with no new frame (zoom, LUT, captions), so the copies are stale.
    pub fn invalidate(&self) {
        self.io().epoch += 1;
    }

    pub fn screen(&self) -> Screen {
        self.io().screen
    }

    pub fn shown(&self) -> Option<usize> {
        self.io().show
    }

    /// The renderer, in each paint after mpv drew: the slot to copy mpv's picture into now.
    /// `new_picture` says that mpv drew a new frame in this paint, not a redraw.
    pub fn painted(&self, new_picture: bool) -> Option<usize> {
        let mut io = self.io();
        io.paints += 1;
        io.frames += u64::from(new_picture);
        io.fresh |= new_picture;
        let (slot, drawn_will_do) = io.want?;
        if !(new_picture || drawn_will_do && io.fresh) {
            return None;
        }
        io.want = None;
        Some(slot)
    }

    /// The renderer, once the copy that `painted` asked for is made. It steps to the next frame
    /// here and not in the next update, so a picture takes one paint and not two.
    pub fn copied(&self, b: &impl Backend) -> Result<(), Error> {
        self.io().take_copy(b)
    }

    fn show_from(&self, screen: Screen) {
        let mut io = self.io();
        io.screen = screen;
        io.want = None;
        io.show = None;
        io.fill = None;
        io.free = Vec::new();
        io.fresh = false;
    }
}

impl Io {
    /// Asks for the chunk of `len` pictures below `top`, `span` frame durations down from it.
    fn start(&mut self, b: &impl Backend, top: f64, len: usize, span: f64) -> Result<(), Error> {
        // A quarter frame early, as `Transport::aim` seeks.
        let from = (top - (span + 0.25) * self.frame_s).max(0.0);
        self.fill = Some(Fill {
            from,
            top,
            len,
            got: Vec::new(),
            slot: self.free.pop(),
            seeking: true,
            probe: false,
            whole: false,
            cut: false,
            seek_s: 0.0,
            pictures_s: 0.0,
        });
        self.fresh = false;
        b.command(&["seek", &format!("{from:.6}"), "absolute+exact"])
    }

    /// Asks for the frames above `shown`, where mpv stands, to time them.
    fn probe(&mut self, b: &impl Backend, shown: f64) -> Result<(), Error> {
        let slot = self.free.pop();
        self.fill = Some(Fill {
            // A redraw of `shown` is then too early to count.
            from: shown + 1.5 * self.frame_s,
            top: f64::INFINITY,
            len: PROBE_STEPS,
            got: Vec::new(),
            slot,
            seeking: false,
            probe: true,
            whole: false,
            cut: false,
            seek_s: 0.0,
            pictures_s: 0.0,
        });
        self.want = slot.map(|s| (s, false));
        b.command(&["frame-step"])
    }

    /// Goes on with a chunk that had no slot, once the screen has let go of a picture.
    fn feed(&mut self, b: &impl Backend) -> Result<(), Error> {
        if let Some(f) = self.fill.as_mut()
            && !f.seeking
            && !f.whole
            && f.slot.is_none()
            && let Some(slot) = self.free.pop()
        {
            f.slot = Some(slot);
            self.want = Some((slot, false));
            b.command(&["frame-step"])?;
        }
        Ok(())
    }

    fn take_copy(&mut self, b: &impl Backend) -> Result<(), Error> {
        let Some(f) = self.fill.as_mut().filter(|f| !f.seeking && !f.whole) else {
            return Ok(());
        };
        let Some(slot) = f.slot else {
            return Ok(());
        };
        let Some(t) = b.property_f64("time-pos") else {
            self.want = Some((slot, true));
            return Ok(());
        };
        let tiny = self.frame_s * 1e-2;
        let early = match f.got.last() {
            // A redraw of the frame before: the step has not landed.
            Some(&(last, _)) => t <= last + tiny,
            None => t < f.from - self.frame_s,
        };
        if early {
            self.want = Some((slot, false));
            return Ok(());
        }
        // `top` is a frame of the file, so stepping up to it ends, also with a varying rate.
        if t < f.top - tiny {
            f.got.push((t, slot));
            if f.probe && f.got.len() == f.len {
                f.whole = true;
                return Ok(());
            }
            f.slot = if f.got.len() > f.len {
                // More frames than expected: the lowest goes, so the chunk still ends at `top`.
                f.cut = true;
                Some(f.got.remove(0).1)
            } else {
                self.free.pop()
            };
            if let Some(slot) = f.slot {
                self.want = Some((slot, false));
                b.command(&["frame-step"])?;
            }
            return Ok(());
        }
        if f.got.is_empty() && f.from > 0.0 {
            // One frame is longer than the chunk: look further down.
            let (top, len) = (f.top, f.len);
            let span = (f.top - f.from) / self.frame_s * 4.0;
            self.free.push(slot);
            return self.start(b, top, len, span);
        }
        f.whole = true;
        self.free.push(slot);
        Ok(())
    }
}

/// What `tick` found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Running,
    /// The first frame of the file is on screen.
    AtStart,
    /// The seek chain goes on.
    Leave {
        /// The ring was too slow. False when only its pictures are stale.
        failed: bool,
    },
}

/// One backward play from the ring.
#[derive(Debug)]
struct RingPlay {
    link: RingLink,
    rule: RingRule,
    frame_s: f64,
    /// The most pictures of a chunk.
    chunk: usize,
    epoch: u64,
    /// Nothing is shown yet: the first chunk is measured.
    trial: bool,
    /// The steps before the first chunk are still to be timed.
    probe: bool,
    /// Kept pictures, seconds and slot, lowest first.
    kept: VecDeque<(f64, usize)>,
    /// Pictures of the next chunk. It doubles up to `chunk`: a long second chunk would not be
    /// ready when the short first one ran out.
    next_len: usize,
    /// Seconds of the picture on screen.
    shown: f64,
    /// No frame is left below the lowest kept one.
    bottom: bool,
    /// The time and paint count of the last update that was painted.
    seen: (f64, u64),
    /// Seconds behind the playhead of an ideal play.
    late_s: f64,
}

impl RingPlay {
    /// `shown`: seconds of the picture on screen. The ring goes on with the frame below it.
    fn new(
        link: RingLink,
        rule: RingRule,
        frame_s: f64,
        (shown, probe): (f64, bool),
        now: f64,
    ) -> Self {
        link.show_from(Screen::Kept);
        let (slots, epoch, paints) = {
            let mut io = link.io();
            io.frame_s = frame_s;
            io.free = (0..io.slots).collect();
            (io.slots, io.epoch, io.paints)
        };
        let chunk = chunk_of(slots);
        Self {
            link,
            rule,
            frame_s,
            chunk,
            epoch,
            trial: true,
            probe,
            kept: VecDeque::new(),
            next_len: TRIAL_CHUNK.min(chunk),
            shown,
            bottom: false,
            seen: (now, paints),
            late_s: 0.0,
        }
    }

    fn restarted(&self) {
        let mut io = self.link.io();
        if let Some(f) = io.fill.as_mut()
            && f.seeking
        {
            f.seeking = false;
            io.want = f.slot.map(|s| (s, true));
        }
    }

    /// Moves the playhead down at `speed`, as far as the kept pictures go, picks the picture for
    /// it and keeps the chunks coming.
    fn tick(
        &mut self,
        b: &impl Backend,
        playhead: &mut f64,
        speed: f64,
        pace: &mut Pace,
        now: f64,
    ) -> Result<Step, Error> {
        let (epoch, paints) = {
            let io = self.link.io();
            (io.epoch, io.paints)
        };
        if epoch != self.epoch {
            return Ok(Step::Leave { failed: false });
        }
        let need_s = self.frame_s / speed;
        let mut dt = 0.0;
        if paints != self.seen.1 {
            dt = (now - self.seen.0).clamp(0.0, MAX_WAIT_STEP_S);
            self.seen = (now, paints);
        }
        // Also a chunk that became whole since the last update: its last picture took time too.
        if let Some(f) = self.link.io().fill.as_mut() {
            if f.seeking {
                f.seek_s += dt;
                if f.seek_s > SEEK_PATIENCE_S {
                    return Ok(Step::Leave { failed: true });
                }
            } else if f.slot.is_some() || f.whole {
                f.pictures_s += dt;
                // What is left for a picture once the seek is paid.
                let spare = self.rule.headroom * need_s - pace.seek_s() / self.chunk as f64;
                let share = self.rule.headroom * need_s * f.got.len() as f64;
                let behind = !f.probe && f.pictures_s > share + self.rule.trial_slack_s;
                // Over the time for all its steps: it cannot pass any more. A chunk also steps
                // onto the picture above it.
                let steps = f.len + usize::from(!f.probe);
                let hopeless = f.pictures_s > spare * steps as f64 && f.from > 0.0;
                if self.trial && (hopeless || behind) {
                    return Ok(Step::Leave { failed: true });
                }
            }
        }
        self.end_probe();
        if let Some(done) = self.take_chunk() {
            pace.seek(done.seek_s);
            pace.picture_s = done.pictures_s / (done.pictures + 1) as f64;
            if self.trial {
                let fits = self.bottom
                    || self
                        .rule
                        .keeps_up(pace.seek_s(), pace.picture_s, self.chunk, need_s);
                if !fits {
                    return Ok(Step::Leave { failed: true });
                }
                self.trial = false;
                dt = 0.0;
            }
            // Long enough to pay for its own seek, and twice the last one until then.
            let spare = self.rule.headroom * need_s - pace.picture_s;
            let least = (pace.seek_s() / spare).ceil().max(1.0) as usize;
            self.next_len = (done.pictures * 2).max(least).min(self.chunk);
        }
        if !self.trial && self.play(playhead, speed, dt) {
            return Ok(Step::AtStart);
        }
        if self.late_s > self.rule.max_late_s {
            return Ok(Step::Leave { failed: true });
        }
        let mut io = self.link.io();
        io.feed(b)?;
        if std::mem::take(&mut self.probe) {
            return io.probe(b, self.shown).map(|()| Step::Running);
        }
        if io.fill.is_none() && !self.bottom && !io.free.is_empty() {
            let top = self.kept.front().map_or(self.shown, |&(low, _)| low);
            io.start(b, top, self.next_len, self.next_len as f64)?;
        }
        drop(io);
        Ok(Step::Running)
    }

    /// Shows the picture for the playhead `dt` later. True on the first frame of the file.
    fn play(&mut self, playhead: &mut f64, speed: f64, dt: f64) -> bool {
        let tiny = self.frame_s * 1e-2;
        let wanted = *playhead - speed * dt;
        // The next kept picture down. A short supply or a slow update holds the playhead there:
        // no frame is skipped.
        let next = self.kept.iter().rposition(|&(t, _)| t < self.shown - tiny);
        let floor = next.map_or(self.shown, |i| self.kept[i].0);
        *playhead = wanted.max(floor).min(*playhead);
        let held = (*playhead - wanted) / speed;
        if !(self.bottom && self.kept.len() <= 1) {
            self.late_s = (self.late_s + held - LATE_DECAY * dt).max(0.0);
        }
        if let Some(i) = next
            && *playhead <= self.kept[i].0 + tiny
        {
            let (t, slot) = self.kept[i];
            self.shown = t;
            let mut io = self.link.io();
            io.show = Some(slot);
            io.free.extend(self.kept.drain(i + 1..).map(|(_, s)| s));
        }
        self.bottom
            && self
                .kept
                .front()
                .is_none_or(|&(low, _)| self.shown <= low + tiny)
    }

    /// The timed steps were fast enough. Their pictures are of frames that are gone.
    fn end_probe(&self) {
        let mut io = self.link.io();
        if let Some(f) = io.fill.take_if(|f| f.probe && f.whole) {
            io.free.extend(f.got.into_iter().map(|(_, slot)| slot));
        }
    }

    /// Moves a whole chunk to the kept pictures. Returns what it took.
    fn take_chunk(&mut self) -> Option<Chunk> {
        let f = self.link.io().fill.take_if(|f| f.whole)?;
        self.bottom = f.from <= 0.0 && !f.cut;
        let pictures = f.got.len().max(1);
        for p in f.got.into_iter().rev() {
            self.kept.push_front(p);
        }
        Some(Chunk {
            pictures,
            seek_s: f.seek_s,
            pictures_s: f.pictures_s,
        })
    }
}

struct Chunk {
    pictures: usize,
    seek_s: f64,
    pictures_s: f64,
}

impl Drop for RingPlay {
    fn drop(&mut self) {
        self.link.show_from(Screen::Mpv);
    }
}

/// What this file measured on this machine, in seconds.
#[derive(Debug, Default)]
struct Pace {
    /// The last three seeks.
    seeks: VecDeque<f64>,
    /// One step of a chunk: decode, draw and copy a picture.
    picture_s: f64,
}

impl Pace {
    fn seek(&mut self, s: f64) {
        if self.seeks.len() == 3 {
            self.seeks.pop_front();
        }
        self.seeks.push_back(s);
    }

    /// The slowest: the depth in the GOP changes the time of a seek.
    fn seek_s(&self) -> f64 {
        self.seeks.iter().copied().fold(0.0, f64::max)
    }
}

/// The picture on screen stays until the first seek after a ring lands.
#[derive(Debug)]
struct Hold {
    link: RingLink,
    /// Seconds of that picture, or of the target of the operator's seek.
    at: f64,
    /// The target of the chain's seek that the hold waits for.
    next: Option<f64>,
    /// The target of a chunk's seek that still ran. Its restart ends nothing.
    stale: Option<f64>,
    /// The seek landed. Its picture can come some updates later.
    landed: Option<u8>,
    until: f64,
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.link.show_from(Screen::Mpv);
    }
}

/// The gate: it decides if a backward play shows the ring or the seek chain.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    link: Option<RingLink>,
    rule: RingRule,
    play: Option<RingPlay>,
    hold: Option<Hold>,
    /// The place of a hold that ended, until mpv's own position was there, and when to stop.
    landed: Cell<Option<(f64, f64)>>,
    pace: Pace,
    slow_seeks: u32,
    /// Frames drawn when the last chase seek went out, and how many there are with its picture.
    /// The seek can go out before the picture of the one before is drawn.
    drawn: (u64, u64),
    /// A trial waits for the chain's picture of this time, for so many updates.
    due: Option<(f64, u8)>,
    /// This backward play stays on the seek chain.
    refused: bool,
    failures: u8,
    hidden: bool,
}

impl Gate {
    pub(crate) fn set_link(&mut self, link: RingLink) {
        self.link = Some(link);
    }

    pub(crate) fn set_rule(&mut self, rule: RingRule) {
        self.rule = rule;
    }

    /// Nothing copies the pictures of a hidden window.
    pub(crate) fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub(crate) fn invalidate(&self) {
        if let Some(l) = &self.link {
            l.invalidate();
        }
    }

    pub(crate) fn new_file(&mut self) {
        self.play = None;
        self.hold = None;
        self.landed.set(None);
        self.pace = Pace::default();
        self.failures = 0;
        self.new_play();
    }

    pub(crate) fn new_play(&mut self) {
        self.slow_seeks = 0;
        self.due = None;
        self.refused = false;
    }

    /// The ring decodes: mpv's position is not that of the picture on screen.
    pub(crate) fn playing(&self) -> bool {
        self.play.is_some()
    }

    pub(crate) fn pace(&self) -> (f64, f64) {
        (self.pace.seek_s(), self.pace.picture_s)
    }

    /// The chain's first seek after a ring runs, and its picture is not on screen yet. One more seek
    /// would start that wait again, and with slow seeks the old picture would stay.
    pub(crate) fn waits_for_chain(&self) -> bool {
        self.hold.as_ref().is_some_and(|h| h.next.is_some())
    }

    /// The ring's pictures are on screen, after its trial.
    pub(crate) fn showing(&self) -> bool {
        self.play.as_ref().is_some_and(|p| !p.trial)
    }

    /// The picture on screen is not mpv's.
    pub(crate) fn busy(&self) -> bool {
        self.play.is_some() || self.hold.is_some()
    }

    /// Seconds of the picture on screen, while mpv's position is not that.
    pub(crate) fn position(&self) -> Option<f64> {
        let hold = || self.hold.as_ref().map(|h| h.at);
        self.play.as_ref().map(|p| p.shown).or_else(hold)
    }

    /// The position for the readout. mpv's own can trail the end of a hold by an update.
    pub(crate) fn readout(&self, mpv: Option<f64>, frame_s: f64) -> Option<f64> {
        if let Some((p, _)) = self.landed.get()
            && mpv.is_some_and(|m| (m - p).abs() <= frame_s * 1.5)
        {
            // From here mpv's position is right, also when the chain goes on from it.
            self.landed.set(None);
        }
        self.position()
            .or_else(|| self.landed.get().map(|l| l.0))
            .or(mpv)
    }

    /// The chain sends an exact seek to `t`.
    pub(crate) fn chase_sent(&mut self, t: f64) {
        if let Some(l) = &self.link {
            let frames = l.io().frames;
            self.drawn = (frames, frames.max(self.drawn.1) + 1);
        }
        if let Some(h) = self.hold.as_mut() {
            h.next = Some(t);
        }
    }

    /// An exact chase seek took `took` seconds. The trial starts once its picture is drawn.
    pub(crate) fn chase_landed(&mut self, b: &impl Backend, took: f64, frame_s: f64, speed: f64) {
        self.pace.seek(took);
        let slow = took > frame_s * self.rule.slow_seek_frames;
        self.slow_seeks = if slow { self.slow_seeks + 1 } else { 0 };
        let slots = self.link.as_ref().map_or(0, |l| l.io().slots);
        // With pictures that cost nothing: if the seeks alone are too slow, no trial can pass.
        let hope =
            slots >= MIN_SLOTS && self.keeps_up_at(self.pace.seek_s(), 0.0, slots, frame_s, speed);
        if self.slow_seeks >= SLOW_SEEKS
            && hope
            && !self.refused
            && !self.hidden
            && self.hold.is_none()
            && self.failures < MAX_FAILURES
        {
            self.due = b.property_f64("time-pos").map(|t| (t, DRAW_WAIT));
        }
    }

    fn keeps_up_at(&self, seek_s: f64, pic_s: f64, slots: usize, frame_s: f64, speed: f64) -> bool {
        self.rule
            .keeps_up(seek_s, pic_s, chunk_of(slots), frame_s / speed)
    }

    /// The running ring is fast enough for a new speed, by what its last chunk took.
    pub(crate) fn takes_speed(&self, speed: f64) -> bool {
        self.play.as_ref().is_none_or(|p| {
            p.trial
                || self.rule.keeps_up(
                    self.pace.seek_s(),
                    self.pace.picture_s,
                    p.chunk,
                    p.frame_s / speed,
                )
        })
    }

    /// A trial waits: no chase seek goes out before it.
    pub(crate) fn is_due(&self) -> bool {
        self.due.is_some()
    }

    /// Starts the trial that waits, once the renderer drew the chain's picture. Returns the
    /// place that it goes on from. mpv goes to `end` at most: the end of the file or of a loop.
    pub(crate) fn start_due(
        &mut self,
        b: &impl Backend,
        frame_s: f64,
        end: f64,
        now: f64,
    ) -> Result<Option<f64>, Error> {
        let (Some((shown, left)), Some(link)) = (self.due, self.link.clone()) else {
            return Ok(None);
        };
        let frames = link.io().frames;
        if frames < self.drawn.1 {
            // A seek that another one replaced has no picture: any since the last one will do then.
            if left > 0 {
                self.due = Some((shown, left - 1));
                return Ok(None);
            }
            if frames <= self.drawn.0 {
                self.due = None;
                return Ok(None);
            }
        }
        self.due = None;
        self.landed.set(None);
        // A frame step then ends when the frame is decoded, not when its time is up.
        b.set_property("untimed", "yes")?;
        let probe = shown + (PROBE_STEPS as f64 + 1.5) * frame_s < end;
        let from = (shown, probe);
        self.play = Some(RingPlay::new(link, self.rule, frame_s, from, now));
        Ok(Some(shown))
    }

    pub(crate) fn tick(
        &mut self,
        b: &impl Backend,
        playhead: &mut f64,
        speed: f64,
        now: f64,
    ) -> Result<Step, Error> {
        let Some(play) = self.play.as_mut() else {
            return Ok(Step::Running);
        };
        let step = if self.hidden {
            Step::Leave { failed: false }
        } else {
            play.tick(b, playhead, speed, &mut self.pace, now)?
        };
        if step == (Step::Leave { failed: true }) {
            self.refused = true;
            self.failures += 1;
        }
        Ok(step)
    }

    /// Ends the ring, if one runs, and frees its pictures. The picture on screen stays until the
    /// seek that the caller sends next lands. Returns the seconds of that picture.
    pub(crate) fn leave(&mut self, b: &impl Backend, now: f64) -> Result<Option<f64>, Error> {
        self.due = None;
        self.slow_seeks = 0;
        let Some(play) = self.play.take() else {
            return Ok(None);
        };
        let link = play.link.clone();
        let at = play.shown;
        let stale = (link.io().fill.as_ref())
            .filter(|f| f.seeking)
            .map(|f| f.from);
        drop(play);
        link.show_from(Screen::Hold);
        self.hold = Some(Hold {
            link,
            at,
            next: None,
            stale,
            landed: None,
            until: now + SEEK_PATIENCE_S,
        });
        // `pause` also takes back a frame step that has not run yet.
        b.set_property("pause", "yes")?;
        b.set_property("untimed", "no")?;
        Ok(Some(at))
    }

    /// The operator's seek to `t` is what a hold waits for.
    pub(crate) fn hold_at(&mut self, t: f64) {
        if let Some(h) = self.hold.as_mut() {
            h.at = t;
            h.next = None;
        }
        self.landed.set(None);
    }

    pub(crate) fn restarted(&mut self, b: &impl Backend, frame_s: f64) {
        if let Some(p) = &self.play {
            return p.restarted();
        }
        let Some(h) = &self.hold else { return };
        // The chain's own seek can go to the same place as the chunk's.
        let waited_for = h.next.unwrap_or(h.at);
        let stale = h.stale.is_some_and(|from| {
            b.property_f64("time-pos").is_some_and(|t| {
                (t - from).abs() < frame_s * 1.5 && (t - waited_for).abs() > frame_s * 1.5
            })
        });
        // A restart that comes while mpv seeks again is of the seek before.
        if !stale && b.property_str("seeking").as_deref() != Some("yes") {
            self.hold.as_mut().expect("checked above").landed = Some(DRAW_WAIT);
        }
    }

    /// mpv begins a seek: what it drew until now is not its picture.
    pub(crate) fn seek_begins(&mut self) {
        if let Some(h) = self.hold.as_mut() {
            h.landed = None;
            h.link.io().fresh = false;
        }
    }

    /// Each update: ends a hold once the picture of its seek is drawn, or never comes.
    pub(crate) fn update(&mut self, now: f64) {
        self.landed.set(self.landed.get().filter(|l| now <= l.1));
        let Some(h) = self.hold.as_mut() else { return };
        let drawn = h.landed.is_some_and(|n| n == 0 || h.link.io().fresh);
        h.landed = h.landed.map(|n| n.saturating_sub(1));
        if drawn || now > h.until {
            self.landed
                .set(Some((h.next.unwrap_or(h.at), now + MAX_WAIT_STEP_S)));
            self.hold = None;
        }
    }
}
