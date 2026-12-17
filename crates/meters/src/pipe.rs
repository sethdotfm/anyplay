//! Receives the audio tap text from mpv on a loopback UDP socket (ADR 0004, spike 001).
//!
//! UDP replaces the FIFO and named pipe: `ametadata` block-buffers files, but a datagram goes out at
//! once. A slow reader loses datagrams and never stalls mpv. Datagrams are slices of one byte
//! stream, so the parser reassembles records across them.

use crate::graph::TapTarget;
use crate::parse::{LoudnessSource, ParseStats, TapFrame, TapParser};
use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

/// About 22 s of `astats` frames at 47 frames per second, 600 KB at most.
pub const DEFAULT_QUEUE_FRAMES: usize = 1024;

/// A fallback for a wake-up datagram that the socket did not deliver.
const POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReaderStats {
    /// Frames that the parser completed.
    pub frames: u64,
    /// Frames dropped from the front of a full queue.
    pub dropped: u64,
    /// Frames missing in the `frame` counter: datagrams that UDP lost.
    pub frames_lost: u64,
    /// Damaged lines and unknown keys.
    pub skipped: u64,
    pub datagrams: u64,
}

#[derive(Debug)]
struct Shared {
    queue: Mutex<VecDeque<TapFrame>>,
    capacity: usize,
    stop: AtomicBool,
    dropped: AtomicU64,
    datagrams: AtomicU64,
    parse: Mutex<ParseStats>,
}

/// Locks even after a panic in another thread: the data is plain counters and frames.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn push(&self, f: &TapFrame) {
        let mut q = lock(&self.queue);
        if q.len() >= self.capacity {
            q.pop_front();
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        q.push_back(*f);
    }
}

