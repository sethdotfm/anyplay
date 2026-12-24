//! Loopback senders for the stream tests: FFmpeg pushing a generated clip of bounded length,
//! and a small RTSP server that relays FFmpeg's RTP to one client (FFmpeg cannot serve RTSP).
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// The full FFmpeg for test media (`FFMPEG` or the one on PATH), never the pinned build.
/// The full reference build: on Windows CI the trimmed pinned ffmpeg comes first on PATH and
/// has no libx264.
pub fn ffmpeg() -> String {
    std::env::var("ANYPLAY_REF_FFMPEG")
        .or_else(|_| std::env::var("FFMPEG"))
        .unwrap_or_else(|_| "ffmpeg".into())
}

/// A port that was free a moment ago.
pub fn free_port() -> u16 {
    let t = TcpListener::bind("127.0.0.1:0").unwrap();
    let p = t.local_addr().unwrap().port();
    drop(t);
    // The same number must be free for UDP too (SRT, RTP).
    match UdpSocket::bind(("127.0.0.1", p)) {
        Ok(_) => p,
        Err(_) => free_port(),
    }
}

/// Kills the sender when the test ends, pass or fail.
pub struct Sender(pub Child);

impl Drop for Sender {
    fn drop(&mut self) {
        // On Windows CI the reference ffmpeg is a Chocolatey shim: killing it alone leaves
        // the real ffmpeg sending, so kill the whole tree.
        #[cfg(windows)]
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &self.0.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Sender {
    pub fn stop(self) {}

    /// Freezes the sender with its connection open, as a sender with no data does.
    #[cfg(unix)]
    pub fn pause(&self) {
        self.signal("-STOP");
    }

    #[cfg(unix)]
    pub fn resume(&self) {
        self.signal("-CONT");
    }

    #[cfg(unix)]
    fn signal(&self, signal: &str) {
        let ok = Command::new("kill")
            .args([signal, &self.0.id().to_string()])
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "kill {signal}");
    }
}

/// Test pattern and a 1 kHz tone, H.264 and AAC (every container here carries them), at real
/// time for `seconds`. The length bounds the output.
pub fn clip_args(seconds: u32) -> Vec<String> {
    let t = seconds.to_string();
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-re",
        "-f",
        "lavfi",
        "-i",
        &format!("testsrc2=size=320x240:rate=25:duration={t}"),
        "-f",
        "lavfi",
        "-i",
        &format!("sine=frequency=1000:sample_rate=48000:duration={t}"),
        "-t",
        &t,
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-tune",
        "zerolatency",
        "-g",
        "25",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn send(output: &[&str], seconds: u32) -> Sender {
    let mut args = clip_args(seconds);
    args.extend(output.iter().map(|s| s.to_string()));
    let child = Command::new(ffmpeg())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("ffmpeg on PATH (or FFMPEG) for the stream tests");
    Sender(child)
}

/// A bad network between a receiver and an SRT sender on `to`: it carries the datagrams of both
/// and drops one data packet of 20 on the way to the receiver.
pub struct LossyRelay {
    pub port: u16,
    dropped: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl LossyRelay {
    pub fn start(to: u16) -> LossyRelay {
        // One socket for each side, so the sender's datagrams are known by where they arrive.
        let near = UdpSocket::bind("127.0.0.1:0").unwrap();
        let far = UdpSocket::bind("127.0.0.1:0").unwrap();
        far.connect(("127.0.0.1", to)).unwrap();
        let port = near.local_addr().unwrap().port();
        for s in [&near, &far] {
            s.set_read_timeout(Some(Duration::from_millis(100)))
                .unwrap();
        }
        let dropped = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let receiver = Arc::new(Mutex::new(None));
        // A thread for each direction, so neither waits for the read timeout of the other.
        let up = {
            let (near, far) = (near.try_clone().unwrap(), far.try_clone().unwrap());
            let (receiver, stop) = (receiver.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 2048];
                while !stop.load(Ordering::SeqCst) {
                    let Ok((n, from)) = near.recv_from(&mut buf) else {
                        continue;
                    };
                    *receiver.lock().unwrap() = Some(from);
                    let _ = far.send(&buf[..n]);
                }
            })
        };
        let down = {
            let (dropped, stop) = (dropped.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let mut data = 0u32;
                while !stop.load(Ordering::SeqCst) {
                    let Ok(n) = far.recv(&mut buf) else { continue };
                    // The first bit of an SRT packet is 0 for data and 1 for control.
                    if buf[0] & 0x80 == 0 {
                        data += 1;
                        if data.is_multiple_of(20) {
                            dropped.fetch_add(1, Ordering::SeqCst);
                            continue;
                        }
                    }
                    if let Some(r) = *receiver.lock().unwrap() {
                        let _ = near.send_to(&buf[..n], r);
                    }
                }
            })
        };
        LossyRelay {
            port,
            dropped,
            stop,
            threads: vec![up, down],
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::SeqCst).into()
    }
}

impl Drop for LossyRelay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// One RTSP client at a time; the media is one track (MP2T or H.264) that FFmpeg sends as RTP to
/// `rtp_port`. Answers OPTIONS, DESCRIBE, SETUP (TCP interleaved or UDP), PLAY, TEARDOWN.
pub struct RtspServer {
    pub port: u16,
    pub rtp_port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

const SDP_TS: &str = "m=video 0 RTP/AVP 33\r\na=rtpmap:33 MP2T/90000\r\n";
const SDP_H264: &str =
    "m=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=fmtp:96 packetization-mode=1\r\n";

impl RtspServer {
    pub fn start() -> RtspServer {
        Self::start_with(SDP_TS)
    }

