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
/// A source with no picture by then shows as no signal, whatever the helper says.
const OPEN_WAIT: Duration = Duration::from_secs(5);
/// The wait for a message. It bounds how late a close is seen.
const TICK: Duration = Duration::from_millis(20);
/// Pictures that wait for mpv. More is delay, so the oldest goes.
const PICTURES_WAITING: usize = 2;
/// Audio blocks that wait for mpv: about a second.
const AUDIO_WAITING: usize = 60;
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub signal: Signal,
    /// What the source sends, from the first picture on.
    pub format: Option<Format>,
    /// The source changed its size, rate or audio: this input gives no more, open a new one.
    pub changed: bool,
    /// Why nothing more comes, in plain words.
    pub error: Option<String>,
    /// Pictures and audio samples (for each channel) from the helper.
    pub pictures: u64,
    pub samples: u64,
    /// Pictures that did not reach mpv: it was behind.
    pub skipped: u64,
}

struct Chunk {
    head: Vec<u8>,
    body: Vec<u8>,
    picture: bool,
}

#[derive(Default)]
struct Queue {
    chunks: VecDeque<Chunk>,
    /// Bytes of the front chunk that mpv has.
    taken: usize,
    status: Status,
    /// Presentation time and time of day of the newest pictures.
    timecodes: VecDeque<(f64, f64)>,
    cancelled: bool,
}

