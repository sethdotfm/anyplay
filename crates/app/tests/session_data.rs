//! What the session keeps of one file: its time base, its events and its range. The next file starts
//! without them.

use anyplay_app::faults::{PlayerFault, PlayerFaultKind};
use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::transport::{Cmd, TransportState};
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ClipRun, LoudnessScan, ScanError, ScanOutcome};
use anyplay_player::video_info::{Decoder, VideoReport};
use anyplay_probe::{
    FrameGap, FrameRateType, MediaInfo, PacketScan, PlayerColor, ProbeError, ScanKind, TrackScan,
    VideoScan, parse_ffprobe,
};
use anyplay_ui::action::Action;
use anyplay_ui::model::{EventKind, FaultKind};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The container starts at one hour, as a camera file with time of day does.
const HEADER: &str = r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264",
 "width":1920,"height":1080,"pix_fmt":"yuv420p","r_frame_rate":"25/1","avg_frame_rate":"25/1",
 "tags":{"timecode":"10:00:00:00"}},{"index":1,"codec_type":"audio","codec_name":"pcm_s24le",
 "sample_rate":"48000","channels":2,"channel_layout":"stereo"}],
 "format":{"format_name":"mov","duration":"10.0","start_time":"3600.0"}}"#;

/// A file named "bare" has no header that the probe can read.
struct Data;

impl Tools for Data {
    fn header(&self, file: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        if file.to_string_lossy().contains("bare") {
            return Err(ProbeError::Timeout(Duration::from_secs(5)));
        }
        Ok(parse_ffprobe(HEADER).unwrap())
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Ok(PacketScan {
            tracks: vec![TrackScan {
                stream_index: 0,
                kind: ScanKind::Video,
                packets: 3,
                corrupt_packets: 0,
                bytes: 3000,
                bits_per_second: vec![24_000],
                bitrate: None,
                video: Some(VideoScan {
                    frame_count: 3,
                    frame_times: vec![3600.0, 3600.5, 3602.0],
                    keyframes: 1,
                    keyframe_interval: None,
                    frame_rate_type: Some(FrameRateType::Variable),
                    untimed_frames: 0,
                    gaps: vec![FrameGap {
                        time: 6.0,
                        missing: 25,
                    }],
                }),
                cues: None,
            }],
            bad_lines: 0,
            mean_bps: None,
        })
    }
    fn loudness(
        &self,
        _: &LoudnessJob,
        _: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        Ok(ScanOutcome::Done(LoudnessScan {
            channels: Vec::new(),
            sources: Vec::new(),
            clips: vec![ClipRun {
                channel: 2,
                start_s: 1.0,
                end_s: 1.1,
                peak_db: 0.0,
            }],
            clips_truncated: false,
            channels_not_shown: 0,
            series: Default::default(),
        }))
    }
}

/// The test can add a fault while the player runs.
type SharedFaults = Rc<RefCell<Vec<PlayerFault>>>;

struct FakePlayer {
    events: Vec<PlayerEvent>,
    faults: SharedFaults,
    report: Option<VideoReport>,
}

