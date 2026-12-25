//! Network streams in mpv (SPEC 5.8). A stream is a live source: no timeline, the low-latency
//! profile of `LiveRequest`, and a picture on its own clock. Each protocol adds its options:
//! RTSP its transport and socket timeout (and `Silence`), RTMP its read timeout and the listen flag, SRT the
//! stream callback of the receiver in `srt`. The URL that mpv sees never holds the SRT passphrase.

use crate::core::{Core, Error, ObserveFormat};
use crate::events::{EndReason, Event};
use crate::live::{LiveRequest, Wanted};
use crate::options::Options;
use crate::srt::{self, SrtReceiver, SrtStats};
use crate::stream_cb;
use anyplay_stream::{Protocol, RtspTransport, StreamSpec};
use std::time::{Duration, Instant};

/// A caller that has no picture by then has failed. RTSP and RTMP need a round trip or two and
/// a keyframe; an SRT caller first waits for its own 3 s connect timeout.
pub const CALLER_OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// A listener waits for its sender with no deadline (the operator closes to stop). The watch
/// in `app` takes a `Duration`, so this stands for "none".
pub const LISTENER_OPEN_TIMEOUT: Duration = Duration::from_secs(365 * 24 * 3600);

/// Socket read timeout for RTSP and RTMP, so a dead sender ends the stream and the
/// reconnect starts. Matches `srt::SILENCE`.
pub const NETWORK_TIMEOUT_S: u32 = 5;

/// More than a picture can be behind.
const READAHEAD_S: u32 = 3600;

pub fn open_timeout(spec: &StreamSpec) -> Duration {
    if spec.is_listener() {
        LISTENER_OPEN_TIMEOUT
    } else {
        CALLER_OPEN_TIMEOUT
    }
}

/// Finds an open RTSP stream with no more data. The socket timeout alone does not end it: FFmpeg
/// hides the first one, and mpv reads again 10 times after the next, which takes a minute. The
/// play time stands still when no data comes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Silence {
    last: Option<(f64, Instant)>,
}

impl Silence {
    /// At its timeout FFmpeg gives out the last picture that it held. So once the time stood
    /// still for a second, one small step is no new data.
    const STEP_S: f64 = 0.2;

    /// Call it often with mpv's `time-pos`. True once it stood still for `NETWORK_TIMEOUT_S`.
    /// The time before the first picture does not count.
    pub fn update(&mut self, time_pos: Option<f64>, now: Instant) -> bool {
        let Some((t, since)) = self.last else {
            self.last = time_pos.map(|p| (p, now));
            return false;
        };
        let still = now.saturating_duration_since(since);
        let step = if still > Duration::from_secs(1) {
            Self::STEP_S
        } else {
            f64::MIN_POSITIVE
        };
        if let Some(p) = time_pos
            && (p - t).abs() >= step
        {
            self.last = Some((p, now));
            return false;
        }
        still >= Duration::from_secs(NETWORK_TIMEOUT_S.into())
    }
}

/// What mpv opens for one stream: the live request (URL, lavf options, low-latency profile) and
/// the protocol's own mpv options. For SRT, `url` is the receiver's `anyplay-srt://` URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamRequest {
    pub live: LiveRequest,
    pub extra: Vec<(String, String)>,
    pub protocol: Protocol,
    pub listener: bool,
}

