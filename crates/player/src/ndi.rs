//! An NDI source in mpv (SPEC 5.7). A thread talks to the helper program, takes the pictures and
//! the audio out of its shared memory and hands them to mpv as a Matroska stream of raw BGRA and
//! 32 bit PCM, through the stream callback. mpv then does for it what it does for a camera: the
//! picture, the LUT, the scopes, the audio tap and the volume.

use crate::core::{Core, Error};
use crate::stream_cb::{self, ByteSource, Registration};
use anyplay_ndi_client::helper::Helper;
use anyplay_ndi_client::protocol::{Bandwidth, Format, Message, State};
use anyplay_ndi_client::shm::{FLAG_ALPHA, FLAG_GAP, Ring, Slot};
use anyplay_ndi_client::timecode::NO_TIMECODE;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const PROTOCOL: &str = "anyplay-ndi";

/// How long the helper gets to say hello.
const HELLO_WAIT: Duration = Duration::from_secs(5);
/// A source with no first picture by then shows as no signal, whatever the helper says.
const OPEN_WAIT: Duration = Duration::from_secs(5);
/// A source that stops shows as no signal by then. The helper says so itself after 2 s.
const PICTURE_WAIT: Duration = Duration::from_secs(3);
/// A named area that is gone means that a newer one is on its way. It gets this long.
const AREA_WAIT: Duration = Duration::from_secs(2);
/// This many stops in a row, each of a helper that worked for less than `STEADY`, are the last.
pub const STOPS: u32 = 3;
/// From the hello to the last sign of life, so the wait for a helper that hangs is not in it.
pub const STEADY: Duration = Duration::from_secs(10);
/// The wait for a message. It bounds how late a close is seen.
const TICK: Duration = Duration::from_millis(20);
/// The most that waits for mpv, in seconds of pictures. A delay never gets shorter by itself, as
/// mpv plays the audio at its own rate, and pictures dropped from among that audio are a loss with
/// no end. So past this all that waits goes, and the stream time goes on with no hole: mpv would
/// wait out a hole and stay late.
const JUMP_S: f64 = 0.25;
/// Timecodes kept for the pictures that mpv has not shown yet.
const TIMECODES: usize = 128;
/// Audio that is this far behind its picture starts again at the picture.
const AUDIO_SLIP_S: f64 = 0.1;

