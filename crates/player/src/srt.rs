//! SRT receive through libsrt. FFmpeg's `libsrt` protocol gives no statistics and takes the
//! passphrase in the URL, where mpv would log it. So AnyPlay receives SRT itself, hands the
//! transport stream to mpv through a stream callback (`anyplay-srt://<id>`), and reads round trip,
//! loss and retransmits from libsrt. One `SrtReceiver` is one connection; a reconnect makes a
//! new one.
//!
//! Without libsrt at build time (`anyplay_srt` cfg unset) `SrtReceiver::start` returns an error.

use crate::stream_cb::{ByteSource, Registration};
use anyplay_stream::{SrtMode, StreamSpec};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const PROTOCOL: &str = "anyplay-srt";

/// True when this build links libsrt.
pub const SRT_LINKED: bool = cfg!(anyplay_srt);

/// A connected stream with no data for this long has lost its signal. SRT itself only gives up
/// after its peer idle timeout (5 s); this is the same, measured on data.
pub const SILENCE: Duration = Duration::from_secs(5);

/// mpv stalls the read while it is paused or slow; past this the oldest bytes go, as a live
/// source must not delay the picture.
#[cfg_attr(not(anyplay_srt), allow(dead_code))]
const BUFFER_LIMIT: usize = 64 << 20;

/// What libsrt reports for one connection. Counters are totals since the connection started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SrtStats {
    pub rtt_ms: Option<f64>,
    pub lost: u64,
    pub retransmitted: u64,
    pub bytes: u64,
    /// The sender's address, `host:port`.
    pub peer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SrtState {
    /// Calling, or listening with no sender yet.
    Connecting,
    Connected,
    /// The connection could not start or broke. The reason is libsrt's, never the passphrase.
    Ended(String),
}

struct Shared {
    buf: Mutex<VecDeque<u8>>,
    data: Condvar,
    stop: AtomicBool,
    state: Mutex<SrtState>,
    stats: Mutex<SrtStats>,
    received: AtomicU64,
}

impl Shared {
    fn end(&self, reason: String) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*s, SrtState::Ended(_)) {
            *s = SrtState::Ended(reason);
        }
        drop(s);
        self.data.notify_all();
    }

    fn ended(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
            || matches!(
                *self.state.lock().unwrap_or_else(|e| e.into_inner()),
                SrtState::Ended(_)
            )
    }
}

/// mpv's side of the connection.
struct Reader(Arc<Shared>);

impl ByteSource for Reader {
    fn read(&self, out: &mut [u8]) -> std::io::Result<usize> {
        let sh = &self.0;
        let mut buf = sh.buf.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if !buf.is_empty() {
                let n = out.len().min(buf.len());
                for (o, b) in out.iter_mut().zip(buf.drain(..n)) {
                    *o = b;
                }
                return Ok(n);
            }
            if sh.ended() {
                return Ok(0);
            }
            buf = sh
                .data
                .wait_timeout(buf, Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn cancel(&self) {
        self.0.stop.store(true, Ordering::SeqCst);
        self.0.data.notify_all();
    }
}

pub struct SrtReceiver {
    shared: Arc<Shared>,
    registration: Option<Registration>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for SrtReceiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SrtReceiver")
            .field("state", &self.state())
            .finish()
    }
}

impl SrtReceiver {
    /// Starts calling or listening on its own thread and returns at once.
    pub fn start(spec: &StreamSpec) -> Result<SrtReceiver, String> {
        if !SRT_LINKED {
            return Err("SRT is not available in this build".into());
        }
        let shared = Arc::new(Shared {
            buf: Mutex::new(VecDeque::new()),
            data: Condvar::new(),
            stop: AtomicBool::new(false),
            state: Mutex::new(SrtState::Connecting),
            stats: Mutex::new(SrtStats::default()),
            received: AtomicU64::new(0),
        });
        let registration = Registration::new(PROTOCOL, Arc::new(Reader(shared.clone())));
        let job = Job::new(spec);
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("anyplay-srt".into())
            .spawn(move || ffi::run(job, &sh))
            .map_err(|e| e.to_string())?;
        Ok(SrtReceiver {
            shared,
            registration: Some(registration),
            thread: Some(thread),
        })
    }

    /// The URL that mpv opens. Install the protocol on the core first (`stream_cb::install`).
    pub fn url(&self) -> String {
        self.registration
            .as_ref()
            .map(Registration::url)
            .unwrap_or_default()
    }