    /// The track is plain H.264, as from a camera: FFmpeg sends it with `-an -f rtp`.
    pub fn start_h264() -> RtspServer {
        Self::start_with(SDP_H264)
    }

    fn start_with(media: &'static str) -> RtspServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let rtp = UdpSocket::bind("127.0.0.1:0").unwrap();
        rtp.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let rtp_port = rtp.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let thread = std::thread::spawn(move || {
            while !st.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((c, _)) => {
                        c.set_nonblocking(false).unwrap();
                        serve(c, &rtp, port, media, &st);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        RtspServer {
            port,
            rtp_port,
            stop,
            thread: Some(thread),
        }
    }

    pub fn url(&self) -> String {
        format!("rtsp://127.0.0.1:{}/live", self.port)
    }
}

impl Drop for RtspServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

enum Out {
    Tcp,
    Udp(UdpSocket, u16),
}

fn serve(conn: TcpStream, rtp: &UdpSocket, port: u16, media: &str, stop: &AtomicBool) {
    conn.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let writer = Arc::new(Mutex::new(conn.try_clone().unwrap()));
    let mut reader = BufReader::new(conn);
    let mut out: Option<Out> = None;
    let playing = Arc::new(AtomicBool::new(false));
    let mut relay: Option<JoinHandle<()>> = None;
    let mut buf: Vec<u8> = Vec::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // Interleaved RTCP from the client: `$`, channel, 16-bit length, payload.
        let first = match reader.fill_buf() {
            Ok([]) => break,
            Ok(b) => b[0],
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        };
        if first == b'$' {
            let mut h = [0u8; 4];
            if reader.read_exact(&mut h).is_err() {
                break;
            }
            let mut skip = vec![0u8; u16::from_be_bytes([h[2], h[3]]) as usize];
            if reader.read_exact(&mut skip).is_err() {
                break;
            }
            continue;
        }
        buf.clear();
        // One request: lines up to an empty one.
        let mut lines = Vec::new();
        loop {
            let mut l = String::new();
            match reader.read_line(&mut l) {
                Ok(0) => return,
                Ok(_) => {}
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => return,
            }
            let l = l.trim_end().to_string();
            if l.is_empty() {
                break;
            }
            lines.push(l);
        }
        let method = lines[0].split(' ').next().unwrap_or("").to_string();
        let header = |name: &str| {
            lines
                .iter()
                .find(|l| {
                    l.to_ascii_lowercase()
                        .starts_with(&format!("{}:", name.to_ascii_lowercase()))
                })
                .map(|l| l.split_once(':').unwrap().1.trim().to_string())
        };
        let cseq = header("CSeq").unwrap_or_default();
        let mut reply = format!("RTSP/1.0 200 OK\r\nCSeq: {cseq}\r\n");
        let mut body = String::new();
        match method.as_str() {
            "OPTIONS" => {
                reply += "Public: OPTIONS, DESCRIBE, SETUP, PLAY, TEARDOWN, GET_PARAMETER\r\n"
            }
            "DESCRIBE" => {
                body = format!(
                    "v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=AnyPlay test\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\n{media}a=control:track0\r\n"
                );
                reply += &format!(
                    "Content-Base: rtsp://127.0.0.1:{port}/live/\r\nContent-Type: application/sdp\r\n"
                );
            }
            "SETUP" => {
                let t = header("Transport").unwrap_or_default();
                if t.contains("interleaved") || t.contains("TCP") {
                    out = Some(Out::Tcp);
                    reply += "Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n";
                } else {
                    let client = t
                        .split(';')
                        .find_map(|p| p.strip_prefix("client_port="))
                        .and_then(|p| p.split('-').next())
                        .and_then(|p| p.parse::<u16>().ok())
                        .unwrap_or(0);
                    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
                    let sp = s.local_addr().unwrap().port();
                    reply += &format!(
                        "Transport: RTP/AVP;unicast;client_port={client}-{};server_port={sp}-{}\r\n",
                        client + 1,
                        sp + 1
                    );
                    out = Some(Out::Udp(s, client));
                }
                reply += "Session: 12345678;timeout=60\r\n";
            }
            "PLAY" => {
                reply += "Session: 12345678\r\nRange: npt=0.000-\r\n";
                if relay.is_none() {
                    let rtp = rtp.try_clone().unwrap();
                    let w = writer.clone();
                    let target = out.take();
                    let p = playing.clone();
                    p.store(true, Ordering::SeqCst);
                    relay = Some(std::thread::spawn(move || {
                        let mut pkt = vec![0u8; 65536];
                        while p.load(Ordering::SeqCst) {
                            let Ok(n) = rtp.recv(&mut pkt) else { continue };
                            let ok = match &target {
                                Some(Out::Tcp) => {
                                    let mut f = vec![b'$', 0];
                                    f.extend_from_slice(&(n as u16).to_be_bytes());
                                    f.extend_from_slice(&pkt[..n]);
                                    w.lock().unwrap().write_all(&f).is_ok()
                                }
                                Some(Out::Udp(s, port)) => {
                                    s.send_to(&pkt[..n], ("127.0.0.1", *port)).is_ok()
                                }
                                None => false,
                            };
                            if !ok {
                                break;
                            }
                        }
                    }));
                }
            }
            "TEARDOWN" => {
                playing.store(false, Ordering::SeqCst);
            }
            _ => {}
        }
        if !body.is_empty() {
            reply += &format!("Content-Length: {}\r\n", body.len());
        }
        reply += "\r\n";
        reply += &body;
        if writer.lock().unwrap().write_all(reply.as_bytes()).is_err() {
            break;
        }
        if method == "TEARDOWN" {
            break;
        }
    }
    playing.store(false, Ordering::SeqCst);
    if let Some(r) = relay {
        let _ = r.join();
    }
}