impl Player for FakePlayer {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn command(&mut self, _: Cmd, _: f64) {}
    fn transport(&self) -> TransportState {
        TransportState {
            duration: 10.0,
            ..TransportState::default()
        }
    }
    fn faults(&self) -> Vec<PlayerFault> {
        self.faults.borrow().clone()
    }
    fn video_report(&mut self) -> Option<VideoReport> {
        self.report.take()
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

/// Only the first player has faults and a report.
fn session(plays: bool, faults: Vec<PlayerFault>) -> Session {
    session_with(plays, Rc::new(RefCell::new(faults)))
}

fn session_with(plays: bool, faults: SharedFaults) -> Session {
    let mut first = Some((faults, Some(report())));
    Session::with_tools(
        Box::new(move || {
            let (faults, report) = first.take().unwrap_or_default();
            Ok(Box::new(FakePlayer {
                events: plays
                    .then_some(PlayerEvent::FirstFrame)
                    .into_iter()
                    .collect(),
                faults,
                report,
            }) as Box<dyn Player>)
        }),
        Arc::new(Data),
        None,
    )
}

fn report() -> VideoReport {
    VideoReport {
        color: PlayerColor {
            primaries: Some("bt.709".into()),
            transfer: Some("bt.1886".into()),
            matrix: Some("bt.709".into()),
            range: Some("limited".into()),
        },
        mastering_display: None,
        content_light_level: None,
        tone_mapped: false,
        decoder: Decoder {
            name: "h264".into(),
            hardware: false,
        },
        pixel_format: Some("yuv420p".into()),
        width: 1920,
        height: 1080,
    }
}

fn faults(kind: PlayerFaultKind, times: &[f64]) -> Vec<PlayerFault> {
    times
        .iter()
        .map(|&time| PlayerFault {
            kind,
            time,
            text: "bad data".into(),
        })
        .collect()
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-data-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

fn wait(s: &mut Session, what: &str, mut done: impl FnMut(&mut Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        s.poll();
        if done(s) {
            return;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::yield_now();
    }
}

fn analyzed(s: &mut Session, name: &str) {
    s.open(&temp_file(name));
    wait(s, "the probe", |s| s.media().is_some());
    s.measure_file();
    wait(s, "the scan", |s| s.time.scan_times.is_some());
    wait(s, "the loudness", |s| {
        s.file_view()
            .events
            .iter()
            .any(|e| e.kind == EventKind::Clip)
    });
}

#[test]
fn frame_times_count_from_the_start_of_the_file() {
    let mut s = session(true, Vec::new());
    analyzed(&mut s, "times");
    let start = s.time.start.as_ref().expect("the start timecode");
    assert_eq!(start.to_string(), "10:00:00:00");
    // The playhead starts at 0, the packet times at the start time of the container.
    assert_eq!(s.time.scan_times.as_deref(), Some(&vec![0.0, 0.5, 2.0]));
    assert!(s.time.vfr, "the scan found a variable frame rate");
}

#[test]
fn events_of_every_source_are_in_order_of_start() {
    let mut s = session(true, faults(PlayerFaultKind::Decode, &[4.0]));
    analyzed(&mut s, "events");
    let events: Vec<_> = s
        .file_view()
        .events
        .iter()
        .map(|e| (e.kind, e.start))
        .collect();
    assert_eq!(
        events,
        [
            (EventKind::Clip, 1.0),
            (EventKind::DecodeError, 4.0),
            (EventKind::FramesMissingInFile, 6.0)
        ]
    );
}

#[test]
fn the_next_file_starts_without_the_data_of_the_last_one() {
    let mut s = session(true, Vec::new());
    analyzed(&mut s, "first");
    assert!(s.range_action(&Action::SetIn(2.0)));
    assert!(s.range_action(&Action::SetOut(4.0)));
    let empty = session(true, Vec::new()).range();
    assert_ne!(s.range(), empty);
    assert!(s.video_report().is_some());

    s.open(&temp_file("bare"));
    assert_eq!(s.range(), empty);
    assert!(s.time.start.is_none() && s.time.scan_times.is_none() && !s.time.vfr);
    let probe_failed = |s: &mut Session| {
        let v = s.file_view();
        v.faults
            .iter()
            .any(|f| f.kind == FaultKind::StatsNotAvailable)
    };
    wait(&mut s, "the probe failure", probe_failed);
    assert!(s.video_report().is_none());
    assert!(s.file_view().events.is_empty());

    // The scan of the third file counts again, and the probe failure of the second is gone.
    analyzed(&mut s, "third");
    assert!(!probe_failed(&mut s));
}

#[test]
fn a_few_decode_errors_or_many_read_errors_do_not_stop_an_open() {
    for list in [
        faults(PlayerFaultKind::Decode, &[0.0; 3]),
        faults(PlayerFaultKind::Read, &[0.0; 40]),
    ] {
        let mut s = session(false, list);
        s.open(&temp_file("errors"));
        s.poll();
        assert!(
            matches!(s.state(), State::Opening { .. }),
            "{:?}",
            s.state()
        );
    }
}

#[test]
fn a_failed_player_keeps_the_probe_failure() {
    // Three faults: too few to stop the open. The rest come after the probe has failed.
    let list = Rc::new(RefCell::new(faults(PlayerFaultKind::Decode, &[0.0; 3])));
    let mut s = session_with(false, list.clone());
    s.open(&temp_file("bare"));
    let probe_failed = |s: &mut Session| {
        let v = s.file_view();
        v.faults
            .iter()
            .any(|f| f.kind == FaultKind::StatsNotAvailable)
    };
    wait(&mut s, "the probe failure", probe_failed);
    *list.borrow_mut() = faults(PlayerFaultKind::Decode, &[0.0; 60]);
    s.poll();
    assert!(matches!(s.state(), State::Failed { .. }), "{:?}", s.state());
    assert!(probe_failed(&mut s));
}