impl StreamRequest {
    /// `srt_url` is the receiver's URL; it is required for SRT and ignored otherwise.
    pub fn new(spec: &StreamSpec, srt_url: Option<&str>) -> StreamRequest {
        let mut lavf: Vec<(String, String)> = Vec::new();
        let mut extra: Vec<(String, String)> = Vec::new();
        let url = match spec.protocol {
            Protocol::Srt => {
                // SRT carries MPEG-TS; naming it skips the probe and its delay.
                extra.push(("demuxer-lavf-format".into(), "mpegts".into()));
                srt_url.unwrap_or_default().to_owned()
            }
            Protocol::Rtsp => {
                let t = match spec.rtsp_transport {
                    RtspTransport::Tcp => "tcp",
                    RtspTransport::Udp => "udp",
                };
                lavf.push(("rtsp_transport".into(), t.into()));
                // Microseconds. Without it a stopped sender over UDP never ends the stream.
                lavf.push((
                    "timeout".into(),
                    (NETWORK_TIMEOUT_S * 1_000_000).to_string(),
                ));
                spec.player_url()
            }
            Protocol::Rtmp | Protocol::Rtmps => {
                // Microseconds with no data. mpv ignores `network-timeout` for RTMP.
                let mut lavf = format!("rw_timeout={}", NETWORK_TIMEOUT_S * 1_000_000);
                if spec.listen {
                    // rtmpproto: wait for one publisher, with no deadline (-1). `rw_timeout`
                    // counts only once the publisher is in.
                    lavf.push_str(",listen=1,timeout=-1");
                }
                extra.push(("stream-lavf-o".into(), lavf));
                spec.player_url()
            }
        };
        // mpv stops 1 s ahead of the picture and leaves the rest with the network. `CatchUp` then
        // sees no more than that 1 s, however late the picture is. `demuxer-max-bytes` is the limit.
        extra.push(("demuxer-readahead-secs".into(), READAHEAD_S.to_string()));
        StreamRequest {
            live: LiveRequest {
                url,
                lavf_options: lavf,
                wanted: Wanted {
                    video: true,
                    audio: true,
                },
            },
            extra,
            protocol: spec.protocol,
            listener: spec.is_listener(),
        }
    }

    /// The live options with the protocol's options added. A stream is played as it comes:
    /// the demuxer does not wait to fill a cache.
    pub fn options(&self) -> Options {
        let mut o = self.live.options();
        o.extra.extend(self.extra.iter().cloned());
        o
    }

    pub fn open_timeout(&self) -> Duration {
        if self.listener {
            LISTENER_OPEN_TIMEOUT
        } else {
            CALLER_OPEN_TIMEOUT
        }
    }
}

/// Installs what a core needs before it loads a stream: the SRT stream callback, and the time
/// that `CatchUp` reads.
pub fn prepare(core: &Core, protocol: Protocol) -> Result<(), Error> {
    if protocol == Protocol::Srt {
        stream_cb::install(core, srt::PROTOCOL)?;
    }
    core.watch("demuxer-cache-time", ObserveFormat::Double)
}

/// Brings a late picture back to live. With `video-latency-hacks` mpv holds one frame only, so it
/// does not know how long a frame of a stream lasts and never drops one: a window that draws
/// slowly or not at all gets each frame later than the one before. While the picture is late, mpv
/// holds two frames and drops the late ones. The sound and the packets are not touched.
#[derive(Clone, Copy, Debug, Default)]
pub struct CatchUp {
    on: bool,
}

impl CatchUp {
    const LATE_S: f64 = 1.0;
    const LIVE_S: f64 = 0.5;

    /// `behind` is how far the picture is behind, in seconds. Returns the new state on a change.
    fn step(&mut self, behind: f64) -> Option<bool> {
        let on = behind > if self.on { Self::LIVE_S } else { Self::LATE_S };
        (on != std::mem::replace(&mut self.on, on)).then_some(on)
    }

