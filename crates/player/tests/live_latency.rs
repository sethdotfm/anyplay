//! Live latency: the time from the creation of a frame to the render context's frame.
//!
//! CI has no camera, so a thread stands in for one. It paces 720p frames at 30 fps, as a camera
//! does, and burns the time of each frame's creation into the picture as a barcode. A second
//! thread stands in for a paired audio input and paces 10 ms blocks of samples. Each goes through
//! a pipe (`fd://` on Unix, a named pipe on Windows), which mpv reads with blocking reads as it
//! reads a device. mpv's own raw demuxers
//! read them, because the pinned FFmpeg has no demuxer for raw streams. A software render context
//! reads the barcode back when mpv says a frame is due, as the window does.
//!
//! The window and the audio output start more slowly than the device: the device delivers while
//! mpv waits for the first draw. `START_HOLD` makes that gap the same on every machine.

mod common;

use anyplay_player::live::{LiveRequest, Wanted};
use anyplay_player::{AudioOut, Core, Event, Options, RenderContext, SwFormat};
use common::*;
use std::io::Write;
#[cfg(windows)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// SPEC 11: a camera picture is on the screen within this long.
const BUDGET_MS: f64 = 150.0;
const W: usize = 1280;
const H: usize = 720;
const FPS: u32 = 30;
const RATE: u32 = 48_000;
/// The sources stop after this long, so the test is bounded even if mpv stalls.
const SOURCE_SECS: u32 = 8;
/// How long after the open the first draw comes. The device delivers all the while.
const START_HOLD: Duration = Duration::from_millis(500);
/// Frames shown in this first part are left out: the open itself is not the steady delay.
const WARM: Duration = Duration::from_secs(1);
/// The audio check compares samples sent with samples played between these two times.
const AUDIO_FROM: Duration = Duration::from_secs(3);
const AUDIO_TO: Duration = Duration::from_secs(SOURCE_SECS as u64 - 2);
/// 32 bits of milliseconds, then the same 32 bits inverted, so a torn or scaled frame is refused.
const BITS: usize = 64;
const GRID: usize = 8;
/// The render target. Each barcode cell is 20 by 11 pixels here.
const RW: usize = 160;
const RH: usize = 90;

/// Luma plane of a frame whose barcode holds `ms`. Cells run left to right, top to bottom, most
/// significant bit first.
fn luma(ms: u32) -> Vec<u8> {
    let word = (u64::from(ms) << 32) | u64::from(!ms);
    let (cw, ch) = (W / GRID, H / GRID);
    let mut y = vec![0u8; W * H];
    for (row, line) in y.as_chunks_mut::<W>().0.iter_mut().enumerate() {
        for (col, px) in line.iter_mut().enumerate() {
            let cell = (row / ch) * GRID + col / cw;
            *px = if (word >> (BITS - 1 - cell)) & 1 == 1 {
                235
            } else {
                16
            };
        }
    }
    y
}

/// Reads the barcode from an `rgb0` render of `RW` by `RH`. `None` for a frame that does not check.
fn read_stamp(rgb0: &[u8]) -> Option<u32> {
    let (cw, ch) = (RW as f64 / GRID as f64, RH as f64 / GRID as f64);
    let word = (0..BITS).fold(0u64, |acc, cell| {
        let x = ((cell % GRID) as f64 * cw + cw / 2.0) as usize;
        let y = ((cell / GRID) as f64 * ch + ch / 2.0) as usize;
        (acc << 1) | u64::from(rgb0[(y * RW + x) * 4 + 1] > 128)
    });
    let (ms, inv) = ((word >> 32) as u32, word as u32);
    (ms == !inv).then_some(ms)
}

/// A pipe that mpv opens by its URL and this process writes, as a device delivers.
struct Pipe {
    url: String,
    #[cfg(unix)]
    writer: std::fs::File,
    #[cfg(windows)]
    handle: isize,
}

/// Ends a source that is blocked in its pipe once the test is done with it.
struct Release {
    #[cfg(windows)]
    path: PathBuf,
    /// The read end that mpv reads through `fd://`. It closes after mpv does.
    #[cfg(unix)]
    _reader: std::os::fd::OwnedFd,
}

#[cfg(unix)]
impl Pipe {
    /// An anonymous pipe, read by mpv as `fd://N`. A named FIFO does not work on macOS: mpv
    /// polls it before each read, and macOS never reports it readable.
    fn new(_tag: &str) -> (Pipe, Release) {
        use std::os::fd::{FromRawFd, OwnedFd};
        let mut fds = [0; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0, "pipe");
        let (reader, writer) =
            unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        (
            Pipe {
                url: format!("fd://{}", fds[0]),
                writer: writer.into(),
            },
            Release { _reader: reader },
        )
    }

