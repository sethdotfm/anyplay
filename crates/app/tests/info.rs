//! The header probe, the jobs and the fault list at the session level, with fake tools.

use anyplay_app::audio::{AudioCmd, AudioSnapshot, TrackInfo};
use anyplay_app::faults::{self, FaultInputs, PlayerFault, PlayerFaultKind};
use anyplay_app::info;
use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_jobs::CancelToken;
use anyplay_meters::parse::LoudnessSource;
use anyplay_meters::scan::{ChannelScan, LoudnessScan, ScanError, ScanOutcome, SourceScan};
use anyplay_player::video_info::{Decoder, VideoReport};
use anyplay_probe::{
    BitrateStats, FrameGap, FrameRateType, KeyframeInterval, MediaInfo, PacketScan, PlayerColor,
    ProbeError, ScanKind, TrackScan, VideoScan, parse_ffprobe,
};
use anyplay_ui::model::{EventKind, Fault, FaultKind, Field, Job, Level};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const VIDEO: &str = r#"{"index":0,"codec_type":"video","codec_name":"h264","profile":"High","level":40,
 "width":1920,"height":1080,"pix_fmt":"yuv420p","r_frame_rate":"25/1","avg_frame_rate":"25/1",
 "display_aspect_ratio":"16:9","bit_rate":"5000000"}"#;
const AUDIO: &str = r#"{"index":1,"codec_type":"audio","codec_name":"pcm_s24le","sample_rate":"48000",
 "channels":2,"channel_layout":"stereo","bits_per_raw_sample":"24","bit_rate":"2304000"}"#;

fn media(with_audio: bool, color_tags: bool) -> MediaInfo {
    let video = if color_tags {
        VIDEO.replace(
            "\"pix_fmt\"",
            "\"color_range\":\"tv\",\"color_space\":\"bt709\",\"color_transfer\":\"bt709\",\"color_primaries\":\"bt709\",\"pix_fmt\"",
        )
    } else {
        VIDEO.to_owned()
    };
    let streams = if with_audio {
        format!("{video},{AUDIO}")
    } else {
        video
    };
    parse_ffprobe(&format!(
        r#"{{"streams":[{streams}],"format":{{"format_name":"mov","format_long_name":"QuickTime / MOV",
        "duration":"10.0","size":"6250000","bit_rate":"5000000","tags":{{"encoder":"test"}}}}}}"#
    ))
    .unwrap()
}

#[derive(Clone)]
enum Header {
    Ok(MediaInfo),
    Timeout,
    /// Waits until `Fake::release_header` is called.
    Blocked(MediaInfo),
}

struct Fake {
    header: Header,
    gate: (Mutex<bool>, Condvar),
    header_calls: AtomicUsize,
    packet_calls: AtomicUsize,
    loudness_calls: AtomicUsize,
    loudness_fails: bool,
    /// Holes in the video times that the packet scan reports.
    gaps: Vec<FrameGap>,
}

impl Fake {
    fn new(header: Header) -> Arc<Self> {
        Arc::new(Self {
            header,
            gate: (Mutex::new(false), Condvar::new()),
            header_calls: AtomicUsize::new(0),
            packet_calls: AtomicUsize::new(0),
            loudness_calls: AtomicUsize::new(0),
            loudness_fails: false,
            gaps: Vec::new(),
        })
    }

    fn gapped(header: Header, gaps: Vec<FrameGap>) -> Arc<Self> {
        let mut f = Arc::try_unwrap(Self::new(header)).ok().unwrap();
        f.gaps = gaps;
        Arc::new(f)
    }

    fn failing_loudness(header: Header) -> Arc<Self> {
        let mut f = Arc::try_unwrap(Self::new(header)).ok().unwrap();
        f.loudness_fails = true;
        Arc::new(f)
    }

    fn release_header(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}

fn scan(gaps: &[FrameGap]) -> PacketScan {
    PacketScan {
        tracks: vec![TrackScan {
            stream_index: 0,
            kind: ScanKind::Video,
            packets: 250,
            corrupt_packets: 0,
            bytes: 625_000,
            bits_per_second: vec![500_000; 10],
            bitrate: Some(BitrateStats {
                min_bps: 4.0e6,
                mean_bps: 5.0e6,
                max_bps: 6.0e6,
            }),
            video: Some(VideoScan {
                frame_count: 250,
                frame_times: (0..250).map(|i| f64::from(i) / 25.0).collect(),
                keyframes: 10,
                keyframe_interval: Some(KeyframeInterval {
                    min: 25,
                    usual: 25,
                    max: 25,
                }),
                frame_rate_type: Some(FrameRateType::Constant),
                untimed_frames: 0,
                gaps: gaps.to_vec(),
            }),
            cues: None,
        }],
        bad_lines: 0,
        mean_bps: Some(5.0e6),
    }
}

fn loudness_scan() -> LoudnessScan {
    LoudnessScan {
        channels: vec![
            ChannelScan {
                peak_db: -3.0,
                has_signal: true,
            },
            ChannelScan {
                peak_db: -90.0,
                has_signal: false,
            },
        ],
        sources: vec![SourceScan {
            source: LoudnessSource::Track(0),
            integrated_lufs: -23.0,
            range_lu: 5.0,
            true_peak_dbtp: -1.5,
        }],
        clips: Vec::new(),
        clips_truncated: false,
        channels_not_shown: 0,
        series: Default::default(),
    }
}

impl Tools for Fake {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        self.header_calls.fetch_add(1, Ordering::SeqCst);
        match &self.header {
            Header::Ok(m) => Ok(m.clone()),
            Header::Timeout => Err(ProbeError::Timeout(Duration::from_secs(5))),
            Header::Blocked(m) => {
                let mut open = self.gate.0.lock().unwrap();
                while !*open {
                    open = self.gate.1.wait(open).unwrap();
                }
                Ok(m.clone())
            }
        }
    }

    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        progress: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        self.packet_calls.fetch_add(1, Ordering::SeqCst);
        progress(50);
        Ok(scan(&self.gaps))
    }

    fn loudness(
        &self,
        _: &LoudnessJob,
        _: &CancelToken,
        progress: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        self.loudness_calls.fetch_add(1, Ordering::SeqCst);
        progress(0.5);
        if self.loudness_fails {
            return Err(ScanError::Failed {
                last_error: Some("Invalid data found when processing input".into()),
            });
        }
        Ok(ScanOutcome::Done(loudness_scan()))
    }
}