impl Queue {
    /// Adds a chunk and drops the oldest of its kind past the limit. The chunk that mpv is in
    /// the middle of stays whole.
    fn push(&mut self, chunk: Chunk) {
        let (picture, limit) = if chunk.picture {
            (true, PICTURES_WAITING)
        } else {
            (false, AUDIO_WAITING)
        };
        let first = usize::from(self.taken > 0);
        let waiting = self
            .chunks
            .iter()
            .skip(first)
            .filter(|c| c.picture == picture)
            .count();
        if waiting >= limit
            && let Some(i) = self
                .chunks
                .iter()
                .enumerate()
                .skip(first)
                .find(|(_, c)| c.picture == picture)
                .map(|(i, _)| i)
        {
            self.chunks.remove(i);
            self.status.skipped += u64::from(picture);
        }
        self.chunks.push_back(chunk);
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
        let total = chunk.head.len() + chunk.body.len();
        let rest = if taken < chunk.head.len() {
            &chunk.head[taken..]
        } else {
            &chunk.body[taken - chunk.head.len()..]
        };
        let n = buf.len().min(rest.len());
        buf[..n].copy_from_slice(&rest[..n]);
        q.taken += n;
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
        let shared = Arc::new(Shared::default());
        let registration = Registration::new(PROTOCOL, shared.clone());
        let (s, program, source) = (shared.clone(), program.to_path_buf(), source.to_owned());
        let thread = std::thread::Builder::new()
            .name("anyplay-ndi".into())
            .spawn(move || {
                if let Err(reason) = receive(&s, &program, &source, audio) {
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

/// The thread of one input. The helper goes with it.
fn receive(
    shared: &Shared,
    program: &Path,
    source: &str,
    audio_wanted: bool,
) -> Result<(), String> {
    let mut helper = Helper::start(program, &[], HELLO_WAIT)
        .map_err(|e| format!("The NDI plugin did not start: {e}"))?;
    if !helper.runtime() {
        return Err("The NDI runtime is not installed.".into());
    }
    let gone = |e| format!("The NDI plugin stopped: {e}");
    helper
        .request_open(source, Bandwidth::Highest)
        .map_err(gone)?;
    let asked = Instant::now();
    let mut ring: Option<Ring> = None;
    let mut mux = None;
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    while !shared.cancelled() {
        let message = helper.next_message(TICK).map_err(gone)?;
        match message {
            Some(Message::Opened { shm, format }) => {
                ring = Some(Ring::open(&shm).map_err(|e| format!("No NDI pictures: {e}"))?);
                mux = Some(Mux::new(format, audio_wanted));
                let mut q = shared.lock();
                q.status.format = Some(format);
                q.status.signal = Signal::Running;
            }
            Some(Message::Format { format, .. }) => {
                let same = mux.as_ref().is_some_and(|m: &Mux| m.fits(&format));
                if !same {
                    shared.lock().status.changed = true;
                    return Ok(());
                }
            }
            Some(Message::Status { state, .. }) => {
                let mut q = shared.lock();
                q.status.signal = match state {
                    State::NoSignal => Signal::NoSignal,
                    State::Running if q.status.format.is_some() => Signal::Running,
                    _ => q.status.signal,
                };
            }
            Some(Message::Error { reason, .. }) => return Err(reason),
            _ => {}
        }
        if let Some(shm) = helper.take_shm() {
            // A name that is gone means a newer one is on its way.
            ring = Ring::open(&shm).ok();
            if let Some(m) = mux.as_mut() {
                m.number = None;
            }
        }
        if ring.is_none() && asked.elapsed() >= OPEN_WAIT {
            let mut q = shared.lock();
            if q.status.format.is_none() {
                q.status.signal = Signal::NoSignal;
            }
        }
        let (Some(ring), Some(mux)) = (ring.as_mut(), mux.as_mut()) else {
            continue;
        };
        while let Some(slot) = ring.read(&mut picture, &mut audio) {
            mux.put(shared, slot, &mut picture, &audio);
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

    fn put(&mut self, shared: &Shared, slot: Slot, picture: &mut Vec<u8>, audio: &[u8]) {
        let f = self.format;
        let bytes = f.width as usize * f.height as usize * 4;
        if picture.len() != bytes || f.fps_num == 0 || f.fps_den == 0 {
            return;
        }
        self.count += match self.number {
            Some(last) => slot.number.saturating_sub(last).max(1),
            None => u64::from(self.header_sent),
        };
        self.number = Some(slot.number);
        let pts = self.count as f64 * f64::from(f.fps_den) / f64::from(f.fps_num);
        let mut q = shared.lock();
        q.status.signal = Signal::Running;
        q.status.pictures += 1;
        q.status.samples += u64::from(slot.samples);
        if !self.header_sent {
            self.header_sent = true;
            q.chunks.push_back(Chunk {
                head: header(&f, slot.flags & FLAG_ALPHA != 0, self.has_audio()),
                body: Vec::new(),
                // Not dropped: no picture or audio limit counts it, as it goes first.
                picture: false,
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
            q.push(Chunk {
                head: cluster(2, self.audio_at, audio.len()),
                body: audio.to_vec(),
                picture: false,
            });
            self.audio_at += f64::from(slot.samples) / f64::from(f.sample_rate);
        }
        q.push(Chunk {
            head: cluster(1, pts, bytes),
            body: std::mem::take(picture),
            picture: true,
        });
        drop(q);
        shared.ready.notify_all();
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
            picture,
        }
    }

    fn tags(q: &Queue) -> Vec<u8> {
        q.chunks.iter().map(|c| c.head[0]).collect()
    }

    #[test]
    fn a_slow_mpv_loses_old_ndi_pictures_and_no_audio() {
        let mut q = Queue::default();
        for i in 0..5 {
            q.push(chunk(i, false));
            q.push(chunk(10 + i, true));
        }
        assert_eq!(tags(&q), [0, 1, 2, 3, 13, 4, 14]);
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
        assert_eq!(tags(&shared.lock()), [1, 4, 5]);
        assert_eq!(shared.read(&mut buf).unwrap(), 2);
        assert_eq!(shared.read(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], 1);
        assert_eq!(tags(&shared.lock()), [4, 5]);
        shared.cancel();
        assert_eq!(shared.read(&mut buf).unwrap(), 0, "a close ends the read");
    }
}