    fn connect(self) -> Option<std::fs::File> {
        Some(self.writer)
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    pub const PIPE_ACCESS_OUTBOUND: u32 = 0x2;
    pub const GENERIC_READ: u32 = 0x8000_0000;
    pub const OPEN_EXISTING: u32 = 3;
    pub const ERROR_PIPE_CONNECTED: i32 = 535;
    pub const INVALID: isize = -1;
    unsafe extern "system" {
        pub fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_size: u32,
            in_size: u32,
            timeout_ms: u32,
            security: *mut c_void,
        ) -> isize;
        pub fn ConnectNamedPipe(pipe: isize, overlapped: *mut c_void) -> i32;
        pub fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            disposition: u32,
            flags: u32,
            template: isize,
        ) -> isize;
        pub fn CloseHandle(h: isize) -> i32;
    }
    pub fn wide(p: &std::path::Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }
}

#[cfg(windows)]
impl Pipe {
    fn new(tag: &str) -> (Pipe, Release) {
        let path = PathBuf::from(format!(
            r"\\.\pipe\anyplay-latency-{tag}-{}",
            std::process::id()
        ));
        // One instance, byte mode, blocking, with room for one frame. It must exist before mpv
        // opens the path.
        let handle = unsafe {
            win::CreateNamedPipeW(
                win::wide(&path).as_ptr(),
                win::PIPE_ACCESS_OUTBOUND,
                0,
                1,
                (W * H * 3 / 2) as u32,
                0,
                0,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(handle, win::INVALID, "CreateNamedPipeW");
        (
            Pipe {
                url: path.to_string_lossy().into_owned(),
                handle,
            },
            Release { path },
        )
    }

    /// Blocks until mpv opens the pipe.
    fn connect(self) -> Option<std::fs::File> {
        use std::os::windows::io::FromRawHandle;
        let ok = unsafe { win::ConnectNamedPipe(self.handle, std::ptr::null_mut()) } != 0;
        let already =
            std::io::Error::last_os_error().raw_os_error() == Some(win::ERROR_PIPE_CONNECTED);
        // The file owns the handle from here, and closes it.
        let f = unsafe { std::fs::File::from_raw_handle(self.handle as *mut _) };
        (ok || already).then_some(f)
    }
}

/// A source that mpv never opened still waits in `connect`: a client that connects and leaves
/// lets it go on to a write that fails.
#[cfg(windows)]
impl Drop for Release {
    fn drop(&mut self) {
        let h = unsafe {
            win::CreateFileW(
                win::wide(&self.path).as_ptr(),
                win::GENERIC_READ,
                0,
                std::ptr::null_mut(),
                win::OPEN_EXISTING,
                0,
                0,
            )
        };
        if h != win::INVALID {
            unsafe { win::CloseHandle(h) };
        }
    }
}

/// The stand-in camera. A write that blocks delays the frames after it, as a full device
/// queue does.
fn camera(pipe: Pipe, base: Instant, stop: Arc<AtomicBool>, written: Arc<AtomicU64>) {
    let Some(mut out) = pipe.connect() else {
        return;
    };
    let chroma = vec![128u8; W * H / 2];
    let period = Duration::from_secs(1) / FPS;
    let start = Instant::now();
    for n in 0..SOURCE_SECS * FPS {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if let Some(wait) = (start + period * n).checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let ms = base.elapsed().as_millis() as u32;
        if out.write_all(&luma(ms)).is_err() || out.write_all(&chroma).is_err() {
            return;
        }
        written.fetch_add(1, Ordering::Relaxed);
    }
}

/// The stand-in audio input: mono 16-bit silence in 10 ms blocks on the sample clock. `sent`
/// counts the blocks written.
fn microphone(pipe: Pipe, stop: Arc<AtomicBool>, sent: Arc<AtomicU64>) {
    let Some(mut out) = pipe.connect() else {
        return;
    };
    let block = vec![0u8; RATE as usize / 100 * 2];
    let period = Duration::from_millis(10);
    let start = Instant::now();
    for n in 0..SOURCE_SECS * 100 {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if let Some(wait) = (start + period * n).checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if out.write_all(&block).is_err() {
            return;
        }
        sent.fetch_add(1, Ordering::Relaxed);
    }
}

/// A device URL names its demuxer and its format. The stand-in names them here.
fn stand_in(o: &mut Options) {
    for (k, v) in [
        ("demuxer", "rawvideo".to_string()),
        ("demuxer-rawvideo-w", W.to_string()),
        ("demuxer-rawvideo-h", H.to_string()),
        ("demuxer-rawvideo-mp-format", "yuv420p".into()),
        ("demuxer-rawvideo-fps", FPS.to_string()),
        ("audio-demuxer", "rawaudio".into()),
        ("demuxer-rawaudio-rate", RATE.to_string()),
        ("demuxer-rawaudio-channels", "mono".into()),
        ("demuxer-rawaudio-format", "s16le".into()),
    ] {
        o.extra.push((k.into(), v));
    }
}

struct Measure {
    /// Creation to render, in ms, for each distinct frame after `WARM`.
    latencies: Vec<f64>,
    /// Distinct frames read in all.
    frames: usize,
    /// Seconds of audio sent and seconds played over the same stretch of the stream.
    audio: Option<(f64, f64)>,
    /// What went on when too few frames came through: the counts and mpv's log about the open.
    diag: String,
}

impl Measure {
    fn summary(&self, what: &str) -> (f64, String) {
        let mut l = self.latencies.clone();
        l.sort_by(f64::total_cmp);
        assert!(
            l.len() >= (SOURCE_SECS as usize - 3) * FPS as usize / 2,
            "{what}: only {} frames measured of {} read\n{}",
            l.len(),
            self.frames,
            self.diag
        );
        let at = |p: f64| l[((l.len() - 1) as f64 * p).round() as usize];
        let median = at(0.5);
        let line = format!(
            "live latency, {what}: median {median:.0} ms, p90 {:.0} ms, max {:.0} ms, {} frames",
            at(0.9),
            at(1.0),
            l.len()
        );
        (median, line)
    }
}

/// Opens the stand-in camera, with a paired audio input when `audio`, through the live options,
/// and renders every frame mpv says is due.
fn measure(audio: bool) -> Measure {
    let base = Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let (video, video_release) = Pipe::new("video");
    let video_url = video.url.clone();
    let s = stop.clone();
    let written = Arc::new(AtomicU64::new(0));
    let w = written.clone();
    let mut sources = vec![std::thread::spawn(move || camera(video, base, s, w))];
    let mut releases = vec![video_release];
    let sent = Arc::new(AtomicU64::new(0));
    let mut audio_url = None;
    if audio {
        let (mic, release) = Pipe::new("audio");
        releases.push(release);
        audio_url = Some(mic.url.clone());
        let (s, n) = (stop.clone(), sent.clone());
        sources.push(std::thread::spawn(move || microphone(mic, s, n)));
    }

    let request = LiveRequest {
        url: video_url,
        // What `mode_options` gives for a camera mode. mpv's raw demuxer does not read them.
        lavf_options: vec![
            ("framerate".into(), FPS.to_string()),
            ("video_size".into(), format!("{W}x{H}")),
        ],
        wanted: Wanted { video: true, audio },
    };
    // No sound device: CI runners have none.
    let mut options = Options {
        audio_out: AudioOut::Null,
        ..request.options()
    };
    stand_in(&mut options);
    let log_file = std::env::temp_dir().join(format!("anyplay-latency-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log_file);
    options
        .extra
        .push(("log-file".into(), log_file.to_string_lossy().into_owned()));

    // The app's order: the core, then the render context, then the load. The update callback
    // only signals, and the loop below renders, as the window's waker and paint do.
    let core = Core::create(&options).expect("core");
    let signal = Arc::new((Mutex::new(false), Condvar::new()));
    let s2 = signal.clone();
    let rc = RenderContext::new_sw(
        &core,
        Arc::new(move || {
            *s2.0.lock().unwrap() = true;
            s2.1.notify_one();
        }),
    )
    .unwrap();
    core.load_url(&request.url).expect("load");

    let mut buf = vec![0u8; RW * RH * 4];
    let mut latencies = Vec::new();
    let mut frames = 0;
    let mut last = None;
    let mut first_at: Option<Instant> = None;
    let mut failed = None;
    let (mut loaded, mut renders, mut unreadable) = (false, 0, 0);
    // (sent, played) in seconds, read at two times.
    let mut audio_marks: Vec<(f64, f64)> = Vec::new();
    let end = Instant::now() + Duration::from_secs(u64::from(SOURCE_SECS) + 5);
    while Instant::now() < end && failed.is_none() {
        {
            let (lock, cv) = &*signal;
            let mut woke = lock.lock().unwrap();
            if !*woke {
                woke = cv.wait_timeout(woke, Duration::from_millis(20)).unwrap().0;
            }
            *woke = false;
        }
        while let Some(ev) = core.next_event(Duration::ZERO) {
            match ev {
                // A device opens its audio with its video. The stand-in adds it as mpv opens.
                Event::FileLoaded => {
                    loaded = true;
                    if let Some(u) = &audio_url {
                        core.command(&["audio-add", u, "select"])
                            .expect("audio-add");
                    }
                }
                Event::LoadFailed { reason, .. } | Event::PlaybackFailed { reason, .. } => {
                    failed = Some(reason)
                }
                Event::EndFile(r) => failed = Some(format!("{r:?}")),
                _ => {}
            }
        }
        let mark_at = [AUDIO_FROM, AUDIO_TO].get(audio_marks.len());
        if audio && mark_at.is_some_and(|&t| base.elapsed() >= t) {
            let sent = sent.load(Ordering::Relaxed) as f64 / 100.0;
            audio_marks.push((sent, core.property_f64("audio-pts").unwrap_or(0.0)));
        }
        if base.elapsed() < START_HOLD || !rc.update() {
            continue;
        }
        rc.render_sw(&mut buf, RW, RH, RW * 4, SwFormat::Rgb0)
            .unwrap();
        renders += 1;
        let now = base.elapsed().as_secs_f64() * 1000.0;
        let Some(ms) = read_stamp(&buf) else {
            unreadable += 1;
            continue;
        };
        if last == Some(ms) {
            continue;
        }
        last = Some(ms);
        frames += 1;
        if first_at.get_or_insert_with(Instant::now).elapsed() >= WARM {
            latencies.push(now - f64::from(ms));
        }
    }
    stop.store(true, Ordering::Relaxed);
    drop(rc);
    if let Err(c) = core.destroy() {
        c.destroy_detached().join().unwrap();
    }
    drop(releases);
    for t in sources {
        t.join().unwrap();
    }
    // The source ends its stream: only an early end is a fault.
    if let Some(e) = failed
        && frames < 30
    {
        panic!("live source failed after {frames} frames: {e}");
    }
    let log = std::fs::read_to_string(&log_file).unwrap_or_default();
    let _ = std::fs::remove_file(&log_file);
    let open_lines: Vec<&str> = log
        .lines()
        .filter(|l| {
            ["[file]", "[stream", "[demux", "[cplayer]", "[vd]"]
                .iter()
                .any(|t| l.contains(t))
        })
        .collect();
    let diag = format!(
        "file loaded: {loaded}, frames written: {}, renders: {renders}, unreadable: {unreadable}\n\
         mpv log ({} lines), open and demux part:\n{}",
        written.load(Ordering::Relaxed),
        log.lines().count(),
        open_lines[open_lines.len().saturating_sub(60)..].join("\n")
    );
    Measure {
        latencies,
        frames,
        diag,
        audio: match audio_marks[..] {
            [(s0, p0), (s1, p1)] => Some((s1 - s0, p1 - p0)),
            _ => None,
        },
    }
}

fn report(line: &str) {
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

#[test]
fn barcode_round_trips() {
    for ms in [0, 1, 150, 86_400_000, u32::MAX] {
        // Nearest-neighbour downscale, as the render does.
        let y = luma(ms);
        let mut rgb0 = vec![0u8; RW * RH * 4];
        for row in 0..RH {
            for col in 0..RW {
                rgb0[(row * RW + col) * 4 + 1] = y[(row * H / RH) * W + col * W / RW];
            }
        }
        assert_eq!(read_stamp(&rgb0), Some(ms));
    }
    // A blank frame does not check.
    assert_eq!(read_stamp(&[0u8; RW * RH * 4]), None);
}

#[test]
#[ignore = "long"]
fn live_latency_under_budget() {
    let _g = serial();
    let mut over = Vec::new();
    for (audio, what) in [(false, "camera only"), (true, "camera with audio input")] {
        let m = measure(audio);
        let (median, line) = m.summary(what);
        report(&line);
        // Video no longer waits on audio, and audio still plays every sample, at the rate it
        // comes in: the meter tap sits in the audio chain, so it gets every sample too.
        if audio {
            let (sent, played) = m.audio.expect("no audio marks");
            assert!(
                sent > 2.5 && (played - sent).abs() < 0.1,
                "{what}: {played:.2} s of audio played while {sent:.2} s were sent"
            );
        }
        if median >= BUDGET_MS {
            over.push(line);
        }
    }
    assert!(over.is_empty(), "over {BUDGET_MS} ms: {over:#?}");
}