/// One bound socket and the thread that drains it.
#[derive(Debug)]
pub struct TapReader {
    port: u16,
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl TapReader {
    /// Binds a free port on 127.0.0.1 and starts the thread. It does not wait for a writer. The
    /// operating system picks the port, so two readers never share one. Bind first and build the
    /// graph with `target()` after.
    pub fn bind(source: Option<LoudnessSource>) -> io::Result<Self> {
        Self::bind_with_capacity(source, DEFAULT_QUEUE_FRAMES)
    }

    pub fn bind_with_capacity(source: Option<LoudnessSource>, capacity: usize) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_read_timeout(Some(POLL))?;
        let port = socket.local_addr()?.port();
        let shared = Arc::new(Shared {
            queue: Mutex::new(VecDeque::with_capacity(capacity.clamp(1, 256))),
            capacity: capacity.max(1),
            stop: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
            datagrams: AtomicU64::new(0),
            parse: Mutex::new(ParseStats::default()),
        });
        let parser = source.map_or_else(TapParser::new, TapParser::for_source);
        let t_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("anyplay-tap-reader".into())
            .spawn(move || run(socket, parser, &t_shared))?;
        Ok(TapReader {
            port,
            shared,
            handle: Some(handle),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The `file=` target for this reader's `ametadata` stage.
    pub fn target(&self) -> TapTarget {
        TapTarget::Udp(self.port)
    }

    /// Moves every queued frame into `out`, oldest first.
    pub fn drain(&self, out: &mut Vec<TapFrame>) {
        out.extend(lock(&self.shared.queue).drain(..));
    }

    pub fn queued(&self) -> usize {
        lock(&self.shared.queue).len()
    }

    pub fn stats(&self) -> ReaderStats {
        let p = *lock(&self.shared.parse);
        ReaderStats {
            frames: p.frames,
            dropped: self.shared.dropped.load(Ordering::Relaxed),
            frames_lost: p.frames_lost,
            skipped: p.skipped,
            datagrams: self.shared.datagrams.load(Ordering::Relaxed),
        }
    }

    /// Stops the thread, frees the socket and queues the frame that was still waiting for its
    /// successor. Frames stay available to `drain`. Safe to call twice.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // Wakes a blocked `recv` at once. Without it the thread ends within `POLL`.
        if let Ok(s) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = s.send_to(b"", SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)));
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for TapReader {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(socket: UdpSocket, mut parser: TapParser, shared: &Shared) {
    // The largest UDP payload, so that no datagram is cut.
    let mut buf = vec![0u8; 65536];
    while !shared.stop.load(Ordering::Acquire) {
        match socket.recv(&mut buf) {
            Ok(n) => {
                shared.datagrams.fetch_add(1, Ordering::Relaxed);
                parser.feed(&buf[..n], |f| shared.push(f));
                *lock(&shared.parse) = parser.stats();
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            // Windows reports an ICMP port-unreachable from an earlier send as a reset.
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    parser.finish(|f| shared.push(f));
    *lock(&shared.parse) = parser.stats();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const ASTATS: &str = include_str!("../tests/fixtures/tap_astats_16ch.txt");
    const R128: &str = include_str!("../tests/fixtures/tap_r128_16ch.txt");

    /// Tests that check a freed port by binding it again must not run beside a test that binds
    /// port 0: the system can hand that test the same port.
    fn ports() -> std::sync::MutexGuard<'static, ()> {
        static PORTS: Mutex<()> = Mutex::new(());
        PORTS.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Binds a port that a reader freed. Retries because a child that another test forks keeps a
    /// copy of every open socket until it execs, which is slow on macOS.
    fn rebind(port: u16) -> UdpSocket {
        let t = Instant::now();
        loop {
            match UdpSocket::bind((Ipv4Addr::LOCALHOST, port)) {
                Ok(s) => return s,
                Err(e) if t.elapsed() < Duration::from_secs(2) => {
                    assert_eq!(e.kind(), io::ErrorKind::AddrInUse, "{e}");
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("port {port} still in use after 2 s: {e}"),
            }
        }
    }

    fn expected(text: &str) -> Vec<TapFrame> {
        let mut p = TapParser::new();
        let mut v = vec![];
        p.feed(text.as_bytes(), |f| v.push(*f));
        p.finish(|f| v.push(*f));
        v
    }

    fn send_chunks(port: u16, data: &[u8], chunk: usize, skip: &[usize]) {
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for (i, c) in data.chunks(chunk).enumerate() {
            if !skip.contains(&i) {
                s.send_to(c, (Ipv4Addr::LOCALHOST, port)).unwrap();
            }
            // Keeps the loopback receive buffer from overflowing.
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(5), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn pipe_round_trip() {
        let _ports = ports();
        let mut r = TapReader::bind(None).unwrap();
        // 1000 bytes cut records in the middle of lines.
        send_chunks(r.port(), ASTATS.as_bytes(), 1000, &[]);
        let want = expected(ASTATS);
        wait_for("5 frames", || r.queued() >= want.len() - 1);
        r.stop();
        let mut got = vec![];
        r.drain(&mut got);
        assert_eq!(got, want);
        assert_eq!(r.stats().frames_lost, 0);
        assert_eq!(r.stats().skipped, 0);
    }

    #[test]
    fn pipe_round_trip_with_source_and_loudness() {
        let _ports = ports();
        let mut r = TapReader::bind(Some(LoudnessSource::Pair)).unwrap();
        send_chunks(r.port(), R128.as_bytes(), 1400, &[]);
        wait_for("frames", || r.queued() >= 7);
        r.stop();
        let mut got = vec![];
        r.drain(&mut got);
        assert_eq!(got.len(), 8);
        assert!(
            got.iter()
                .all(|f| f.source == Some(LoudnessSource::Pair) && f.loudness.is_some())
        );
    }

    #[test]
    fn pipe_reassembles_one_byte_datagrams() {
        let _ports = ports();
        let mut r = TapReader::bind(None).unwrap();
        let head = &ASTATS.as_bytes()[..1500];
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for b in head {
            s.send_to(std::slice::from_ref(b), (Ipv4Addr::LOCALHOST, r.port()))
                .unwrap();
            std::thread::sleep(Duration::from_micros(50));
        }
        wait_for("datagrams", || r.stats().datagrams >= head.len() as u64);
        r.stop();
        let mut got = vec![];
        r.drain(&mut got);
        let mut p = TapParser::new();
        let mut want = vec![];
        p.feed(head, |f| want.push(*f));
        p.finish(|f| want.push(*f));
        assert_eq!(got, want);
    }

    #[test]
    fn pipe_lost_datagrams_are_counted() {
        let _ports = ports();
        let mut r = TapReader::bind(None).unwrap();
        // Records are about 2.3 KB. Dropping chunk 3 damages one record and keeps the rest.
        let data = ASTATS.as_bytes();
        let n_chunks = data.len().div_ceil(1000);
        send_chunks(r.port(), data, 1000, &[3]);
        wait_for("datagrams", || r.stats().datagrams >= n_chunks as u64 - 1);
        r.stop();
        let mut got = vec![];
        r.drain(&mut got);
        let st = r.stats();
        assert!(got.len() >= 5, "{}", got.len());
        assert!(
            st.skipped > 0 || st.frames_lost > 0 || got.iter().any(|f| f.channels().len() < 16)
        );
        // Frames after the loss are whole.
        let last = got.last().unwrap();
        assert_eq!(last.channels().len(), 16);
        assert_eq!(
            last.channels()[0].peak_db,
            expected(ASTATS).last().unwrap().channels()[0].peak_db
        );

        // A whole record gone shows up in the frame counter.
        let mut r = TapReader::bind(None).unwrap();
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for n in [0u64, 1, 5, 6] {
            let rec = format!("frame:{n} pts:0 pts_time:{n}\nlavfi.astats.1.Peak_level=-3\n");
            s.send_to(rec.as_bytes(), (Ipv4Addr::LOCALHOST, r.port()))
                .unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        wait_for("datagrams", || r.stats().datagrams >= 4);
        r.stop();
        assert_eq!(r.stats().frames_lost, 3);
        assert_eq!(r.stats().frames, 4);
    }

    #[test]
    fn pipe_open_does_not_block() {
        let _ports = ports();
        let t = Instant::now();
        let r = TapReader::bind(None).unwrap();
        assert!(t.elapsed() < Duration::from_millis(100));
        assert_eq!(r.queued(), 0);
        assert_eq!(r.stats(), ReaderStats::default());
    }

    #[test]
    fn pipe_drop_without_writer() {
        let _ports = ports();
        let r = TapReader::bind(None).unwrap();
        let port = r.port();
        std::thread::sleep(Duration::from_millis(30));
        let t = Instant::now();
        drop(r);
        assert!(
            t.elapsed() < Duration::from_millis(100),
            "{:?}",
            t.elapsed()
        );
        // The socket is free again.
        rebind(port);
    }

    #[test]
    fn pipe_stop_ends_thread_and_frees_socket() {
        let _ports = ports();
        let mut r = TapReader::bind(None).unwrap();
        let port = r.port();
        send_chunks(port, ASTATS.as_bytes(), 1400, &[]);
        let t = Instant::now();
        r.stop();
        assert!(t.elapsed() < Duration::from_millis(100));
        rebind(port);
        // A second stop and a late send do nothing.
        r.stop();
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let _ = s.send_to(b"frame:1", (Ipv4Addr::LOCALHOST, port));
    }

    #[test]
    fn pipe_repeated_open_and_close_leaves_no_threads_or_sockets() {
        let _ports = ports();
        let mut ports = vec![];
        for _ in 0..100 {
            let r = TapReader::bind(None).unwrap();
            ports.push(r.port());
            send_chunks(r.port(), &ASTATS.as_bytes()[..500], 500, &[]);
        }
        for p in ports {
            rebind(p);
        }
    }

    #[test]
    fn pipe_never_stalls_writer() {
        let _ports = ports();
        let mut r = TapReader::bind_with_capacity(None, 16).unwrap();
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let send = |from: u64, to: u64| {
            for n in from..to {
                let rec = format!("frame:{n} pts:0 pts_time:{n}\nlavfi.astats.1.Peak_level=-3\n");
                s.send_to(rec.as_bytes(), (Ipv4Addr::LOCALHOST, r.port()))
                    .unwrap();
                if n % 50 == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        };
        // Nobody drains. The queue stays at 16 and the reader keeps up.
        send(0, 1000);
        wait_for("first batch", || r.stats().frames >= 900);
        assert_eq!(r.queued(), 16);
        assert!(r.stats().dropped >= 880, "{}", r.stats().dropped);
        let before = r.stats().frames;
        send(1000, 1500);
        wait_for("second batch", || r.stats().frames >= before + 400);
        assert_eq!(r.queued(), 16);
        // The queue holds the newest frames.
        let mut out = vec![];
        r.drain(&mut out);
        assert!(
            out.iter().all(|f| f.frame >= 900),
            "{:?}",
            out.first().map(|f| f.frame)
        );
        assert!(out.windows(2).all(|w| w[0].frame < w[1].frame));
        r.stop();
        let mut rest = vec![];
        r.drain(&mut rest);
        let st = r.stats();
        assert_eq!(st.frames, st.dropped + out.len() as u64 + rest.len() as u64);
    }

    #[test]
    fn pipe_memory_is_bounded_for_hostile_input() {
        let _ports = ports();
        let mut r = TapReader::bind_with_capacity(None, 8).unwrap();
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        // Megabytes with no newline: the parser must not keep them.
        let junk = vec![b'x'; 8_000];
        for _ in 0..400 {
            s.send_to(&junk, (Ipv4Addr::LOCALHOST, r.port())).unwrap();
            std::thread::sleep(Duration::from_micros(300));
        }
        s.send_to(
            b"\nframe:0 pts:0 pts_time:0\nlavfi.astats.1.Peak_level=-3\n",
            (Ipv4Addr::LOCALHOST, r.port()),
        )
        .unwrap();
        wait_for("recovers", || r.stats().datagrams >= 100);
        r.stop();
        assert!(r.queued() <= 8);
        assert!(r.stats().skipped >= 1);
    }

    #[test]
    fn pipe_unique_name() {
        let _ports = ports();
        let a = TapReader::bind(None).unwrap();
        let b = TapReader::bind(None).unwrap();
        assert_ne!(a.port(), b.port());
        assert_eq!(a.target(), TapTarget::Udp(a.port()));
        // A second process cannot take a bound port either.
        assert!(UdpSocket::bind((Ipv4Addr::LOCALHOST, a.port())).is_err());
    }
}
