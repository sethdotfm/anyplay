//! Backward play from kept pictures (SPEC 4.3). A chunk of frames below the playhead is decoded
//! forward with `frame-step`, copied by the renderer and shown in reverse, while the chunk below
//! it is decoded. mpv hands out only the picture on screen, so the renderer keeps the copies.

use crate::core::Error;
use crate::transport::Backend;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

/// The fewest pictures a ring works with: two chunks of four.
pub const MIN_SLOTS: usize = 8;
/// The most pictures of one chunk. A longer chunk only makes the first picture later.
const MAX_CHUNK: usize = 32;
/// The first chunk is short, so a picture shows soon after the press.
const FIRST_CHUNK: usize = 8;
/// Seconds before the ring gives up. A seek of a UHD long GOP takes over a second, and a seek
/// that still runs is never sent again.
const SEEK_PATIENCE_S: f64 = 10.0;
const COPY_PATIENCE_S: f64 = 3.0;
/// The most one update adds to a wait, so a stalled UI does not use the patience up.
const MAX_WAIT_STEP_S: f64 = 0.1;

#[derive(Debug, Default)]
struct Io {
    slots: usize,
    /// Moves when the kept pictures no longer fit what the renderer draws.
    epoch: u64,
    active: bool,
    /// Slot to copy into, and whether a picture drawn earlier will do, if `fresh`.
    want: Option<(usize, bool)>,
    /// mpv drew a new frame since the last seek. A seek's restart can come before its frame.
    fresh: bool,
    done: bool,
    show: Option<usize>,
    /// Paints since the ring started. A covered window has none, and then nothing is waited for.
    paints: u64,
}

/// What the transport and the renderer share. The transport asks for copies and picks the one on
/// screen; the renderer makes them.
#[derive(Clone, Debug, Default)]
pub struct RingLink(Arc<Mutex<Io>>);

impl RingLink {
    fn io(&self) -> MutexGuard<'_, Io> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The renderer: how many pictures it can keep at its present size.
    pub fn set_slots(&self, slots: usize) {
        let mut io = self.io();
        if io.slots != slots {
            io.slots = slots;
            io.epoch += 1;
        }
    }

    /// The renderer: the picture changed with no new frame (zoom, LUT), so the copies are stale.
    pub fn invalidate(&self) {
        self.io().epoch += 1;
    }

    /// The renderer: while true it shows `shown`, not what mpv draws.
    pub fn active(&self) -> bool {
        self.io().active
    }

    pub fn shown(&self) -> Option<usize> {
        self.io().show
    }

    /// The renderer, once a paint after mpv drew: the slot to copy mpv's picture into now.
    /// `new_picture` says that mpv drew a new frame in this paint, not a redraw.
    pub fn take_capture(&self, new_picture: bool) -> Option<usize> {
        let mut io = self.io();
        io.paints += 1;
        io.fresh |= new_picture;
        let (slot, drawn_will_do) = io.want?;
        if !(new_picture || drawn_will_do && io.fresh) {
            return None;
        }
        io.want = None;
        io.done = true;
        Some(slot)
    }
}

#[derive(Debug, PartialEq)]
enum Phase {
    /// The seek to the start of the chunk has not restarted yet.
    Seek,
    Copy,
}

#[derive(Debug)]
struct Fill {
    /// Seconds the chunk's seek asked for.
    from: f64,
    /// Seconds: the chunk ends below this time.
    top: f64,
    /// Pictures the chunk may hold.
    len: usize,
    /// Seconds and slot, in file order.
    got: Vec<(f64, usize)>,
    slot: usize,
    phase: Phase,
    /// Seconds of painted updates spent on the picture asked for.
    waited: f64,
}

/// What `tick` found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Running,
    /// The first frame of the file is on screen.
    AtStart,
    /// No picture came: the seek chain is the way to play this file.
    GiveUp,
}