    /// Call it often, also while the window is hidden. The core must watch `time-pos` and
    /// `audio-pts`.
    pub fn update(&mut self, core: &Core) {
        // The sound is the measure, so data that the network brings late is not a late picture.
        let live = core
            .watched_f64("audio-pts")
            .or_else(|| core.watched_f64("demuxer-cache-time"));
        let (Some(live), Some(shown)) = (live, core.watched_f64("time-pos")) else {
            return;
        };
        if let Some(on) = self.step(live - shown) {
            let _ = core.set_property("video-latency-hacks", if on { "no" } else { "yes" });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StreamEvent {
    /// The first frame (mpv `file-loaded`).
    Opened,
    /// The stream stopped or never started. `reason` is mpv's or libsrt's text.
    Ended { reason: String },
}

/// One connection of a stream in one core, for tests and tools that need no window. The app
/// uses the same parts (`StreamRequest`, `prepare`, `SrtReceiver`) inside its own player.
pub struct StreamSession {
    core: Option<Core>,
    srt: Option<SrtReceiver>,
    /// Only for RTSP: the other protocols end by themselves.
    silence: Option<Silence>,
    catch_up: CatchUp,
    deadline: Instant,
    open: bool,
    ended: bool,
}

impl std::fmt::Debug for StreamSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamSession")
            .field("open", &self.open)
            .field("ended", &self.ended)
            .finish()
    }
}

impl StreamSession {
    /// Starts the connection and returns at once. `options` gives the outputs (headless tests
    /// use `VideoOut::Null`); the stream's own options are always added.
    pub fn open(spec: &StreamSpec, options: Option<Options>) -> Result<StreamSession, String> {
        let srt = match spec.protocol {
            Protocol::Srt => Some(SrtReceiver::start(spec)?),
            _ => None,
        };
        let request = StreamRequest::new(spec, srt.as_ref().map(|r| r.url()).as_deref());
        // The caller's outputs with the stream's own options.
        let options = match options {
            Some(o) => Options {
                extra: request.options().extra,
                ..o
            },
            None => request.options(),
        };
        let core = Core::create(&options).map_err(|e| e.to_string())?;
        prepare(&core, spec.protocol).map_err(|e| e.to_string())?;
        for name in ["time-pos", "audio-pts"] {
            core.watch(name, ObserveFormat::Double)
                .map_err(|e| e.to_string())?;
        }
        core.load_url(&request.live.url)
            .map_err(|e| e.to_string())?;
        Ok(StreamSession {
            core: Some(core),
            srt,
            silence: (spec.protocol == Protocol::Rtsp).then(Silence::default),
            catch_up: CatchUp::default(),
            deadline: Instant::now() + request.open_timeout(),
            open: false,
            ended: false,
        })
    }

    pub fn core(&self) -> Option<&Core> {
        self.core.as_ref()
    }

    pub fn srt_stats(&self) -> Option<SrtStats> {
        self.srt.as_ref().map(SrtReceiver::stats)
    }

    pub fn is_open(&self) -> bool {
        self.open && !self.ended
    }

    /// Reads core events and the deadline. Never blocks.
    pub fn poll(&mut self) -> Vec<StreamEvent> {
        let mut out = Vec::new();
        let Some(core) = self.core.as_ref() else {
            return out;
        };
        while let Some(ev) = core.next_event(Duration::ZERO) {
            if self.ended {
                continue;
            }
            match ev {
                Event::FileLoaded if !self.open => {
                    self.open = true;
                    out.push(StreamEvent::Opened);
                }
                Event::LoadFailed { reason, .. } | Event::PlaybackFailed { reason, .. } => {
                    self.ended = true;
                    out.push(StreamEvent::Ended { reason });
                }
                Event::EndFile(EndReason::Eof | EndReason::Stop) => {
                    self.ended = true;
                    out.push(StreamEvent::Ended {
                        reason: "end of stream".into(),
                    });
                }
                _ => {}
            }
        }
        if self.open && !self.ended {
            self.catch_up.update(core);
        }
        if self.open
            && !self.ended
            && let Some(silence) = self.silence.as_mut()
            && silence.update(core.watched_f64("time-pos"), Instant::now())
        {
            self.ended = true;
            out.push(StreamEvent::Ended {
                reason: "no data".into(),
            });
        }
        if !self.open && !self.ended && Instant::now() >= self.deadline {
            self.ended = true;
            out.push(StreamEvent::Ended {
                reason: "no picture before the deadline".into(),
            });
        }
        out
    }

    /// Stops the connection and destroys the core. The receiver stops first, so a read that
    /// waits for the network returns and the core can go.
    pub fn close(mut self) {
        self.shut();
    }