struct FakePlayer {
    /// Frames dropped since RESET, as mpv counts them.
    drops: Arc<AtomicU64>,
    report: Option<VideoReport>,
    commands: Arc<Mutex<Vec<String>>>,
}

impl Player for FakePlayer {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        vec![PlayerEvent::FirstFrame]
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn command(&mut self, cmd: anyplay_app::transport::Cmd, _: f64) {
        self.commands.lock().unwrap().push(format!("{cmd:?}"));
    }
    fn audio(&self) -> Option<AudioSnapshot> {
        Some(AudioSnapshot {
            tracks: vec![TrackInfo {
                channels: 2,
                layout: "stereo".into(),
            }],
            channels: Vec::new(),
            channels_not_shown: 0,
            events: Vec::new(),
            uncounted_events: Vec::new(),
            loudness: None,
            source: LoudnessSource::Pair,
        })
    }
    fn audio_command(&mut self, cmd: AudioCmd) {
        if matches!(cmd, AudioCmd::Reset) {
            self.drops.store(0, Ordering::SeqCst);
        }
    }
    fn dropped_frames(&self) -> u64 {
        self.drops.load(Ordering::SeqCst)
    }
    fn video_report(&mut self) -> Option<VideoReport> {
        self.report.clone()
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn player_report(color: bool) -> Option<VideoReport> {
    let c = |v: &str| color.then(|| v.to_owned());
    Some(VideoReport {
        color: PlayerColor {
            primaries: c("bt.709"),
            transfer: c("bt.1886"),
            matrix: c("bt.709"),
            range: c("limited"),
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
    })
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-info-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

fn session(tools: Arc<Fake>, report: Option<VideoReport>) -> (Session, Arc<Mutex<Vec<String>>>) {
    session_with_drops(tools, report, Arc::default())
}

fn session_with_drops(
    tools: Arc<Fake>,
    report: Option<VideoReport>,
    drops: Arc<AtomicU64>,
) -> (Session, Arc<Mutex<Vec<String>>>) {
    let commands: Arc<Mutex<Vec<String>>> = Arc::default();
    let c = commands.clone();
    let s = Session::with_tools(
        Box::new(move || {
            Ok(Box::new(FakePlayer {
                drops: drops.clone(),
                report: report.clone(),
                commands: c.clone(),
            }) as Box<dyn Player>)
        }),
        tools,
        None,
    );
    (s, commands)
}

fn wait(s: &mut Session, what: &str, mut done: impl FnMut(&mut Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        s.poll();
        if done(s) {
            return;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn opened(tools: Arc<Fake>, report: Option<VideoReport>) -> Session {
    let (mut s, _) = session(tools, report);
    s.open(&temp_file("opened"));
    wait(&mut s, "the probe", |s| s.media().is_some());
    s
}

#[test]
fn open_does_not_start_jobs() {
    let tools = Fake::new(Header::Ok(media(true, true)));
    let s = opened(tools.clone(), None);
    assert!(matches!(s.state(), State::Ready { .. }));
    assert_eq!(tools.header_calls.load(Ordering::SeqCst), 1);
    assert_eq!(tools.packet_calls.load(Ordering::SeqCst), 0);
    assert_eq!(tools.loudness_calls.load(Ordering::SeqCst), 0);
    assert_eq!(s.measure_job_count(), 0);
}

#[test]
fn picture_does_not_wait_for_probe() {
    let tools = Fake::new(Header::Blocked(media(true, true)));
    let (mut s, _) = session(tools.clone(), None);
    s.open(&temp_file("blocked"));
    s.poll();
    // The first frame came while the probe still runs.
    assert!(matches!(s.state(), State::Ready { .. }));
    let v = s.file_view();
    assert!(v.tabs.file.rows.is_empty() && v.tabs.video.tracks.is_empty());
    assert!(v.summary.is_none());
    // No fault for a probe that has not answered.
    assert!(
        !v.faults
            .iter()
            .any(|f| f.kind == FaultKind::StatsNotAvailable)
    );
    tools.release_header();
    wait(&mut s, "the probe", |s| s.media().is_some());
    let v = s.file_view();
    assert_eq!(v.tabs.file.rows.len(), 8);
    assert_eq!(v.tabs.video.tracks.len(), 1);
    assert_eq!(
        v.summary.as_deref(),
        Some("QuickTime / MOV  \u{2009}  00:00:10  \u{2009}  6.2 MB")
    );
}

#[test]
fn probe_failure_gives_fault() {
    let tools = Fake::new(Header::Timeout);
    let (mut s, commands) = session(tools, None);
    s.open(&temp_file("timeout"));
    wait(&mut s, "the failure", |s| {
        s.file_view()
            .faults
            .iter()
            .any(|f| f.kind == FaultKind::StatsNotAvailable)
    });
    let v = s.file_view();
    let fault = v
        .faults
        .iter()
        .find(|f| f.kind == FaultKind::StatsNotAvailable)
        .unwrap();
    assert_eq!(fault.level(), Level::Caution);
    // The tabs show NOT IN HEADER, and playback goes on.
    assert!(
        v.tabs
            .file
            .rows
            .iter()
            .all(|r| r.value == Field::NotInHeader)
    );
    assert!(matches!(s.state(), State::Ready { .. }));
    s.command(anyplay_app::transport::Cmd::Toggle, 0.0);
    assert_eq!(commands.lock().unwrap().len(), 1);
}

fn finished(s: &mut Session) -> bool {
    if matches!(s.file_view().job, Job::Running { .. }) {
        return false;
    }
    // The job can end between a poll and this check, so one poll more applies its results (the
    // frame times) before a test reads them.
    s.poll();
    true
}

#[test]
fn measure_starts_two_jobs() {
    let tools = Fake::new(Header::Ok(media(true, true)));
    let mut s = opened(tools.clone(), None);
    s.measure_file();
    assert_eq!(s.measure_job_count(), 2);
    wait(&mut s, "the jobs", finished);
    assert_eq!(tools.packet_calls.load(Ordering::SeqCst), 1);
    assert_eq!(tools.loudness_calls.load(Ordering::SeqCst), 1);
    let v = s.file_view();
    assert_eq!(v.job, Job::Done);
    let m = v.tabs.file.measured.expect("packet results");
    assert_eq!(m.bit_rate_graph[0].len(), 10);
    assert!(
        m.rows
            .iter()
            .any(|r| r.value == Field::Measured("250".into()))
    );
    assert_eq!(v.tabs.audio.channel_peaks.len(), 2);
    assert_eq!(v.tabs.audio.sources[0].source, "TRACK 1  \u{2009}  STEREO");
    // The scan gave the exact frame times, and the frame type is a fact.
    assert!(s.time.scan_times.is_some());
    assert_eq!(
        v.tabs.video.tracks[0].frame_rate_type,
        Field::Measured("CFR".into())
    );

    // Measuring again replaces the results.
    s.measure_file();
    wait(&mut s, "the second run", finished);
    assert_eq!(tools.packet_calls.load(Ordering::SeqCst), 2);

    // With no audio, one job.
    let tools = Fake::new(Header::Ok(media(false, true)));
    let mut s = opened(tools.clone(), None);
    s.measure_file();
    assert_eq!(s.measure_job_count(), 1);
    wait(&mut s, "the job", finished);
    assert_eq!(tools.loudness_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn measure_one_fails_other_continues() {
    let tools = Fake::failing_loudness(Header::Ok(media(true, true)));
    let mut s = opened(tools, None);
    s.measure_file();
    wait(&mut s, "the jobs", finished);
    let v = s.file_view();
    let Job::Failed { reason } = &v.job else {
        panic!("{:?}", v.job)
    };
    assert_eq!(reason, "Invalid data found when processing input");
    assert!(v.faults.iter().any(|f| f.kind == FaultKind::AnalysisFailed));
    // The packet results arrived.
    assert!(v.tabs.file.measured.is_some());
    assert!(v.tabs.audio.channel_peaks.is_empty());
    // The next MEASURE FILE clears the failure when it runs again.
    s.cancel_measure();
    let v = s.file_view();
    assert_eq!(v.job, Job::Idle);
    assert!(!v.faults.iter().any(|f| f.kind == FaultKind::AnalysisFailed));
}

#[test]
fn close_drops_what_the_probe_gave() {
    let tools = Fake::new(Header::Ok(media(true, false)));
    let mut s = opened(tools, player_report(true));
    s.measure_file();
    s.close();
    assert!(s.media().is_none());
    assert_eq!(s.measure_job_count(), 0);
    assert!(s.file_view().tabs.file.rows.is_empty());
}

#[test]
fn color_assumed_comes_from_untagged_file_only_with_a_player_value() {
    let mut s = opened(
        Fake::new(Header::Ok(media(true, false))),
        player_report(true),
    );
    let v = s.file_view();
    assert!(v.faults.iter().any(|f| f.kind == FaultKind::ColorAssumed));
    let primaries = v
        .tabs
        .color
        .tags
        .iter()
        .find(|r| r.tag == anyplay_ui::model::ColorTag::Primaries)
        .unwrap();
    assert_eq!(primaries.file, Field::NotSet);
    assert!(primaries.assumed);
    assert_eq!(primaries.in_use.as_deref(), Some("BT.709"));
    assert!(v.assumed_tag());

    // Tagged: no fault, and no tag.
    let mut s = opened(
        Fake::new(Header::Ok(media(true, true))),
        player_report(true),
    );
    let v = s.file_view();
    assert!(!v.faults.iter().any(|f| f.kind == FaultKind::ColorAssumed));
    assert!(!v.assumed_tag());

    // Before the player has decided anything, an untagged file is not yet assumed.
    let mut s = opened(
        Fake::new(Header::Ok(media(true, false))),
        player_report(false),
    );
    assert!(
        !s.file_view()
            .faults
            .iter()
            .any(|f| f.kind == FaultKind::ColorAssumed)
    );
}

trait Caution {
    fn assumed_tag(&self) -> bool;
}

impl Caution for anyplay_app::session::FileView {
    fn assumed_tag(&self) -> bool {
        let color = self.fact_strip.cell(anyplay_ui::model::FactId::Color);
        color
            .tags
            .iter()
            .any(|t| t.text == anyplay_ui::labels::ASSUMED)
    }
}

#[test]
fn hdr_is_a_tag_not_a_fault() {
    let m = media(false, true);
    let mut r = player_report(true).unwrap();
    r.color.transfer = Some("pq".into());
    r.tone_mapped = true;
    let facts = info::Facts {
        media: Some(&m),
        report: Some(&r),
        ..info::Facts::default()
    };
    let color = info::fact_strip(&facts).cell(anyplay_ui::model::FactId::Color);
    let hdr = color.tags.last().unwrap();
    assert_eq!(hdr.text, anyplay_ui::labels::HDR_TONE_MAPPED);
    assert!(anyplay_ui::caution::is_caution_value(&hdr.text));
    let list = faults::build(&FaultInputs::default());
    assert!(list.is_empty());
}

fn strip_text(strip: &anyplay_ui::model::FactStrip, id: anyplay_ui::model::FactId) -> String {
    match strip.cell(id).value {
        anyplay_ui::model::FactValue::Text(t) => t,
        other => format!("{other:?}"),
    }
}

#[test]
fn fact_strip_cells_come_from_the_header() {
    use anyplay_ui::model::FactId::*;
    let m = media(true, true);
    let strip = info::fact_strip(&info::Facts {
        media: Some(&m),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&strip, Codec), "H.264");
    assert_eq!(strip_text(&strip, FrameSize), "1920\u{d7}1080");
    assert_eq!(strip_text(&strip, FrameRate), "25 fps");
    assert_eq!(strip_text(&strip, Scan), "PROGRESSIVE");
    assert_eq!(strip_text(&strip, Color), "BT.709 LIMITED SDR");
    assert_eq!(strip_text(&strip, Audio), "2 CH 48 kHz 24 bit");
    assert_eq!(strip_text(&strip, Duration), "00:00:10:00");
    assert_eq!(strip_text(&strip, BitRate), "5.0 Mb/s");

    let silent = media(false, true);
    let strip = info::fact_strip(&info::Facts {
        media: Some(&silent),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&strip, Audio), anyplay_ui::labels::NO_AUDIO);
}

#[test]
fn fact_strip_frame_rate_shows_the_analyzed_value() {
    use anyplay_ui::model::FactId::FrameRate;
    let m = media(false, true);
    let mut measured = scan(&[]);
    // The header says 25 fps. The file has 24 frames in each second.
    if let Some(v) = measured.tracks[0].video.as_mut() {
        v.frame_times = (0..240).map(|i| f64::from(i) / 24.0).collect();
        v.frame_count = 240;
    }
    let before = info::fact_strip(&info::Facts {
        media: Some(&m),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&before, FrameRate), "25 fps");
    let after = info::fact_strip(&info::Facts {
        media: Some(&m),
        scan: Some(&measured),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&after, FrameRate), "24 fps");
    // Too few timed frames measure nothing, so the header value stays.
    if let Some(v) = measured.tracks[0].video.as_mut() {
        v.frame_times.truncate(2);
    }
    let short = info::fact_strip(&info::Facts {
        media: Some(&m),
        scan: Some(&measured),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&short, FrameRate), "25 fps");
}

#[test]
fn fact_strip_frame_rate_adds_the_live_rate_and_slow() {
    use anyplay_player::video_info::LiveRate;
    use anyplay_ui::labels;
    use anyplay_ui::model::FactId::FrameRate;
    use anyplay_ui::model::{FactTag, FactValue};
    let m = media(false, true);
    let strip = |live| {
        info::fact_strip(&info::Facts {
            media: Some(&m),
            live_rate: live,
            ..info::Facts::default()
        })
    };
    let cell = |s: &anyplay_ui::model::FactStrip| s.cell(FrameRate);
    let ok = cell(&strip(Some(LiveRate {
        measured: 24.96,
        slow: false,
    })));
    assert_eq!(
        ok.value,
        FactValue::Rate {
            nominal: "25 fps".into(),
            measured: "25.0".into(),
            slow: false
        }
    );
    assert!(ok.tags.is_empty());
    let slow = cell(&strip(Some(LiveRate {
        measured: 19.0,
        slow: true,
    })));
    assert!(matches!(slow.value, FactValue::Rate { slow: true, .. }));
    assert_eq!(slow.tags, [FactTag::new(labels::SLOW)]);
    assert_eq!(strip_text(&strip(None), FrameRate), "25 fps");
}

#[test]
fn fact_strip_dashes_follow_the_probe() {
    use anyplay_ui::model::{FactId, FactValue};
    // Not back yet: no header to blame. Failed: the header does not give it.
    let waiting = info::fact_strip(&info::Facts::default());
    assert_eq!(waiting.cell(FactId::Codec).value, FactValue::NoHeader);
    let failed = info::fact_strip(&info::Facts {
        probe_failed: true,
        ..info::Facts::default()
    });
    assert_eq!(failed.cell(FactId::Codec).value, FactValue::NotInHeader);
    // A track without a size is a missing value in a file that has a header.
    let m = media(false, true);
    let mut no_size = m.clone();
    if let Some(anyplay_probe::TrackDetail::Video(v)) =
        no_size.tracks.first_mut().map(|t| &mut t.detail)
    {
        v.width = None;
    }
    let strip = info::fact_strip(&info::Facts {
        media: Some(&no_size),
        ..info::Facts::default()
    });
    assert_eq!(strip.cell(FactId::FrameSize).value, FactValue::NotInHeader);
}

#[test]
fn live_strip_gives_the_mode_and_no_header_for_the_rest() {
    use anyplay_ui::model::{FactId, FactValue};
    let strip = info::live_fact_strip(Some(anyplay_capture::Mode {
        width: 1920,
        height: 1080,
        fps: 29.97,
        format: None,
    }));
    assert_eq!(strip_text(&strip, FactId::FrameSize), "1920\u{d7}1080");
    assert_eq!(strip_text(&strip, FactId::FrameRate), "29.97 fps");
    assert_eq!(strip.cell(FactId::Codec).value, FactValue::NoHeader);
}

fn kinds(list: &[Fault]) -> Vec<FaultKind> {
    list.iter().map(|f| f.kind.clone()).collect()
}

#[test]
fn fault_list_complete() {
    // One state for each row of SPEC 9 that has an annunciator and comes from outside the
    // meters, with its level. Rows for the meters are in audio.rs tests, the live rows in the
    // live and settings tests.
    let player = [
        PlayerFault {
            kind: PlayerFaultKind::Decode,
            time: 7.0,
            text: "error while decoding".into(),
        },
        PlayerFault {
            kind: PlayerFaultKind::Decode,
            time: 3.0,
            text: "again".into(),
        },
        PlayerFault {
            kind: PlayerFaultKind::Read,
            time: 8.0,
            text: "truncated".into(),
        },
    ];
    let list = faults::build(&FaultInputs {
        probe_failed: true,
        color_assumed: true,
        color_conflict: true,
        color_override: true,
        file_gaps: &[anyplay_probe::FrameGap {
            time: 2.0,
            missing: 3,
        }],
        player_faults: &player,
        measurement_failed: true,
        alpha_not_decoded: false,
    });
    let expected = [
        (Fault::new(FaultKind::StatsNotAvailable), Level::Caution),
        (Fault::new(FaultKind::ColorAssumed), Level::Caution),
        (Fault::new(FaultKind::ColorConflict), Level::Caution),
        (Fault::new(FaultKind::ColorOverride), Level::Caution),
        (
            Fault::at(FaultKind::FramesMissingInFile, 2.0),
            Level::Caution,
        ),
        // The first decode error time.
        (Fault::at(FaultKind::DecodeError, 3.0), Level::Warning),
        (Fault::new(FaultKind::CannotReadFile), Level::Warning),
        (Fault::new(FaultKind::AnalysisFailed), Level::Warning),
    ];
    for (fault, level) in &expected {
        assert!(list.contains(fault), "{fault:?} missing from {list:?}");
        assert_eq!(fault.level(), *level);
    }
    assert_eq!(list.len(), expected.len());

    // Nothing wrong, nothing listed. VFR, HDR and the level above the limit are not here.
    assert!(faults::build(&FaultInputs::default()).is_empty());

    // Faults with a time are marks, and a scan's clip runs are marks too.
    let mut scan = loudness_scan();
    scan.clips.push(anyplay_meters::scan::ClipRun {
        channel: 1,
        start_s: 1.5,
        end_s: 1.7,
        peak_db: -0.02,
    });
    let marks = faults::marks(&list, Some(&scan));
    let at: Vec<f64> = marks.iter().map(|m| m.seconds).collect();
    assert_eq!(at, vec![1.5, 2.0, 3.0]);
    assert_eq!(marks[0].level, Level::Warning);
    assert_eq!(marks[1].level, Level::Caution);
    assert_eq!(
        kinds(&[Fault::new(FaultKind::StatsNotAvailable)]),
        vec![FaultKind::StatsNotAvailable]
    );
}

#[test]
fn failed_open_puts_the_fault_in_the_strip() {
    use anyplay_app::app::view_model;
    let (mut s, _) = session(Fake::new(Header::Timeout), None);
    s.open(Path::new("/definitely/not/here.mov"));
    let vm = view_model(&mut s, false);
    assert!(vm.faults.iter().any(|f| f.kind == FaultKind::FileNotFound));
    assert_eq!(
        vm.faults
            .iter()
            .find(|f| f.kind == FaultKind::FileNotFound)
            .unwrap()
            .level(),
        Level::Warning
    );
}

#[test]
fn copy_json_to_clipboard() {
    use eframe::egui;
    let ctx = egui::Context::default();
    let json = media(true, true).raw_json;
    let mut out = ctx.run_ui(egui::RawInput::default(), |_| {
        anyplay_app::app::copy_text(&ctx, &json);
    });
    out.textures_delta.clear();
    let copied = out
        .platform_output
        .commands
        .iter()
        .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if *t == json));
    assert!(copied, "{:?}", out.platform_output.commands);
}

// ---- Long: real tools, real mpv without a window ----

fn media_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media")
}

fn real_session() -> Session {
    use anyplay_app::measure::RealTools;
    use anyplay_app::mpv_player::MpvPlayer;
    Session::with_tools(
        Box::new(|| {
            MpvPlayer::headless(&anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
        Arc::new(RealTools::locate(None)),
        None,
    )
}

/// Plays for `secs`, then returns the faults of the view model.
fn faults_after(file: &Path, secs: f64) -> Vec<Fault> {
    use anyplay_app::app::view_model;
    let mut s = real_session();
    s.open(file);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) || s.media().is_none() {
        assert!(
            t0.elapsed() < Duration::from_secs(15),
            "not ready: {:?}",
            s.state()
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(
        anyplay_app::transport::Cmd::Toggle,
        t0.elapsed().as_secs_f64(),
    );
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end {
        s.poll();
        s.tick(t0.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(8));
    }
    let faults = view_model(&mut s, false).faults;
    s.close();
    s.wait_released(Duration::from_secs(2));
    faults
}

#[test]
#[ignore = "long"]
fn color_assumed_fault() {
    let untagged = media_dir().join("h264_untagged.mp4");
    let tagged = media_dir().join("h264_709.mp4");
    assert!(
        untagged.exists() && tagged.exists(),
        "run `cargo xtask gen-media` first"
    );
    let f = faults_after(&untagged, 1.0);
    assert!(f.iter().any(|f| f.kind == FaultKind::ColorAssumed), "{f:?}");
    let f = faults_after(&tagged, 1.0);
    assert!(
        !f.iter().any(|f| f.kind == FaultKind::ColorAssumed),
        "{f:?}"
    );
}

#[test]
#[ignore = "long"]
fn analyze_shows_where_a_cut_file_ends() {
    // The header says 125 frames in 5 s. The media stops near the middle.
    let file = media_dir().join("truncated.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut s = real_session();
    s.open(&file);
    wait(&mut s, "the probe", |s| {
        s.media().is_some() && matches!(s.state(), State::Ready { .. })
    });
    s.measure_file();
    wait(&mut s, "the jobs", finished);
    let v = s.file_view();
    // The cut can also leave out B frames just before the last frame, as a hole of its own.
    let cuts: Vec<_> = v
        .events
        .iter()
        .filter(|e| e.kind == EventKind::FramesMissingInFile)
        .collect();
    let last = cuts.last().expect("an event at the end of the media");
    assert!((1.0..4.0).contains(&last.start), "{cuts:?}");
    let rest = (5.0 - last.start) * 25.0;
    let frames = last.data.frames.unwrap();
    assert!((frames as f64 - rest).abs() < 6.0, "{cuts:?}");
    let total: u64 = cuts.iter().filter_map(|e| e.data.frames).sum();
    assert_eq!(v.tabs.video.file_missing_frames, Some(total));
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn analyze_range_says_nothing_about_the_end_of_a_cut_file() {
    let file = media_dir().join("truncated.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut s = real_session();
    s.open(&file);
    wait(&mut s, "the probe", |s| {
        s.media().is_some() && matches!(s.state(), State::Ready { .. })
    });
    // The media stops near 2.6 s, so nothing is missing in this range.
    assert!(s.range_action(&anyplay_ui::action::Action::SetOut(1.0)));
    s.measure_range();
    assert!(s.measure_job_count() > 0);
    wait(&mut s, "the jobs", finished);
    let v = s.file_view();
    let cuts: Vec<_> = v
        .events
        .iter()
        .filter(|e| e.kind == EventKind::FramesMissingInFile)
        .collect();
    assert!(cuts.is_empty(), "{cuts:?}");
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn a_seek_past_the_end_of_the_media_marks_the_error_in_the_media() {
    // The media stops near 2.6 s of 5 s, in the middle of a frame.
    let file = media_dir().join("truncated.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut s = real_session();
    s.open(&file);
    wait(&mut s, "the probe", |s| {
        s.media().is_some() && matches!(s.state(), State::Ready { .. })
    });
    s.command(anyplay_app::transport::Cmd::SeekTo(4.5), 1.0);
    wait(&mut s, "the last frame", |s| {
        (1.0..4.0).contains(&s.transport().position)
    });
    let end = s.transport().position;
    let errors: Vec<_> = s
        .file_view()
        .events
        .iter()
        .filter(|e| e.kind == EventKind::DecodeError)
        .map(|e| e.start)
        .collect();
    assert_eq!(errors, [end], "one mark, on the last frame");
    s.close();
    s.wait_released(Duration::from_secs(2));
}

/// A short file with tagged color and a quiet tone, made with a bounded ffmpeg run.
fn make_normal_file() -> PathBuf {
    use anyplay_jobs::{CancelToken, JobSpec, run_job};
    let out = std::env::temp_dir().join(format!("anyplay-normal-{}.mp4", std::process::id()));
    // The reference ffmpeg that gen-media uses: the bundled one has no test sources.
    let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG")
        .map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    let args: Vec<std::ffi::OsString> = [
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=25",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=1000:sample_rate=48000",
        "-af",
        "volume=-20dB",
        "-t",
        "5",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        "libx264",
        "-x264-params",
        "colorprim=bt709:transfer=bt709:colormatrix=bt709:fullrange=off",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-color_range",
        "tv",
        "-c:a",
        "aac",
        "-ac",
        "2",
    ]
    .iter()
    .map(Into::into)
    .chain([out.clone().into_os_string()])
    .collect();
    let r = run_job(&JobSpec::new(ffmpeg, args), &CancelToken::new(), |_| {}).unwrap();
    assert!(r.success(), "ffmpeg: {:?}", r.last_stderr);
    out
}

#[test]
#[ignore = "long"]
fn normal_file_has_no_faults() {
    let file = make_normal_file();
    let f = faults_after(&file, 3.0);
    let _ = std::fs::remove_file(&file);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn metadata_tab_lists_everything_the_probe_reads() {
    let json = include_str!("../../probe/tests/fixtures/rotated_chapters.json");
    let media = parse_ffprobe(json).unwrap();
    let tab = info::metadata_tab(&media);
    let rows = |section: &str, group: &str| -> Vec<(String, String)> {
        tab.groups
            .iter()
            .filter(|g| g.section == section && g.name == group)
            .flat_map(|g| g.tags.clone())
            .collect()
    };
    let has = |rows: &[(String, String)], key: &str, value: &str| {
        rows.iter().any(|(k, v)| k == key && v == value)
    };
    // The format: its plain fields and its tags.
    assert!(has(&rows("FORMAT", ""), "probe_score", "100"));
    assert!(has(
        &rows("FORMAT", "TAGS"),
        "com.apple.quicktime.model",
        "Camera A"
    ));
    // A track: fields, tags, every disposition flag and the side data.
    let video = anyplay_ui::labels::track(1, anyplay_ui::labels::TAB_VIDEO);
    assert!(has(&rows(&video, ""), "time_base", "1/15360"));
    assert!(has(&rows(&video, "TAGS"), "handler_name", "VideoHandler"));
    assert!(has(&rows(&video, "DISPOSITION"), "default", "1"));
    assert!(has(&rows(&video, "DISPOSITION"), "forced", "0"));
    let side = rows(&video, "SIDE DATA");
    let keys: Vec<_> = side.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["display_matrix", "content_light_level_metadata"]);
    assert!(side[0].1.contains("rotation=-90"));
    assert!(side[1].1.contains("max_content=900"));
    // The timecode track and the chapters.
    assert!(has(&rows("TIMECODE", ""), "track 2", "10:00:00;00"));
    assert!(has(&rows("CHAPTER 1", "TAGS"), "title", "Cold open"));
    assert!(has(&rows("CHAPTER 1", ""), "time_base", "1/1000"));
    assert!(has(&rows("CHAPTER 2", ""), "end_time", "9.000000"));
    // A chapter with no tags has no empty TAGS group.
    assert!(rows("CHAPTER 2", "TAGS").is_empty());
    assert_eq!(tab.raw_json, json);
}

#[test]
fn reset_clears_player_drops_and_keeps_file_gaps() {
    let gap = FrameGap {
        time: 3.0,
        missing: 2,
    };
    let tools = Fake::gapped(Header::Ok(media(true, true)), vec![gap]);
    let drops = Arc::new(AtomicU64::new(0));
    let (mut s, _) = session_with_drops(tools, None, drops.clone());
    s.open(&temp_file("reset-drops"));
    wait(&mut s, "the probe", |s| s.media().is_some());
    s.measure_file();
    wait(&mut s, "the jobs", finished);

    drops.store(6, Ordering::SeqCst);
    let v = s.file_view();
    let kinds =
        |v: &anyplay_app::session::FileView| v.events.iter().map(|e| e.kind).collect::<Vec<_>>();
    assert_eq!(v.tabs.video.player_dropped_frames, 6);
    assert_eq!(v.tabs.video.file_missing_frames, Some(2));
    assert!(kinds(&v).contains(&EventKind::PlayerDroppedFrames));
    assert!(kinds(&v).contains(&EventKind::FramesMissingInFile));
    // The player drop is no fault. The hole is one.
    assert!(
        v.faults
            .iter()
            .all(|f| f.kind == FaultKind::FramesMissingInFile)
    );

    s.reset_meters();
    let v = s.file_view();
    assert_eq!(v.tabs.video.player_dropped_frames, 0);
    assert!(!kinds(&v).contains(&EventKind::PlayerDroppedFrames));
    assert_eq!(v.tabs.video.file_missing_frames, Some(2));
    assert_eq!(v.faults, [Fault::at(FaultKind::FramesMissingInFile, 3.0)]);
    let gaps: Vec<_> = v
        .events
        .iter()
        .filter(|e| e.kind == EventKind::FramesMissingInFile)
        .map(|e| (e.start, e.data.frames))
        .collect();
    assert_eq!(gaps, [(3.0, Some(2))]);
}

/// The strip of a file with one more track in the header.
fn media_of(streams: &str) -> MediaInfo {
    parse_ffprobe(&format!(
        r#"{{"streams":[{streams}],"format":{{"format_name":"mov","duration":"10.0"}}}}"#
    ))
    .unwrap()
}

#[test]
fn active_picture_belongs_to_the_track_it_was_measured_on() {
    let second = VIDEO
        .replace("\"index\":0", "\"index\":1")
        .replace("1920", "3840")
        .replace("1080", "2160");
    let m = media_of(&format!("{VIDEO},{second}"));
    let tabs = info::tabs(&info::Facts {
        media: Some(&m),
        crop: Some(anyplay_probe::CropRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }),
        ..info::Facts::default()
    });
    // The step decodes one track, and its picture is full. Track 2 has no bars that were read.
    let bars: Vec<String> = tabs
        .video
        .tracks
        .iter()
        .map(|t| format!("{:?}", t.rows))
        .filter(|rows| rows.contains("RIGHT 1920"))
        .collect();
    assert!(bars.is_empty(), "{bars:?}");
    // Only track 1 has the rows.
    let own = |t: &anyplay_ui::model::VideoTrack| format!("{:?}", t.rows).contains("BARS");
    assert_eq!(
        tabs.video.tracks.iter().map(own).collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn cover_art_is_not_the_picture_of_a_sound_file() {
    use anyplay_ui::model::FactId::{Codec, Duration, FrameRate};
    let cover = r#"{"index":1,"codec_type":"video","codec_name":"png","width":600,"height":600,
     "r_frame_rate":"90000/1","avg_frame_rate":"0/0","disposition":{"attached_pic":1}}"#;
    let sound = AUDIO.replace("\"index\":1", "\"index\":0");
    let m = media_of(&format!("{sound},{cover}"));
    let strip = info::fact_strip(&info::Facts {
        media: Some(&m),
        ..info::Facts::default()
    });
    assert_ne!(strip_text(&strip, FrameRate), "90000 fps");
    assert_ne!(strip_text(&strip, Codec), "PNG");
    assert_eq!(strip_text(&strip, Duration), "00:00:10.0");
}

#[test]
fn field_orders_in_one_frame_read_tff_or_bff() {
    use anyplay_ui::model::FactId::Scan;
    // "tb" and "bt" are fields in one frame, as in ProRes. SPEC 7.9 has two words for them.
    for (tag, want) in [("tb", "INTERLACED TFF"), ("bt", "INTERLACED BFF")] {
        let v = VIDEO.replace("\"level\"", &format!("\"field_order\":\"{tag}\",\"level\""));
        let m = media_of(&v);
        let strip = info::fact_strip(&info::Facts {
            media: Some(&m),
            ..info::Facts::default()
        });
        assert_eq!(strip_text(&strip, Scan), want);
    }
}

#[test]
fn duration_text_does_not_lose_a_tenth() {
    assert_eq!(info::duration_text(10.1), "00:00:10.1");
    assert_eq!(info::duration_text(2.3), "00:00:02.3");
    // Cut, not rounded: the time is not there yet.
    assert_eq!(info::duration_text(9.96), "00:00:09.9");
}

#[test]
fn a_duration_over_one_day_does_not_wrap() {
    use anyplay_ui::model::FactId::Duration;
    let m = parse_ffprobe(&format!(
        r#"{{"streams":[{VIDEO}],"format":{{"format_name":"mov","duration":"90000.0"}}}}"#
    ))
    .unwrap();
    let strip = info::fact_strip(&info::Facts {
        media: Some(&m),
        ..info::Facts::default()
    });
    assert_eq!(strip_text(&strip, Duration), "25:00:00:00");
}

#[test]
fn a_loudness_source_after_a_track_with_no_channels_keeps_its_number() {
    let empty = AUDIO
        .replace("\"channels\":2", "\"channels\":0")
        .replace("\"index\":1", "\"index\":0");
    let m = media_of(&format!("{empty},{AUDIO}"));
    let scan = loudness_scan();
    let tabs = info::tabs(&info::Facts {
        media: Some(&m),
        loudness: Some(&scan),
        ..info::Facts::default()
    });
    assert!(
        tabs.audio.sources[0].source.starts_with("TRACK 2"),
        "{}",
        tabs.audio.sources[0].source
    );
}