/// One backward play from the ring.
#[derive(Debug)]
pub(crate) struct RingPlay {
    link: RingLink,
    frame_s: f64,
    chunk: usize,
    epoch: u64,
    /// Kept pictures, seconds and slot, lowest first.
    kept: VecDeque<(f64, usize)>,
    free: Vec<usize>,
    fill: Option<Fill>,
    /// Pictures of the next chunk. It doubles up to `chunk`: a long second chunk would not be
    /// ready when the short first one ran out.
    next_len: usize,
    /// Seconds of the picture on screen.
    shown: Option<f64>,
    /// No frame is left below the lowest kept one.
    bottom: bool,
    /// The time and paint count of the last tick.
    seen: Option<(f64, u64)>,
}

impl RingPlay {
    /// `None` when the renderer cannot keep `MIN_SLOTS` pictures.
    pub(crate) fn new(link: RingLink, frame_s: f64) -> Option<Self> {
        let (slots, epoch) = {
            let mut io = link.io();
            if io.slots < MIN_SLOTS {
                return None;
            }
            io.active = true;
            io.show = None;
            io.want = None;
            io.done = false;
            (io.slots, io.epoch)
        };
        let chunk = (slots / 2).min(MAX_CHUNK);
        Some(Self {
            link,
            frame_s,
            chunk,
            epoch,
            kept: VecDeque::new(),
            free: (0..chunk * 2).collect(),
            fill: None,
            next_len: FIRST_CHUNK,
            shown: None,
            bottom: false,
            seen: None,
        })
    }

    /// Seconds of the picture on screen. `None` before the first one.
    pub(crate) fn shown(&self) -> Option<f64> {
        self.shown
    }

    /// Drops the pictures: the playhead jumped, or they are stale.
    pub(crate) fn reset(&mut self) {
        {
            let mut io = self.link.io();
            io.want = None;
            io.done = false;
            // The renderer keeps the old picture on screen; its slot is free to be written.
            io.show = None;
            self.epoch = io.epoch;
            self.chunk = (io.slots / 2).min(MAX_CHUNK);
        }
        self.kept.clear();
        self.free = (0..self.chunk * 2).collect();
        self.fill = None;
        self.next_len = FIRST_CHUNK;
        self.shown = None;
        self.bottom = false;
    }

    /// False once the renderer can no longer keep enough pictures.
    pub(crate) fn fits(&self) -> bool {
        self.link.io().slots >= MIN_SLOTS
    }

    pub(crate) fn restarted(&mut self) {
        if let Some(f) = self.fill.as_mut()
            && f.phase == Phase::Seek
        {
            f.phase = Phase::Copy;
            f.waited = 0.0;
            self.link.io().want = Some((f.slot, true));
        }
    }

    /// Moves the playhead down by `travel` seconds, as far as the kept pictures go, picks the
    /// picture for it and keeps the chunks coming.
    pub(crate) fn tick(
        &mut self,
        b: &impl Backend,
        playhead: &mut f64,
        travel: f64,
        now: f64,
    ) -> Result<Step, Error> {
        if self.link.io().epoch != self.epoch {
            self.reset();
        }
        let paints = self.link.io().paints;
        let (then, painted) = self.seen.replace((now, paints)).unwrap_or((now, paints));
        if let Some(f) = self.fill.as_mut()
            && paints != painted
        {
            f.waited += (now - then).clamp(0.0, MAX_WAIT_STEP_S);
            let patience = match f.phase {
                Phase::Seek => SEEK_PATIENCE_S,
                Phase::Copy => COPY_PATIENCE_S,
            };
            if f.waited > patience {
                return Ok(Step::GiveUp);
            }
        }
        self.collect(b)?;
        if let Some(&(low, _)) = self.kept.front() {
            // A short supply or a slow update holds the playhead: no frame is skipped.
            let floor = self
                .kept
                .iter()
                .rev()
                .map(|&(t, _)| t)
                .find(|&t| self.shown.is_some_and(|s| t < s))
                .unwrap_or(low);
            *playhead = (*playhead - travel).max(floor.min(*playhead));
            let at = self
                .kept
                .iter()
                .rposition(|&(t, _)| t <= *playhead + self.frame_s * 1e-2)
                .unwrap_or(0);
            let (t, slot) = self.kept[at];
            self.shown = Some(t);
            self.link.io().show = Some(slot);
            self.free.extend(self.kept.drain(at + 1..).map(|(_, s)| s));
            if self.bottom && at == 0 && *playhead <= low + self.frame_s * 1e-2 {
                return Ok(Step::AtStart);
            }
        }
        let len = self.next_len.min(self.chunk);
        if self.fill.is_none() && !self.bottom && self.free.len() >= len {
            let top = match self.kept.front() {
                Some(&(low, _)) => low,
                None => *playhead + self.frame_s,
            };
            self.next_len = len * 2;
            self.start(b, top, len)?;
        }
        Ok(Step::Running)
    }