    fn shut(&mut self) {
        if let Some(r) = self.srt.take() {
            r.stop();
        }
        if let Some(core) = self.core.take()
            && let Err(core) = core.destroy()
        {
            drop(core.destroy_detached());
        }
    }
}

impl Drop for StreamSession {
    fn drop(&mut self) {
        self.shut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(url: &str) -> StreamSpec {
        StreamSpec::parse(url).unwrap()
    }

    fn get<'a>(o: &'a Options, k: &str) -> Option<&'a str> {
        o.extra
            .iter()
            .rev()
            .find(|(a, _)| a == k)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn srt_request_uses_the_receiver_url_and_mpegts() {
        let s = spec("srt://10.0.0.1:9000?passphrase=correct%20horse%20battery");
        let r = StreamRequest::new(&s, Some("anyplay-srt://7"));
        assert_eq!(r.live.url, "anyplay-srt://7");
        let o = r.options();
        assert_eq!(get(&o, "demuxer-lavf-format"), Some("mpegts"));
        assert_eq!(get(&o, "profile"), Some("low-latency"));
        assert_eq!(get(&o, "cache"), Some("no"));
        let all = format!("{:?}", o.pairs());
        assert!(!all.contains("correct"), "{all}");
        assert_eq!(r.open_timeout(), CALLER_OPEN_TIMEOUT);
    }

    #[test]
    fn rtsp_request_sets_transport_and_timeout() {
        let r = StreamRequest::new(&spec("rtsp://cam/live?rtsp_transport=udp"), None);
        assert_eq!(r.live.url, "rtsp://cam:554/live");
        assert_eq!(
            r.live.lavf_options,
            [
                ("rtsp_transport".to_string(), "udp".to_string()),
                ("timeout".to_string(), "5000000".to_string())
            ]
        );
        assert_eq!(
            get(&r.options(), "demuxer-lavf-o"),
            Some("rtsp_transport=udp,timeout=5000000")
        );
    }

    #[test]
    fn a_play_time_that_stands_still_for_5_s_is_silence() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut s = Silence::default();
        // No picture yet: the open has its own deadline.
        assert!(!s.update(None, at(0.0)));
        assert!(!s.update(None, at(60.0)));
        assert!(!s.update(Some(0.5), at(61.0)));
        assert!(!s.update(Some(0.54), at(61.04)));
        assert!(!s.update(Some(0.54), at(65.5)));
        // Data comes again in time, one picture after the other, and the count starts again.
        for i in 1..=10 {
            let t = f64::from(i) * 0.04;
            assert!(!s.update(Some(0.54 + t), at(65.5 + t)), "{t}");
        }
        assert!(!s.update(None, at(70.8)), "no value is no new data");
        // The picture that FFmpeg held back is not new data.
        assert!(!s.update(Some(0.98), at(70.85)));
        assert!(s.update(Some(0.98), at(70.91)));
    }

    #[test]
    fn a_stream_reads_all_that_the_network_has() {
        for url in ["srt://h:1", "rtsp://h/live", "rtmp://h/live/key"] {
            let o = StreamRequest::new(&spec(url), Some("anyplay-srt://7")).options();
            let ahead: f64 = get(&o, "demuxer-readahead-secs").unwrap().parse().unwrap();
            assert!(ahead > 60.0 * CatchUp::LATE_S, "{url}: {ahead}");
        }
    }

    #[test]
    fn the_catch_up_starts_late_and_ends_near_live() {
        let mut c = CatchUp::default();
        assert_eq!(c.step(-0.3), None);
        assert_eq!(c.step(0.9), None, "a small delay is no reason to drop");
        assert_eq!(c.step(1.1), Some(true));
        assert_eq!(c.step(0.7), None);
        assert_eq!(c.step(0.4), Some(false));
        assert_eq!(c.step(0.7), None);
    }

    #[test]
    fn rtmp_listen_waits_with_no_deadline() {
        let r = StreamRequest::new(&spec("rtmp://0.0.0.0:1935/live"), None);
        assert_eq!(
            get(&r.options(), "stream-lavf-o"),
            Some("rw_timeout=5000000,listen=1,timeout=-1")
        );
        assert!(r.listener);
        assert_eq!(r.open_timeout(), LISTENER_OPEN_TIMEOUT);
        let r = StreamRequest::new(&spec("rtmp://h/live/key"), None);
        assert_eq!(
            get(&r.options(), "stream-lavf-o"),
            Some("rw_timeout=5000000")
        );
    }
}
