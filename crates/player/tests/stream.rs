//! Streams from a loopback sender. Each test starts its own sender (FFmpeg with a generated clip
//! of bounded length, or the RTSP relay of `stream_support`) and opens it headless.

mod common;
mod stream_support;

use anyplay_player::srt::{SrtReceiver, SrtState};
use anyplay_player::stream::{StreamEvent, StreamSession};
use anyplay_player::{AudioOut, Options, VideoOut};
use anyplay_stream::StreamSpec;
use common::*;
use std::time::{Duration, Instant};
use stream_support::*;

/// No space: FFmpeg reads its `srt://` query without percent-decoding.
const PASS: &str = "correcthorsebattery";

fn headless() -> Options {
    Options {
        video_out: VideoOut::Null,
        audio_out: AudioOut::Null,
        ..Options::default()
    }
}

fn open(url: &str) -> StreamSession {
    let spec = StreamSpec::parse(url).unwrap();
    StreamSession::open(&spec, Some(headless())).unwrap()
}

/// Waits for the first frame, then for the picture and the sound to move on for 1 s.
fn sees_frames_and_audio(s: &mut StreamSession, within: Duration) {
    let until = Instant::now() + within;
    while !s.is_open() {
        for e in s.poll() {
            if let StreamEvent::Ended { reason } = e {
                panic!("stream ended before the first frame: {reason}");
            }
        }
        assert!(Instant::now() < until, "no first frame in {within:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let core = s.core().unwrap();
    let wait = |name: &str, until: Instant| loop {
        if let Some(v) = core.property_f64(name) {
            return v;
        }
        assert!(Instant::now() < until, "{name} never came");
        std::thread::sleep(Duration::from_millis(20));
    };
    let w = core.property_i64("video-params/w");
    let until = Instant::now() + Duration::from_secs(10);
    let v0 = wait("time-pos", until);
    let a0 = wait("audio-pts", until);
    std::thread::sleep(Duration::from_millis(1200));
    for e in s.poll() {
        assert!(!matches!(e, StreamEvent::Ended { .. }), "{e:?}");
    }
    let core = s.core().unwrap();
    let v1 = core.property_f64("time-pos").unwrap();
    let a1 = core.property_f64("audio-pts").unwrap();
    assert!(v1 - v0 > 0.5, "picture stood still: {v0} to {v1}");
    assert!(a1 - a0 > 0.5, "sound stood still: {a0} to {a1}");
    assert_eq!(w.or(core.property_i64("video-params/w")), Some(320));
    assert!(core.property_i64("audio-params/channel-count").unwrap_or(0) >= 1);
}

#[test]
#[ignore = "long"]
fn srt_caller_opens_and_shows_frames_and_audio() {
    let _g = serial();
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

/// SPEC 4.1: the window asks for the rate on each frame, so it reads the last event.
#[test]
#[ignore = "long"]
fn stream_bit_rates_come_from_events() {
    let _g = serial();
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    anyplay_player::watch_for_display(s.core().unwrap());
    let until = Instant::now() + Duration::from_secs(15);
    let rate = |s: &StreamSession, name| s.core().and_then(|c| c.watched_f64(name));
    while rate(&s, "video-bitrate").is_none() || rate(&s, "audio-bitrate").is_none() {
        for e in s.poll() {
            assert!(!matches!(e, StreamEvent::Ended { .. }), "{e:?}");
        }
        assert!(Instant::now() < until, "no bit rate event");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(rate(&s, "video-bitrate") > Some(0.0));
    s.close();
}

#[test]
#[ignore = "long"]
fn srt_listener_opens_and_shows_frames_and_audio() {
    let _g = serial();
    let port = free_port();
    let mut s = open(&format!("srt://127.0.0.1:{port}?mode=listener"));
    // The listener waits with no deadline; the sender comes later.
    std::thread::sleep(Duration::from_millis(700));
    assert!(s.poll().is_empty());
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=caller"),
        ],
        20,
    );
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

#[test]
#[ignore = "long"]
fn srt_listener_on_the_ipv6_wildcard_takes_an_ipv4_sender() {
    let _g = serial();
    if std::net::UdpSocket::bind("[::]:0").is_err() {
        eprintln!("skipped: this computer has no IPv6");
        return;
    }
    let port = free_port();
    let mut s = open(&format!("srt://[::]:{port}"));
    std::thread::sleep(Duration::from_millis(700));
    assert!(s.poll().is_empty());
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=caller"),
        ],
        20,
    );
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

#[test]
#[ignore = "long"]
fn srt_with_passphrase_opens() {
    let _g = serial();
    let port = free_port();
    let enc = PASS;
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener&passphrase={enc}&pbkeylen=16"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}?passphrase={enc}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    // mpv never saw the passphrase.
    let core = s.core().unwrap();
    for line in core.log_tail() {
        assert!(!line.text.contains(PASS), "{}", line.text);
    }
    assert!(
        !core
            .property_string("path")
            .unwrap_or_default()
            .contains(PASS)
    );
    s.close();

    // A wrong passphrase does not open.
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener&passphrase={enc}"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!(
        "srt://127.0.0.1:{port}?passphrase=wrong%20passphrase%20here"
    ));
    let until = Instant::now() + Duration::from_secs(15);
    let reason = loop {
        if let Some(StreamEvent::Ended { reason }) = s.poll().into_iter().next() {
            break reason;
        }
        assert!(!s.is_open(), "opened with the wrong passphrase");
        assert!(
            Instant::now() < until,
            "a wrong passphrase must end the open"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(!reason.contains("wrong"), "{reason}");
}

#[test]
#[ignore = "long"]
fn srt_statistics_read_round_trip_and_loss() {
    let _g = serial();
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    std::thread::sleep(Duration::from_millis(1200));
    let st = s.srt_stats().unwrap();
    let rtt = st.rtt_ms.expect("a round trip after 2 s");
    assert!(rtt > 0.0 && rtt < 100.0, "loopback round trip {rtt} ms");
    // A busy runner can drop a datagram even on loopback, and SRT asks for it again; the
    // counters are read and stay small.
    assert!(st.lost < 10, "{} lost", st.lost);
    assert!(st.retransmitted < 10, "{} retransmitted", st.retransmitted);
    assert!(st.bytes > 50_000, "{} bytes", st.bytes);
    assert_eq!(
        st.peer.as_deref(),
        Some(format!("127.0.0.1:{port}").as_str())
    );
    s.close();
}

#[test]
#[ignore = "long"]
fn srt_counts_the_packets_a_bad_network_loses() {
    let _g = serial();
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        30,
    );
    std::thread::sleep(Duration::from_millis(500));
    let net = LossyRelay::start(port);
    let mut s = open(&format!("srt://127.0.0.1:{}", net.port));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    let until = Instant::now() + Duration::from_secs(10);
    let st = loop {
        let st = s.srt_stats().unwrap();
        if st.lost > 0 && st.retransmitted > 0 {
            break st;
        }
        assert!(
            Instant::now() < until,
            "{} packets dropped, but {st:?}",
            net.dropped()
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    // The packets lost, and not another counter: those received are 20 times as many.
    let dropped = net.dropped();
    assert!(st.lost <= 2 * dropped + 10, "{dropped} dropped, {st:?}");
    s.close();
}

fn rtsp(transport: &str) {
    let _g = serial();
    let server = RtspServer::start();
    let _tx = send(
        &[
            "-f",
            "rtp_mpegts",
            &format!("rtp://127.0.0.1:{}", server.rtp_port),
        ],
        20,
    );
    let mut s = open(&format!("{}?rtsp_transport={transport}", server.url()));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

#[test]
#[ignore = "long"]
fn rtsp_tcp_opens_and_shows_frames_and_audio() {
    rtsp("tcp");
}

#[test]
#[ignore = "long"]
fn rtsp_udp_opens_and_shows_frames_and_audio() {
    rtsp("udp");
}

#[test]
#[ignore = "long"]
fn rtmp_pull_opens_and_shows_frames_and_audio() {
    let _g = serial();
    let port = free_port();
    // FFmpeg as a one-client RTMP server that plays to whoever connects.
    let _tx = send(
        &[
            "-f",
            "flv",
            "-listen",
            "1",
            &format!("rtmp://127.0.0.1:{port}/live/test"),
        ],
        20,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("rtmp://127.0.0.1:{port}/live/test"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

#[test]
#[ignore = "long"]
fn rtmp_listen_opens_and_shows_frames_and_audio() {
    let _g = serial();
    let port = free_port();
    let mut s = open(&format!("rtmp://127.0.0.1:{port}/live?listen=1"));
    std::thread::sleep(Duration::from_millis(700));
    assert!(s.poll().is_empty(), "a listener waits");
    let _tx = send(
        &["-f", "flv", &format!("rtmp://127.0.0.1:{port}/live/test")],
        20,
    );
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
}

/// The stream ends after 5 s with no data. The rest is slack for a loaded runner.
fn ends(s: &mut StreamSession) {
    let until = Instant::now() + Duration::from_secs(12);
    loop {
        if s.poll()
            .iter()
            .any(|e| matches!(e, StreamEvent::Ended { .. }))
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "a stopped sender must end the stream"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "long"]
fn rtmp_stream_ends_when_the_publisher_stops() {
    let _g = serial();
    let port = free_port();
    let mut s = open(&format!("rtmp://127.0.0.1:{port}/live?listen=1"));
    std::thread::sleep(Duration::from_millis(700));
    let tx = send(
        &["-f", "flv", &format!("rtmp://127.0.0.1:{port}/live/test")],
        30,
    );
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    tx.stop();
    ends(&mut s);
    s.close();
}

#[test]
#[ignore = "long"]
fn stream_ends_when_the_sender_stops() {
    let _g = serial();
    let port = free_port();
    let tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        30,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    tx.stop();
    ends(&mut s);
    s.close();
}

/// SPEC 5.8: a sender that goes silent but keeps its connection has lost its signal after 5 s.
#[cfg(unix)]
fn silence_ends_the_stream(s: &mut StreamSession, tx: &Sender) {
    tx.pause();
    let from = Instant::now();
    while !s
        .poll()
        .iter()
        .any(|e| matches!(e, StreamEvent::Ended { .. }))
    {
        assert!(
            from.elapsed() < Duration::from_secs(9),
            "a silent sender must end the stream"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let after = from.elapsed();
    assert!(after > Duration::from_secs(4), "ended after {after:?}");
}

#[cfg(unix)]
#[test]
#[ignore = "long"]
fn rtmp_pull_ends_when_the_sender_goes_silent() {
    let _g = serial();
    let port = free_port();
    let tx = send(
        &[
            "-f",
            "flv",
            "-listen",
            "1",
            &format!("rtmp://127.0.0.1:{port}/live/test"),
        ],
        40,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("rtmp://127.0.0.1:{port}/live/test"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    silence_ends_the_stream(&mut s, &tx);
    s.close();
}

/// The limit on silence must not end the wait for a publisher, which has no deadline.
#[cfg(unix)]
#[test]
#[ignore = "long"]
fn rtmp_listen_waits_past_the_limit_then_ends_on_silence() {
    let _g = serial();
    let port = free_port();
    let mut s = open(&format!("rtmp://127.0.0.1:{port}/live?listen=1"));
    std::thread::sleep(Duration::from_secs(12));
    let events = s.poll();
    assert!(events.is_empty(), "a listener waits: {events:?}");
    let tx = send(
        &["-f", "flv", &format!("rtmp://127.0.0.1:{port}/live/test")],
        40,
    );
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    silence_ends_the_stream(&mut s, &tx);
    s.close();
}

/// The RTSP connection stays open here: only the media stops.
#[cfg(unix)]
fn rtsp_silence(transport: &str) {
    let _g = serial();
    let server = RtspServer::start();
    let tx = send(
        &[
            "-f",
            "rtp_mpegts",
            &format!("rtp://127.0.0.1:{}", server.rtp_port),
        ],
        40,
    );
    let mut s = open(&format!("{}?rtsp_transport={transport}", server.url()));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    silence_ends_the_stream(&mut s, &tx);
    s.close();
}

#[cfg(unix)]
#[test]
#[ignore = "long"]
fn rtsp_tcp_ends_when_the_media_stops() {
    rtsp_silence("tcp");
}

#[cfg(unix)]
#[test]
#[ignore = "long"]
fn rtsp_udp_ends_when_the_media_stops() {
    rtsp_silence("udp");
}

/// The lookup is on the receiver's thread: `start` cannot fail on it or wait for it.
#[test]
#[ignore = "long"]
fn srt_name_lookup_failure_ends_the_receiver() {
    let _g = serial();
    let spec = StreamSpec::parse("srt://no-such-host.invalid:9000").unwrap();
    let r = SrtReceiver::start(&spec).unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    let reason = loop {
        if let SrtState::Ended(reason) = r.state() {
            break reason;
        }
        assert!(Instant::now() < until, "the lookup never ended");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(reason.contains("no-such-host.invalid"), "{reason}");
}

/// The old receiver of a listener stops on the release thread, so the port can still be in use
/// when the operator opens the same URL again.
#[test]
#[ignore = "long"]
fn srt_listener_takes_the_port_from_one_that_stops() {
    let _g = serial();
    let url = format!("srt://127.0.0.1:{}?mode=listener", free_port());
    let spec = StreamSpec::parse(&url).unwrap();
    let mut old = SrtReceiver::start(&spec).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..5 {
        old.signal_stop();
        let new = SrtReceiver::start(&spec).unwrap();
        old.stop();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(new.state(), SrtState::Connecting);
        old = new;
    }
}

/// SPEC 5.8: only 5 s with no data is a lost signal.
#[cfg(unix)]
#[test]
#[ignore = "long"]
fn srt_plays_on_after_a_short_pause_in_the_data() {
    let _g = serial();
    let port = free_port();
    let tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        30,
    );
    std::thread::sleep(Duration::from_millis(500));
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    tx.pause();
    std::thread::sleep(Duration::from_millis(1500));
    tx.resume();
    std::thread::sleep(Duration::from_millis(1000));
    let events = s.poll();
    assert!(events.is_empty(), "the pause ended the stream: {events:?}");
    sees_frames_and_audio(&mut s, Duration::from_secs(1));
    s.close();
}

#[test]
#[ignore = "long"]
fn stream_close_frees_everything() {
    let _g = serial();
    let port = free_port();
    let _tx = send(
        &[
            "-f",
            "mpegts",
            &format!("srt://127.0.0.1:{port}?mode=listener"),
        ],
        30,
    );
    std::thread::sleep(Duration::from_millis(500));
    // The senders of the second loop start before the count: on Windows it includes their handles.
    let senders: Vec<(u16, Sender)> = (0..3)
        .map(|_| {
            let port = free_port();
            let url = format!("srt://127.0.0.1:{port}?mode=listener");
            (port, send(&["-f", "mpegts", &url], 30))
        })
        .collect();
    // Warm up: the first core loads libraries and starts threads that stay.
    let mut s = open(&format!("srt://127.0.0.1:{port}"));
    sees_frames_and_audio(&mut s, Duration::from_secs(15));
    s.close();
    std::thread::sleep(Duration::from_millis(300));
    let (t0, h0) = (thread_count(), handle_count());
    for _ in 0..3 {
        // A listener that never gets a sender, closed while it waits.
        let s = open(&format!("srt://127.0.0.1:{}?mode=listener", free_port()));
        std::thread::sleep(Duration::from_millis(300));
        s.close();
    }
    // Senders that still send: only the close ends these connections.
    for (port, _) in &senders {
        let mut s = open(&format!("srt://127.0.0.1:{port}"));
        sees_frames_and_audio(&mut s, Duration::from_secs(15));
        s.close();
    }
    // libsrt's garbage collector frees a closed port's send and receive threads about a
    // second later, so wait for the counts to settle.
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let (t1, h1) = (thread_count(), handle_count());
        let threads_ok = matches!((t0, t1), (Some(a), Some(b)) if b <= a + 1) || t1.is_none();
        let handles_ok = matches!((h0, h1), (Some(a), Some(b)) if b <= a + 2) || h1.is_none();
        if threads_ok && handles_ok {
            break;
        }
        assert!(
            Instant::now() < until,
            "threads {t0:?} -> {t1:?}, handles {h0:?} -> {h1:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