    fn start(&mut self, b: &impl Backend, top: f64, len: usize) -> Result<(), Error> {
        let Some(slot) = self.free.pop() else {
            return Ok(());
        };
        // A quarter frame early, as `Transport::aim` seeks.
        let from = (top - (len as f64 + 0.25) * self.frame_s).max(0.0);
        self.fill = Some(Fill {
            from,
            top,
            len,
            got: Vec::new(),
            slot,
            phase: Phase::Seek,
            waited: 0.0,
        });
        self.link.io().fresh = false;
        b.command(&["seek", &format!("{from:.6}"), "absolute+exact"])
    }

    /// Takes the copy that the renderer made, and steps to the next frame of the chunk.
    fn collect(&mut self, b: &impl Backend) -> Result<(), Error> {
        let Some(f) = self.fill.as_mut() else {
            return Ok(());
        };
        if f.phase == Phase::Seek || !std::mem::take(&mut self.link.io().done) {
            return Ok(());
        }
        let Some(t) = b.property_f64("time-pos") else {
            return Ok(());
        };
        if f.got
            .last()
            .is_some_and(|&(l, _)| t <= l + self.frame_s * 1e-2)
        {
            // A redraw of the frame before: the step has not landed.
            self.link.io().want = Some((f.slot, false));
            return Ok(());
        }
        let below = t < f.top - self.frame_s / 2.0;
        // The restart of a seek that another replaced: mpv still stands elsewhere.
        if f.got.is_empty()
            && (t < f.from - self.frame_s
                || t > f.top + self.frame_s / 2.0
                || (!below && f.from > 0.0))
        {
            let mut io = self.link.io();
            io.fresh = false;
            io.want = Some((f.slot, true));
            return Ok(());
        }
        if below {
            f.got.push((t, f.slot));
            f.waited = 0.0;
            // The last frame below `top` needs no step past it: there may be none.
            if t < f.top - self.frame_s * 1.5 {
                // More frames than slots: the lowest goes, so the chunk still ends at `top`.
                f.slot = match self.free.pop() {
                    Some(slot) if f.got.len() < f.len => slot,
                    spare => {
                        self.free.extend(spare);
                        f.got.remove(0).1
                    }
                };
                self.link.io().want = Some((f.slot, false));
                return b.command(&["frame-step"]);
            }
        }
        let f = self.fill.take().expect("checked above");
        if !below {
            self.free.push(f.slot);
        }
        // Empty only when the seek to zero landed at or after `top`: nothing is below it.
        if f.got.is_empty() {
            self.bottom = true;
        }
        if f.got.first().is_some_and(|&(t, _)| t <= self.frame_s / 2.0) {
            self.bottom = true;
        }
        for p in f.got.into_iter().rev() {
            self.kept.push_front(p);
        }
        Ok(())
    }
}

impl Drop for RingPlay {
    fn drop(&mut self) {
        let mut io = self.link.io();
        io.active = false;
        io.want = None;
        io.done = false;
        io.show = None;
    }
}