    pub fn state(&self) -> SrtState {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn stats(&self) -> SrtStats {
        let mut s = self
            .shared
            .stats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        s.bytes = self.shared.received.load(Ordering::Relaxed);
        s
    }

    /// Tells the connection to stop and ends mpv's read. Does not wait: `stop` or the drop does.
    pub fn signal_stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.data.notify_all();
        self.registration = None;
    }

    /// Stops the connection and waits for its thread: a receive timeout, or for a caller that
    /// still connects the name lookup and the 3 s connect timeout. Not for the window thread.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.signal_stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for SrtReceiver {
    fn drop(&mut self) {
        self.halt();
    }
}

/// What the thread needs, with no borrow of the spec.
#[cfg_attr(not(anyplay_srt), allow(dead_code))]
struct Job {
    mode: SrtMode,
    host: String,
    port: u16,
    latency_ms: i32,
    stream_id: Option<String>,
    passphrase: Option<anyplay_stream::Passphrase>,
}

#[cfg_attr(not(anyplay_srt), allow(dead_code))]
impl Job {
    fn new(spec: &StreamSpec) -> Job {
        Job {
            mode: spec.srt_mode,
            host: spec.host.clone(),
            port: spec.port,
            latency_ms: spec.srt_latency_ms as i32,
            stream_id: spec.srt_stream_id.clone(),
            passphrase: spec.srt_passphrase.clone(),
        }
    }

    /// Can block on the network, so only the receiver's thread calls it.
    fn lookup(&self) -> Result<Vec<SocketAddr>, String> {
        use std::net::ToSocketAddrs;
        let found: Vec<SocketAddr> = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|e| format!("cannot find {}: {e}", self.host))?
            .collect();
        if found.is_empty() {
            return Err(format!("cannot find {}", self.host));
        }
        Ok(found)
    }
}

/// For all addresses of a caller together: the rest of `CALLER_OPEN_TIMEOUT` is for the picture.
const CALL_TIME: Duration = Duration::from_secs(9);
/// For one address.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// The time for the next address, with `left` for it and the others, `addrs` in all.
#[cfg_attr(not(anyplay_srt), allow(dead_code))]
fn call_time(left: Duration, addrs: usize) -> Duration {
    (left / addrs.max(1) as u32).clamp(Duration::from_millis(100), CONNECT_TIMEOUT)
}