/// The mpv options that a source needs on top of those of a camera.
pub fn options() -> Vec<(String, String)> {
    [
        // mpv's own Matroska demuxer: no probe of the stream.
        ("demuxer", "mkv"),
        // The low-latency profile reads 4 KiB at a time, and one picture is 8 MB.
        ("stream-buffer-size", "4MiB"),
        // What mpv reads ahead is delay.
        ("demuxer-readahead-secs", "0"),
        ("demuxer-max-bytes", "64MiB"),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .to_vec()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Signal {
    #[default]
    Connecting,
    Running,
    NoSignal,
}

/// When a helper that says nothing counts as hung. Its status comes each second while pictures
/// run. Without a signal it has nothing to say, so AnyPlay asks it for the source list.
#[derive(Clone, Copy, Debug)]
pub struct HelperLimits {
    pub ask: Duration,
    /// Longer than the first list, which takes about 1.5 s.
    pub hung: Duration,
    /// Between the end of a helper and the start of the next one.
    pub pause: Duration,
    pub steady: Duration,
}

impl Default for HelperLimits {
    fn default() -> Self {
        Self {
            ask: Duration::from_secs(3),
            hung: Duration::from_secs(8),
            pause: Duration::from_secs(1),
            steady: STEADY,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub signal: Signal,
    /// What the source sends, from the first picture on.
    pub format: Option<Format>,
    /// The source changed its size, rate or audio: this input gives no more, open a new one.
    pub changed: bool,
    /// Why nothing more comes, in plain words.
    pub error: Option<String>,
    /// Helpers started for this input. More than one after a crash or a hang.
    pub helpers: u32,
    /// Pictures and audio samples (for each channel) from the helper.
    pub pictures: u64,
    pub samples: u64,
    /// Pictures from the source that did not reach mpv, because AnyPlay or mpv was behind.
    pub skipped: u64,
    /// Audio samples (for each channel) that mpv did not get for the same reason. Those that
    /// went with a picture that AnyPlay never read are not in it: their number is not known.
    pub skipped_samples: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The stream header. It is never dropped: without it mpv plays nothing.
    Header,
    Picture,
    Audio {
        samples: u32,
    },
}

struct Chunk {
    kind: Kind,
    /// The start and the end in the stream, in seconds.
    at: f64,
    end: f64,
    head: Vec<u8>,
    body: Vec<u8>,
}

#[derive(Default)]
struct Queue {
    chunks: VecDeque<Chunk>,
    /// Bytes of the front chunk that mpv has.
    taken: usize,
    /// The time of the last picture that mpv took, or of the first one that waited for it.
    picture_taken: Option<f64>,
    /// The end of what mpv took, picture or audio.
    end_taken: f64,
    status: Status,
    /// Presentation time and time of day of the newest pictures.
    timecodes: VecDeque<(f64, f64)>,
    cancelled: bool,
}

impl Queue {
    fn push(&mut self, chunk: Chunk) {
        if chunk.kind == Kind::Picture {
            self.picture_taken.get_or_insert(chunk.at);
        }
        self.chunks.push_back(chunk);
    }

    /// Before a picture at `at`: when mpv is too far behind, all that waits goes, but the header
    /// and the chunk that mpv is in the middle of. Gives the time at which the stream then goes on.
    fn jump(&mut self, at: f64) -> Option<f64> {
        let taken = self.picture_taken?;
        let first = usize::from(self.taken > 0);
        let waits = self
            .chunks
            .iter()
            .skip(first)
            .any(|c| c.kind == Kind::Picture);
        if !waits || at - taken <= JUMP_S {
            return None;
        }
        self.drop_waiting();
        let reading = self.chunks.front().filter(|_| first > 0);
        let end = self.end_taken.max(reading.map_or(0.0, |c| c.end));
        self.timecodes.retain(|(t, _)| *t < end);
        self.picture_taken = Some(end);
        Some(end)
    }

    fn drop_waiting(&mut self) {
        let mut reading = self.taken > 0;
        let status = &mut self.status;
        self.chunks.retain(|c| {
            if std::mem::take(&mut reading) || c.kind == Kind::Header {
                return true;
            }
            match c.kind {
                Kind::Audio { samples } => status.skipped_samples += u64::from(samples),
                _ => status.skipped += 1,
            }
            false
        });
    }
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cancelled(&self) -> bool {
        self.lock().cancelled
    }

    fn cancel(&self) {
        self.lock().cancelled = true;
        self.ready.notify_all();
    }
}

impl ByteSource for Shared {
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut q = self.lock();
        // Never the end by itself: a source that is away comes back into the same stream.
        while q.chunks.is_empty() && !q.cancelled {
            q = self.ready.wait(q).unwrap_or_else(|e| e.into_inner());
        }
        if q.cancelled {
            return Ok(0);
        }
        let taken = q.taken;
        let Some(chunk) = q.chunks.front() else {
            return Ok(0);
        };
        let (kind, at, end) = (chunk.kind, chunk.at, chunk.end);
        let total = chunk.head.len() + chunk.body.len();
        let rest = if taken < chunk.head.len() {
            &chunk.head[taken..]
        } else {
            &chunk.body[taken - chunk.head.len()..]
        };
        let n = buf.len().min(rest.len());
        buf[..n].copy_from_slice(&rest[..n]);
        q.taken += n;
        if kind == Kind::Picture {
            q.picture_taken = Some(at);
        }
        q.end_taken = q.end_taken.max(end);
        if q.taken == total {
            q.chunks.pop_front();
            q.taken = 0;
        }
        Ok(n)
    }

    fn cancel(&self) {
        Shared::cancel(self);
    }
}

/// An open NDI source. Dropping it ends the helper and waits for it, so drop it off the UI
/// thread after `stop`.
pub struct NdiInput {
    registration: Registration,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl NdiInput {
    /// Starts the helper at `program` and asks it for `source`, with its audio when `audio`.
    /// Returns at once.
    pub fn start(program: &Path, source: &str, audio: bool) -> NdiInput {
        Self::start_with(program, source, audio, HelperLimits::default())
    }

    pub fn start_with(program: &Path, source: &str, audio: bool, limits: HelperLimits) -> NdiInput {
        let shared = Arc::new(Shared::default());
        let registration = Registration::new(PROTOCOL, shared.clone());
        let (s, program, source) = (shared.clone(), program.to_path_buf(), source.to_owned());
        let thread = std::thread::Builder::new()
            .name("anyplay-ndi".into())
            .spawn(move || {
                if let Err(reason) = receive(&s, &program, &source, audio, limits) {
                    s.lock().status.error = Some(reason);
                }
            })
            .ok();
        if thread.is_none() {
            shared.lock().status.error = Some("The NDI input did not start.".into());
        }
        NdiInput {
            registration,
            shared,
            thread,
        }
    }

    /// Lets `core` open the URL of this input. Call before the load.
    pub fn prepare(core: &Core) -> Result<(), Error> {
        stream_cb::install(core, PROTOCOL)
    }

    pub fn url(&self) -> String {
        self.registration.url()
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status.clone()
    }

    /// The source's time of day, in seconds, of the picture at `pts` of the stream.
    pub fn timecode_at(&self, pts: f64) -> Option<f64> {
        let q = self.shared.lock();
        // Half a millisecond: mpv rounds the times that it gives back.
        q.timecodes
            .iter()
            .rev()
            .find(|(at, _)| *at <= pts + 0.0005)
            .map(|(_, tod)| *tod)
    }

    /// Ends mpv's read and the helper, and does not wait.
    pub fn stop(&self) {
        self.shared.cancel();
    }
}

impl Drop for NdiInput {
    fn drop(&mut self) {
        self.stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Why one helper stopped before the input did.
enum Stop {
    /// No other helper would do better.
    Final(String),
    /// It ended or hangs. A new one can go on with the source.
    Helper(String),
}

/// The thread of one input. A helper that crashes or hangs is replaced, and the stream goes on.
fn receive(
    shared: &Arc<Shared>,
    program: &Path,
    source: &str,
    audio_wanted: bool,
    limits: HelperLimits,
) -> Result<(), String> {
    let mut mux = None;
    let mut stops = 0;
    loop {
        let mut quiet = Quiet::new();
        let stop = run_helper(
            shared,
            program,
            source,
            audio_wanted,
            limits,
            &mut mux,
            &mut quiet,
        );
        if shared.cancelled() {
            return Ok(());
        }
        let reason = match stop {
            Ok(()) => return Ok(()),
            Err(Stop::Final(reason)) => return Err(reason),
            Err(Stop::Helper(reason)) => reason,
        };
        shared.lock().status.signal = Signal::NoSignal;
        if quiet.worked() >= limits.steady {
            stops = 0;
        }
        stops += 1;
        if stops == STOPS {
            return Err(reason);
        }
        let next = Instant::now() + limits.pause;
        while Instant::now() < next {
            if shared.cancelled() {
                return Ok(());
            }
            std::thread::sleep(TICK);
        }
    }
}

/// How long the source and the helper have been quiet. The steps are short ones added up, so a
/// computer that slept or a thread that waited does not count as a helper that hangs.
struct Quiet {
    start: Instant,
    heard_at: Instant,
    at: Instant,
    helper: Duration,
    picture: Duration,
    asked: bool,
}

impl Quiet {
    fn new() -> Quiet {
        let now = Instant::now();
        Quiet {
            start: now,
            heard_at: now,
            at: now,
            helper: Duration::ZERO,
            picture: Duration::ZERO,
            asked: false,
        }
    }

    fn step(&mut self) {
        let step = self.at.elapsed().min(5 * TICK);
        self.at = Instant::now();
        self.helper += step;
        self.picture += step;
    }

    fn worked(&self) -> Duration {
        self.heard_at - self.start
    }

    fn heard(&mut self) {
        self.heard_at = Instant::now();
        self.helper = Duration::ZERO;
        self.asked = false;
    }
}

/// One helper, from its start to its end. `Ok` when the input is over: closed or changed.
fn run_helper(
    shared: &Arc<Shared>,
    program: &Path,
    source: &str,
    audio_wanted: bool,
    limits: HelperLimits,
    mux: &mut Option<Mux>,
    quiet: &mut Quiet,
) -> Result<(), Stop> {
    let gone = |e| Stop::Helper(format!("The NDI plugin stopped: {e}"));
    let first = {
        let mut q = shared.lock();
        q.status.helpers += 1;
        q.status.helpers == 1
    };
    let cancel = shared.clone();
    let mut helper = Helper::start_until(program, &[], HELLO_WAIT, move || cancel.cancelled())
        .map_err(|e| {
            let reason = format!("The NDI plugin did not start: {e}");
            // One that ran before can start again. One that never did says why at once.
            if first {
                Stop::Final(reason)
            } else {
                Stop::Helper(reason)
            }
        })?;
    if !helper.runtime() {
        return Err(Stop::Final("The NDI runtime is not installed.".into()));
    }
    helper
        .request_open(source, Bandwidth::Highest)
        .map_err(gone)?;
    let mut ring: Option<Ring> = None;
    let mut area_error: Option<(Instant, String)> = None;
    *quiet = Quiet::new();
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    while !shared.cancelled() {
        let message = helper.next_message(TICK).map_err(gone)?;
        quiet.step();
        let mut area = None;
        match message {
            Some(
                Message::Opened { shm, format }
                | Message::Format {
                    format,
                    shm: Some(shm),
                },
            ) => {
                quiet.heard();
                match mux {
                    Some(m) if !m.fits(&format) => {
                        shared.lock().status.changed = true;
                        return Ok(());
                    }
                    Some(m) => m.number = None,
                    None => *mux = Some(Mux::new(format, audio_wanted)),
                }
                shared.lock().status.format = Some(format);
                area = Some(shm);
            }
            Some(Message::Format { format, shm: None }) => {
                quiet.heard();
                if !mux.as_ref().is_some_and(|m| m.fits(&format)) {
                    shared.lock().status.changed = true;
                    return Ok(());
                }
            }
            // `running` alone is not a picture on its way to mpv, so only a slot says so.
            Some(Message::Status { state, .. }) => {
                quiet.heard();
                if state == State::NoSignal {
                    shared.lock().status.signal = Signal::NoSignal;
                }
            }
            Some(Message::Error { reason, .. }) => return Err(Stop::Final(reason)),
            // The command loop answers. While pictures should run, that is not enough.
            Some(Message::Sources { .. }) if helper.state() == State::Running => {}
            Some(_) => quiet.heard(),
            None => {}
        }
        if let Some(shm) = area {
            match Ring::open(&shm) {
                Ok(r) => (ring, area_error) = (Some(r), None),
                Err(e) => {
                    ring = None;
                    area_error = Some((Instant::now(), format!("No NDI pictures: {e}")));
                }
            }
        }
        if let Some((since, reason)) = &area_error
            && since.elapsed() >= AREA_WAIT
        {
            return Err(Stop::Final(reason.clone()));
        }
        if let (Some(ring), Some(mux)) = (ring.as_mut(), mux.as_mut()) {
            while let Some(slot) = ring.read(&mut picture, &mut audio) {
                if mux.put(shared, slot, &mut picture, &audio) {
                    quiet.heard();
                    quiet.picture = Duration::ZERO;
                }
            }
        }
        {
            let mut q = shared.lock();
            let wait = match q.status.signal {
                Signal::Connecting => OPEN_WAIT,
                Signal::Running => PICTURE_WAIT,
                Signal::NoSignal => Duration::MAX,
            };
            if quiet.picture >= wait {
                q.status.signal = Signal::NoSignal;
            }
        }
        if quiet.helper >= limits.hung {
            return Err(Stop::Helper("The NDI plugin does not answer.".into()));
        }
        if quiet.helper >= limits.ask && !quiet.asked {
            quiet.asked = true;
            helper.send(&Message::ListSources).map_err(gone)?;
        }
    }
    Ok(())
}

/// Writes the slots as Matroska, one cluster for each picture and one for its audio.
struct Mux {
    format: Format,
    audio_wanted: bool,
    header_sent: bool,
    /// The slot number of the last picture, `None` in a new area.
    number: Option<u64>,
    /// Pictures since the first, with those that were skipped.
    count: u64,
    /// The time of the next audio sample, in seconds.
    audio_at: f64,
}

impl Mux {
    fn new(format: Format, audio_wanted: bool) -> Mux {
        Mux {
            format,
            audio_wanted,
            header_sent: false,
            number: None,
            count: 0,
            audio_at: 0.0,
        }
    }

    /// True when the stream that runs can carry `f`.
    fn fits(&self, f: &Format) -> bool {
        let shape = |f: &Format| {
            (
                (f.width, f.height, f.fps_num, f.fps_den),
                (f.progressive, f.audio_channels, f.sample_rate),
            )
        };
        shape(&self.format) == shape(f)
    }

    fn has_audio(&self) -> bool {
        self.audio_wanted && self.format.audio_channels > 0 && self.format.sample_rate > 0
    }

    /// False for a slot that does not hold a picture of this format.
    fn put(&mut self, shared: &Shared, slot: Slot, picture: &mut Vec<u8>, audio: &[u8]) -> bool {
        let f = self.format;
        let bytes = f.width as usize * f.height as usize * 4;
        if picture.len() != bytes || f.fps_num == 0 || f.fps_den == 0 {
            return false;
        }
        // The helper numbers the pictures of an area from 0, so a hole is what it wrote over.
        let step = match self.number {
            Some(last) => slot.number.saturating_sub(last).max(1),
            None => slot.number + 1,
        };
        let lost = step - 1;
        // The first picture is the start of the stream, whatever came before it.
        let passed = if self.header_sent { step } else { 0 };
        self.count += passed;
        self.number = Some(slot.number);
        let frame = f64::from(f.fps_den) / f64::from(f.fps_num);
        let mut pts = self.count as f64 * frame;
        // The sound of the lost slots is gone too. Without this the rest plays early for good.
        self.audio_at += passed.saturating_sub(1) as f64 * frame;
        let mut q = shared.lock();
        if let Some(end) = q.jump(pts) {
            self.count = (end / frame - 0.01).ceil() as u64;
            pts = self.count as f64 * frame;
            self.audio_at = pts;
        }
        q.status.signal = Signal::Running;
        q.status.pictures += 1;
        q.status.skipped += lost;
        q.status.samples += u64::from(slot.samples);
        if !self.header_sent {
            self.header_sent = true;
            q.chunks.push_back(Chunk {
                head: header(&f, slot.flags & FLAG_ALPHA != 0, self.has_audio()),
                body: Vec::new(),
                kind: Kind::Header,
                at: pts,
                end: pts,
            });
        }
        if slot.timecode >= 0 && slot.timecode != NO_TIMECODE {
            if q.timecodes.len() == TIMECODES {
                q.timecodes.pop_front();
            }
            let day = 86_400 * 10_000_000;
            q.timecodes
                .push_back((pts, (slot.timecode % day) as f64 / 1e7));
        }
        if self.has_audio() && !audio.is_empty() {
            // The samples run on by their count; after a break they start at their picture.
            if slot.flags & FLAG_GAP != 0 || pts - self.audio_at > AUDIO_SLIP_S {
                self.audio_at = self.audio_at.max(pts);
            }
            let end = self.audio_at + f64::from(slot.samples) / f64::from(f.sample_rate);
            q.push(Chunk {
                head: cluster(2, self.audio_at, audio.len()),
                body: audio.to_vec(),
                kind: Kind::Audio {
                    samples: slot.samples,
                },
                at: self.audio_at,
                end,
            });
            self.audio_at = end;
        }
        q.push(Chunk {
            head: cluster(1, pts, bytes),
            body: std::mem::take(picture),
            kind: Kind::Picture,
            at: pts,
            end: pts + frame,
        });
        drop(q);
        shared.ready.notify_all();
        true
    }
}

/// An EBML element with its size in 8 bytes.
fn element(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = id_bytes(id);
    out.extend_from_slice(&size_bytes(body.len() as u64));
    out.extend_from_slice(body);
    out
}

fn id_bytes(id: u32) -> Vec<u8> {
    id.to_be_bytes()
        .into_iter()
        .skip_while(|b| *b == 0)
        .collect()
}

fn size_bytes(n: u64) -> [u8; 8] {
    (n | 1 << 56).to_be_bytes()
}

fn uint(id: u32, v: u64) -> Vec<u8> {
    element(id, &v.to_be_bytes())
}

/// The EBML header, a segment with no end, and the tracks.
fn header(f: &Format, alpha: bool, audio: bool) -> Vec<u8> {
    let ebml = element(
        0x1A45_DFA3,
        &[
            uint(0x4286, 1),
            uint(0x42F7, 1),
            uint(0x42F2, 4),
            uint(0x42F3, 8),
            element(0x4282, b"matroska"),
            uint(0x4287, 4),
            uint(0x4285, 2),
        ]
        .concat(),
    );
    // Block times in microseconds.
    let info = element(0x1549_A966, &uint(0x2A_D7B1, 1000));
    // FFmpeg's name for the pixel format. mpv takes these two only as uncompressed video.
    let pixels: &[u8] = if alpha { b"BGRA" } else { b"BGR\0" };
    let frame_ns = 1_000_000_000 * u64::from(f.fps_den) / u64::from(f.fps_num.max(1));
    let video = element(
        0xAE,
        &[
            uint(0xD7, 1),
            uint(0x73C5, 1),
            uint(0x83, 1),
            uint(0x9C, 0),
            element(0x86, b"V_UNCOMPRESSED"),
            uint(0x23_E383, frame_ns),
            element(
                0xE0,
                &[
                    uint(0xB0, u64::from(f.width)),
                    uint(0xBA, u64::from(f.height)),
                    element(0x2E_B524, pixels),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    let mut tracks = video;
    if audio {
        tracks.extend(element(
            0xAE,
            &[
                uint(0xD7, 2),
                uint(0x73C5, 2),
                uint(0x83, 2),
                uint(0x9C, 0),
                element(0x86, b"A_PCM/INT/LIT"),
                element(
                    0xE1,
                    &[
                        element(0xB5, &f64::from(f.sample_rate).to_be_bytes()),
                        uint(0x9F, u64::from(f.audio_channels)),
                        uint(0x6264, 32),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        ));
    }
    let mut out = ebml;
    out.extend(id_bytes(0x1853_8067));
    out.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    out.extend(info);
    out.extend(element(0x1654_AE6B, &tracks));
    out
}

/// The start of a cluster that holds one block of `len` bytes; the bytes follow it.
fn cluster(track: u8, seconds: f64, len: usize) -> Vec<u8> {
    let time = uint(0xE7, (seconds * 1e6).round() as u64);
    // Track number, time in the cluster (0) and the keyframe flag.
    let block_head = [0x80 | track, 0, 0, 0x80];
    let block_len = block_head.len() + len;
    let mut block = id_bytes(0xA3);
    block.extend_from_slice(&size_bytes(block_len as u64));
    let mut out = id_bytes(0x1F43_B675);
    out.extend_from_slice(&size_bytes((time.len() + block.len() + block_len) as u64));
    out.extend(time);
    out.extend(block);
    out.extend_from_slice(&block_head);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: u8, picture: bool) -> Chunk {
        Chunk {
            head: vec![tag],
            body: vec![tag; 3],
            kind: if picture {
                Kind::Picture
            } else {
                Kind::Audio { samples: 100 }
            },
            at: f64::from(tag),
            end: f64::from(tag),
        }
    }

    fn tags(q: &Queue) -> Vec<u8> {
        q.chunks.iter().map(|c| c.head[0]).collect()
    }

    /// 25 fps with one sample of audio for each millisecond.
    fn mux() -> Mux {
        Mux::new(
            Format {
                codec: anyplay_ndi_client::protocol::Codec::Full,
                width: 1,
                height: 1,
                fps_num: 25,
                fps_den: 1,
                progressive: true,
                audio_channels: 1,
                sample_rate: 1000,
                bandwidth: Bandwidth::Highest,
            },
            true,
        )
    }

    /// One picture and its 40 ms of audio.
    fn put(m: &mut Mux, shared: &Shared, number: u64) {
        let slot = Slot {
            number,
            samples: 40,
            ..Slot::default()
        };
        assert!(m.put(shared, slot, &mut vec![0; 4], &[0; 160]));
    }

    /// Reads one whole chunk, as mpv does. Gives its kind and its start.
    fn take(shared: &Shared) -> Option<(Kind, f64)> {
        let mut buf = [0u8; 4096];
        let chunk = shared.lock().chunks.front().map(|c| (c.kind, c.at))?;
        loop {
            shared.read(&mut buf).unwrap();
            if shared.lock().taken == 0 {
                return Some(chunk);
            }
        }
    }

    #[test]
    fn an_mpv_that_stopped_gets_the_newest_ndi_picture_and_the_loss_is_counted() {
        let (shared, mut m) = (Shared::default(), mux());
        // mpv takes nothing for 8 pictures: the last one is 0.28 s after the first.
        for i in 0..8 {
            put(&mut m, &shared, i);
        }
        let q = shared.lock();
        let kinds: Vec<Kind> = q.chunks.iter().map(|c| c.kind).collect();
        let sound = Kind::Audio { samples: 40 };
        assert_eq!(kinds, [Kind::Header, sound, Kind::Picture], "header stays");
        assert_eq!((q.status.skipped, q.status.skipped_samples), (7, 7 * 40));
        assert_eq!(q.chunks[2].at, 0.0, "no hole in the stream time");
    }

    /// mpv takes audio at its own rate and stays some blocks behind after a stop. The pictures
    /// among that audio must still reach it, for each delay that a stop can leave.
    #[test]
    fn a_steady_delay_of_the_audio_loses_no_ndi_picture() {
        for stop in 1..12 {
            let (shared, mut m) = (Shared::default(), mux());
            let (mut last, mut before) = (-1.0, 0);
            for i in 0..250 {
                put(&mut m, &shared, i);
                if i == 125 {
                    before = shared.lock().status.skipped;
                }
                if i <= stop {
                    continue;
                }
                loop {
                    match take(&shared) {
                        Some((Kind::Audio { .. }, _)) | None => break,
                        Some((Kind::Header, _)) => {}
                        Some((Kind::Picture, at)) => {
                            assert!(at > last, "{at} after {last}");
                            last = at;
                        }
                    }
                }
            }
            let skipped = shared.lock().status.skipped;
            assert_eq!(
                skipped, before,
                "a stop of {stop} pictures: a loss with no end"
            );
            assert!(skipped <= stop + 2, "a stop of {stop} pictures: {skipped}");
        }
    }

    #[test]
    fn the_sound_stays_with_the_picture_after_lost_ndi_slots() {
        let (shared, mut m) = (Shared::default(), mux());
        // Two slots of 40 ms are gone with their sound.
        for number in [0, 1, 4, 5] {
            put(&mut m, &shared, number);
            let mut times = Vec::new();
            while let Some((kind, at)) = take(&shared) {
                if kind != Kind::Header {
                    times.push(at);
                }
            }
            let want = number as f64 * 0.04;
            assert_eq!(times.len(), 2);
            assert!(times.iter().all(|t| (t - want).abs() < 1e-6), "{times:?}");
        }
    }

    #[test]
    fn the_ndi_chunk_that_mpv_reads_stays_whole() {
        let shared = Shared::default();
        shared.lock().push(chunk(1, true));
        let mut buf = [0u8; 2];
        assert_eq!(shared.read(&mut buf).unwrap(), 1, "the head alone");
        for i in 2..6 {
            shared.lock().push(chunk(i, true));
        }
        assert_eq!(tags(&shared.lock()), [1, 2, 3, 4, 5]);
        assert_eq!(shared.lock().jump(6.0), Some(1.0));
        assert_eq!(tags(&shared.lock()), [1], "also when all the rest goes");
        shared.lock().push(chunk(6, true));
        assert_eq!(shared.read(&mut buf).unwrap(), 2);
        assert_eq!(shared.read(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], 1);
        assert_eq!(tags(&shared.lock()), [6]);
        shared.cancel();
        assert_eq!(shared.read(&mut buf).unwrap(), 0, "a close ends the read");
    }

    #[test]
    fn ndi_pictures_that_the_helper_wrote_over_are_counted() {
        let (shared, mut m) = (Shared::default(), mux());
        let skipped = || shared.lock().status.skipped;
        // Two before the first one that AnyPlay read, then two, with an mpv that keeps up.
        for (number, want) in [(2, 2), (3, 2), (6, 4)] {
            put(&mut m, &shared, number);
            while take(&shared).is_some() {}
            assert_eq!(skipped(), want, "{number}");
        }
        // A new area counts from 0 again.
        m.number = None;
        put(&mut m, &shared, 0);
        assert_eq!(skipped(), 4);
        let slot = Slot::default();
        assert!(!m.put(&shared, slot, &mut vec![0; 3], &[]), "not a picture");
        assert_eq!(shared.lock().status.pictures, 4);
    }
}