/// Calls the addresses in order until one answers. The error is the one of the last call.
#[cfg_attr(not(anyplay_srt), allow(dead_code))]
fn first_answer<T>(
    addrs: &[SocketAddr],
    stopped: impl Fn() -> bool,
    mut call: impl FnMut(&SocketAddr, Duration) -> Result<T, String>,
) -> Result<(T, SocketAddr), String> {
    let mut last = "no address".to_owned();
    let start = Instant::now();
    for (i, a) in addrs.iter().enumerate() {
        if stopped() {
            return Err("stopped".into());
        }
        let left = CALL_TIME.saturating_sub(start.elapsed());
        match call(a, call_time(left, addrs.len() - i)) {
            Ok(t) => return Ok((t, *a)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg_attr(not(anyplay_srt), allow(dead_code))]
fn push(sh: &Shared, data: &[u8]) {
    let mut buf = sh.buf.lock().unwrap_or_else(|e| e.into_inner());
    buf.extend(data);
    if buf.len() > BUFFER_LIMIT {
        let over = buf.len() - BUFFER_LIMIT;
        buf.drain(..over);
    }
    drop(buf);
    sh.received.fetch_add(data.len() as u64, Ordering::Relaxed);
    sh.data.notify_all();
}

#[cfg(not(anyplay_srt))]
mod ffi {
    use super::{Job, Shared};
    pub(super) fn run(_: Job, sh: &Shared) {
        sh.end("SRT is not available in this build".into());
    }
}

#[cfg(anyplay_srt)]
mod ffi {
    use super::{Job, Ordering, SILENCE, Shared, SrtMode, SrtState, first_answer, push};
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::net::{IpAddr, SocketAddr};
    use std::time::{Duration, Instant};

    type Socket = c_int;
    const INVALID: Socket = -1;
    const ERROR: c_int = -1;

    // SRT_SOCKOPT values from srt.h (1.5).
    const SRTO_RCVSYN: c_int = 2;
    const SRTO_RCVTIMEO: c_int = 14;
    const SRTO_PASSPHRASE: c_int = 26;
    const SRTO_CONNTIMEO: c_int = 36;
    const SRTO_RCVLATENCY: c_int = 43;
    const SRTO_STREAMID: c_int = 46;
    const SRTO_IPV6ONLY: c_int = 54;

    /// `SRT_EASYNCRCV`: a non-blocking accept has no caller yet.
    const EASYNCRCV: c_int = 6002;
    /// `SRT_ETIMEOUT`: no data before the receive timeout of a blocking socket.
    const ETIMEOUT: c_int = 6003;

    const RECV_TIMEOUT_MS: c_int = 200;
    /// The receiver of the last open can still hold the port: it stops on the release thread.
    const PORT_WAIT: Duration = Duration::from_secs(1);

    /// `SRT_TRACEBSTATS` up to `msRTT`, in srt.h order. libsrt writes the whole struct, which
    /// grows between versions, so it is read into a larger zeroed buffer.
    #[repr(C)]
    struct PerfHead {
        ms_time_stamp: i64,
        pkt_sent_total: i64,
        pkt_recv_total: i64,
        pkt_snd_loss_total: c_int,
        pkt_rcv_loss_total: c_int,
        pkt_retrans_total: c_int,
        pkt_sent_ack_total: c_int,
        pkt_recv_ack_total: c_int,
        pkt_sent_nak_total: c_int,
        pkt_recv_nak_total: c_int,
        us_snd_duration_total: i64,
        pkt_snd_drop_total: c_int,
        pkt_rcv_drop_total: c_int,
        pkt_rcv_undecrypt_total: c_int,
        byte_sent_total: u64,
        byte_recv_total: u64,
        byte_rcv_loss_total: u64,
        byte_retrans_total: u64,
        byte_snd_drop_total: u64,
        byte_rcv_drop_total: u64,
        byte_rcv_undecrypt_total: u64,
        pkt_sent: i64,
        pkt_recv: i64,
        pkt_snd_loss: c_int,
        pkt_rcv_loss: c_int,
        pkt_retrans: c_int,
        pkt_rcv_retrans: c_int,
        pkt_sent_ack: c_int,
        pkt_recv_ack: c_int,
        pkt_sent_nak: c_int,
        pkt_recv_nak: c_int,
        mbps_send_rate: f64,
        mbps_recv_rate: f64,
        us_snd_duration: i64,
        pkt_reorder_distance: c_int,
        pkt_rcv_avg_belated_time: f64,
        pkt_rcv_belated: i64,
        pkt_snd_drop: c_int,
        pkt_rcv_drop: c_int,
        pkt_rcv_undecrypt: c_int,
        byte_sent: u64,
        byte_recv: u64,
        byte_rcv_loss: u64,
        byte_retrans: u64,
        byte_snd_drop: u64,
        byte_rcv_drop: u64,
        byte_rcv_undecrypt: u64,
        us_pkt_snd_period: f64,
        pkt_flow_window: c_int,
        pkt_congestion_window: c_int,
        pkt_flight_size: c_int,
        ms_rtt: f64,
    }

    #[repr(C)]
    struct Perf {
        head: PerfHead,
        rest: [u8; 2048],
    }

    unsafe extern "C" {
        fn srt_startup() -> c_int;
        fn srt_setloglevel(level: c_int);
        fn srt_create_socket() -> Socket;
        fn srt_setsockflag(u: Socket, opt: c_int, val: *const c_void, len: c_int) -> c_int;
        fn srt_connect(u: Socket, name: *const c_void, len: c_int) -> c_int;
        fn srt_bind(u: Socket, name: *const c_void, len: c_int) -> c_int;
        fn srt_listen(u: Socket, backlog: c_int) -> c_int;
        fn srt_accept(u: Socket, addr: *mut c_void, len: *mut c_int) -> Socket;
        fn srt_recvmsg(u: Socket, buf: *mut c_char, len: c_int) -> c_int;
        fn srt_close(u: Socket) -> c_int;
        fn srt_bstats(u: Socket, perf: *mut c_void, clear: c_int) -> c_int;
        fn srt_getlasterror(errno_loc: *mut c_int) -> c_int;
        fn srt_getlasterror_str() -> *const c_char;
    }

    fn startup() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            srt_startup();
            // syslog LOG_CRIT: libsrt logs each empty non-blocking accept as an error.
            srt_setloglevel(2);
        });
    }

    fn last_error() -> (c_int, String) {
        unsafe {
            let code = srt_getlasterror(std::ptr::null_mut());
            let p = srt_getlasterror_str();
            let text = if p.is_null() {
                format!("SRT error {code}")
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            };
            (code, text)
        }
    }

    fn set_int(s: Socket, opt: c_int, v: c_int) -> bool {
        unsafe { srt_setsockflag(s, opt, (&v as *const c_int).cast(), 4) != ERROR }
    }

    fn set_bool(s: Socket, opt: c_int, v: bool) -> bool {
        // libsrt reads a bool option as an int-sized flag.
        set_int(s, opt, c_int::from(v))
    }

    fn set_str(s: Socket, opt: c_int, v: &str) -> bool {
        unsafe { srt_setsockflag(s, opt, v.as_ptr().cast(), v.len() as c_int) != ERROR }
    }

    #[cfg(target_os = "macos")]
    const AF_INET6: u16 = 30;
    #[cfg(windows)]
    const AF_INET6: u16 = 23;
    #[cfg(not(any(target_os = "macos", windows)))]
    const AF_INET6: u16 = 10;

    /// A `sockaddr_in` or `sockaddr_in6` in the platform's layout. macOS has a length byte
    /// before an 8-bit family; Linux and Windows a 16-bit family. AF_INET6 differs by OS.
    fn sockaddr(addr: &SocketAddr) -> Vec<u8> {
        let (family, mut out) = match addr {
            SocketAddr::V4(_) => (2u16, vec![0u8; 16]),
            SocketAddr::V6(_) => (AF_INET6, vec![0u8; 28]),
        };
        if cfg!(target_os = "macos") {
            out[0] = out.len() as u8;
            out[1] = family as u8;
        } else {
            out[..2].copy_from_slice(&family.to_ne_bytes());
        }
        out[2..4].copy_from_slice(&addr.port().to_be_bytes());
        match addr {
            SocketAddr::V4(a) => out[4..8].copy_from_slice(&a.ip().octets()),
            SocketAddr::V6(a) => {
                out[4..8].copy_from_slice(&a.flowinfo().to_be_bytes());
                out[8..24].copy_from_slice(&a.ip().octets());
                out[24..28].copy_from_slice(&a.scope_id().to_ne_bytes());
            }
        }
        out
    }

    fn peer(raw: &[u8]) -> Option<String> {
        let family = if cfg!(target_os = "macos") {
            u16::from(raw[1])
        } else {
            u16::from_ne_bytes([raw[0], raw[1]])
        };
        let port = u16::from_be_bytes([raw[2], raw[3]]);
        let ip = match family {
            2 => IpAddr::from(*raw[4..].first_chunk::<4>()?),
            AF_INET6 => IpAddr::from(*raw[8..].first_chunk::<16>()?),
            _ => return None,
        };
        // A listener on [::] gives an IPv4 sender as ::ffff:a.b.c.d.
        Some(SocketAddr::new(ip.to_canonical(), port).to_string())
    }

    fn configure(s: Socket, job: &Job) -> bool {
        let mut ok = set_int(s, SRTO_RCVLATENCY, job.latency_ms);
        if let Some(p) = &job.passphrase {
            ok &= set_str(s, SRTO_PASSPHRASE, p.expose());
        }
        if job.mode == SrtMode::Caller
            && let Some(id) = &job.stream_id
        {
            ok &= set_str(s, SRTO_STREAMID, id);
        }
        ok
    }

    /// The last error, after a close of the socket that has it.
    fn close_failed(s: Socket) -> String {
        let e = last_error().1;
        unsafe { srt_close(s) };
        e
    }

    fn socket(job: &Job) -> Result<Socket, String> {
        let s = unsafe { srt_create_socket() };
        if s == INVALID {
            return Err(last_error().1);
        }
        if !configure(s, job) {
            return Err(close_failed(s));
        }
        Ok(s)
    }

    /// A socket that failed to connect cannot call again, so each address has its own.
    fn connect(job: &Job, to: &SocketAddr, time: Duration) -> Result<Socket, String> {
        let s = socket(job)?;
        let addr = sockaddr(to);
        if !set_int(s, SRTO_CONNTIMEO, time.as_millis() as c_int)
            || unsafe { srt_connect(s, addr.as_ptr().cast(), addr.len() as c_int) } == ERROR
        {
            return Err(close_failed(s));
        }
        Ok(s)
    }

    pub(super) fn run(job: Job, sh: &Shared) {
        let found = match job.lookup() {
            Ok(a) => a,
            Err(e) => return sh.end(e),
        };
        if sh.stop.load(Ordering::SeqCst) {
            return sh.end("stopped".into());
        }
        startup();
        let conn = match job.mode {
            SrtMode::Caller => {
                let stopped = || sh.stop.load(Ordering::SeqCst);
                match first_answer(&found, stopped, |a, time| connect(&job, a, time)) {
                    Ok((s, target)) => {
                        *sh.stats.lock().unwrap_or_else(|e| e.into_inner()) = super::SrtStats {
                            peer: Some(target.to_string()),
                            ..Default::default()
                        };
                        s
                    }
                    Err(e) => return sh.end(e),
                }
            }
            SrtMode::Listener => {
                let s = match socket(&job) {
                    Ok(s) => s,
                    Err(e) => return sh.end(e),
                };
                match accept(s, &sockaddr(&found[0]), sh) {
                    Some(c) => c,
                    None => return,
                }
            }
        };
        set_int(conn, SRTO_RCVTIMEO, RECV_TIMEOUT_MS);
        *sh.state.lock().unwrap_or_else(|e| e.into_inner()) = SrtState::Connected;
        receive(conn, sh);
        unsafe { srt_close(conn) };
    }

    /// Waits for one sender with no deadline, until stopped. The listening socket closes once a
    /// sender is in, so a second sender cannot take over.
    fn accept(s: Socket, addr: &[u8], sh: &Shared) -> Option<Socket> {
        let fail = |sh: &Shared| {
            sh.end(close_failed(s));
            None
        };
        // libsrt refuses to bind [::] until this is set. Off: IPv4 senders connect too.
        set_int(s, SRTO_IPV6ONLY, 0);
        if unsafe { srt_bind(s, addr.as_ptr().cast(), addr.len() as c_int) } == ERROR {
            return fail(sh);
        }
        let until = Instant::now() + PORT_WAIT;
        while unsafe { srt_listen(s, 1) } == ERROR {
            if Instant::now() >= until || sh.stop.load(Ordering::SeqCst) {
                return fail(sh);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        set_bool(s, SRTO_RCVSYN, false);
        loop {
            if sh.stop.load(Ordering::SeqCst) {
                unsafe { srt_close(s) };
                sh.end("stopped".into());
                return None;
            }
            let mut raw = [0u8; 128];
            let mut len = raw.len() as c_int;
            let c = unsafe { srt_accept(s, raw.as_mut_ptr().cast(), &mut len) };
            if c != INVALID {
                unsafe { srt_close(s) };
                set_bool(c, SRTO_RCVSYN, true);
                *sh.stats.lock().unwrap_or_else(|e| e.into_inner()) = super::SrtStats {
                    peer: peer(&raw),
                    ..Default::default()
                };
                return Some(c);
            }
            if last_error().0 != EASYNCRCV {
                return fail(sh);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn receive(s: Socket, sh: &Shared) {
        // SRT live mode carries one UDP payload per message: 1316 bytes of TS by default.
        let mut buf = vec![0u8; 1500];
        let mut last_data = Instant::now();
        let mut last_stats = Instant::now();
        loop {
            if sh.stop.load(Ordering::SeqCst) {
                return sh.end("stopped".into());
            }
            let n = unsafe { srt_recvmsg(s, buf.as_mut_ptr().cast(), buf.len() as c_int) };
            if n > 0 {
                push(sh, &buf[..n as usize]);
                last_data = Instant::now();
            } else if n == ERROR {
                let (code, text) = last_error();
                if code != ETIMEOUT && code != EASYNCRCV {
                    return sh.end(text);
                }
            }
            if last_data.elapsed() >= SILENCE {
                return sh.end("no data".into());
            }
            if last_stats.elapsed() >= Duration::from_millis(500) {
                last_stats = std::time::Instant::now();
                read_stats(s, sh);
            }
        }
    }

    fn read_stats(s: Socket, sh: &Shared) {
        // SAFETY: an all-zero Perf is valid plain data, and libsrt writes at most its own size.
        let mut perf: Box<Perf> = Box::new(unsafe { std::mem::zeroed() });
        if unsafe { srt_bstats(s, (&mut *perf as *mut Perf).cast(), 0) } == ERROR {
            return;
        }
        let h = &perf.head;
        let mut st = sh.stats.lock().unwrap_or_else(|e| e.into_inner());
        st.rtt_ms = Some(h.ms_rtt);
        st.lost = h.pkt_rcv_loss_total.max(0) as u64;
        // Not cleared, so the interval field counts since the connection started.
        st.retransmitted = h.pkt_rcv_retrans.max(0) as u64;
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Long, as it exists only in a build with libsrt, and the fast group of CI has none.
        #[test]
        #[ignore = "long"]
        fn sockaddr_has_the_platform_layout() {
            let a: SocketAddr = "10.1.2.3:9000".parse().unwrap();
            let raw = sockaddr(&a);
            assert_eq!(raw.len(), 16);
            assert_eq!(&raw[2..8], &[0x23, 0x28, 10, 1, 2, 3]);
            assert_eq!(peer(&raw).as_deref(), Some("10.1.2.3:9000"));
            for (addr, shown) in [
                ("[2001:db8::5]:9000", "[2001:db8::5]:9000"),
                // An IPv4 sender at a listener on [::].
                ("[::ffff:10.1.2.3]:9000", "10.1.2.3:9000"),
            ] {
                let raw = sockaddr(&addr.parse().unwrap());
                assert_eq!(peer(&raw).as_deref(), Some(shown));
            }
            assert_eq!(std::mem::offset_of!(PerfHead, byte_sent_total), 80);
        }

        /// The offsets of `SRT_TRACEBSTATS` in srt.h 1.5. A wrong one shows another counter.
        #[test]
        #[ignore = "long"]
        fn statistics_have_the_layout_of_srt() {
            use std::mem::offset_of;
            assert_eq!(offset_of!(PerfHead, pkt_rcv_loss_total), 28);
            assert_eq!(offset_of!(PerfHead, pkt_sent), 136);
            assert_eq!(offset_of!(PerfHead, pkt_rcv_retrans), 164);
            assert_eq!(offset_of!(PerfHead, ms_rtt), 328);
            // srt_bstats writes 496 bytes.
            assert!(size_of::<Perf>() >= 496);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_drains_then_ends() {
        let sh = Arc::new(Shared {
            buf: Mutex::new(VecDeque::new()),
            data: Condvar::new(),
            stop: AtomicBool::new(false),
            state: Mutex::new(SrtState::Connected),
            stats: Mutex::new(SrtStats::default()),
            received: AtomicU64::new(0),
        });
        push(&sh, b"hello");
        sh.end("lost".into());
        let r = Reader(sh.clone());
        let mut out = [0u8; 3];
        assert_eq!(r.read(&mut out).unwrap(), 3);
        assert_eq!(r.read(&mut out).unwrap(), 2);
        // The bytes before the end still reach mpv; then the end.
        assert_eq!(r.read(&mut out).unwrap(), 0);
        assert_eq!(sh.received.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn each_address_gets_its_part_of_the_time() {
        for n in [1, 2, 3, 5, 12] {
            let mut left = CALL_TIME;
            for i in 0..n {
                let part = call_time(left, n - i);
                assert!(part <= CONNECT_TIMEOUT, "{part:?}");
                assert!(part >= Duration::from_millis(500), "{part:?} of {n}");
                left -= part;
            }
        }
        assert_eq!(call_time(CALL_TIME, 2), CONNECT_TIMEOUT);
        // libsrt reads 0 as its own default.
        assert!(call_time(Duration::ZERO, 1) > Duration::ZERO);
        const { assert!(CALL_TIME.as_secs() < crate::stream::CALLER_OPEN_TIMEOUT.as_secs()) };
    }

    #[test]
    fn a_caller_tries_each_address_until_one_answers() {
        let addrs = ["[::1]:9000", "10.0.0.1:9000", "10.0.0.2:9000"].map(|a| a.parse().unwrap());
        let mut called = Vec::new();
        let mut call = |up: &str, stop_after: usize| {
            called.clear();
            let n = std::cell::Cell::new(0);
            let r = first_answer(
                &addrs,
                || n.get() >= stop_after,
                |a, _| {
                    n.set(n.get() + 1);
                    called.push(a.to_string());
                    (a.to_string() == up)
                        .then_some(7)
                        .ok_or_else(|| format!("no answer from {a}"))
                },
            );
            (r, called.len())
        };
        assert_eq!(call("10.0.0.1:9000", 9), (Ok((7, addrs[1])), 2));
        assert_eq!(
            call("none", 9),
            (Err("no answer from 10.0.0.2:9000".into()), 3)
        );
        assert_eq!(call("none", 1), (Err("stopped".into()), 1));
    }

    #[test]
    fn start_without_libsrt_says_so() {
        if SRT_LINKED {
            return;
        }
        let spec = StreamSpec::parse("srt://127.0.0.1:9000").unwrap();
        assert!(
            SrtReceiver::start(&spec)
                .unwrap_err()
                .contains("not available")
        );
    }
}
