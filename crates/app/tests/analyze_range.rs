//! ANALYZE RANGE at the session level: what the tools get, and what the results leave alone.

use anyplay_app::app::view_model;
use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::transport::TransportState;
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ChannelScan, LoudnessScan, ScanError, ScanOutcome};
use anyplay_probe::{
    BitrateStats, FrameRateType, MediaInfo, PacketScan, ProbeError, ScanKind, TrackScan, VideoScan,
    parse_ffprobe,
};
use anyplay_ui::action::Action;
use anyplay_ui::model::Job;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn media(start_time: f64) -> MediaInfo {
    parse_ffprobe(&format!(
        r#"{{"streams":[
        {{"index":0,"codec_type":"video","codec_name":"h264","width":1920,"height":1080,
          "pix_fmt":"yuv420p","r_frame_rate":"25/1","avg_frame_rate":"25/1"}},
        {{"index":1,"codec_type":"audio","codec_name":"pcm_s24le","sample_rate":"48000",
          "channels":2,"channel_layout":"stereo"}}],
        "format":{{"format_name":"mov","duration":"100.0","start_time":"{start_time}",
          "size":"6250000"}}}}"#
    ))
    .unwrap()
}

/// Remembers what each tool was asked to read.
struct Recorder {
    media: MediaInfo,
    packet_ranges: Mutex<Vec<Option<(f64, f64)>>>,
    loudness_ranges: Mutex<Vec<Option<(f64, f64)>>>,
    packet_durations: Mutex<Vec<Option<f64>>>,
}

impl Recorder {
    fn new(start_time: f64) -> Arc<Self> {
        Arc::new(Self {
            media: media(start_time),
            packet_ranges: Mutex::default(),
            loudness_ranges: Mutex::default(),
            packet_durations: Mutex::default(),
        })
    }
}

fn scan(frames: u64, kind: FrameRateType) -> PacketScan {
    PacketScan {
        tracks: vec![TrackScan {
            stream_index: 0,
            kind: ScanKind::Video,
            packets: frames,
            corrupt_packets: 0,
            bytes: frames * 1000,
            bits_per_second: vec![8000; (frames / 25).max(1) as usize],
            bitrate: Some(BitrateStats {
                min_bps: 1.0,
                mean_bps: 2.0,
                max_bps: 3.0,
            }),
            video: Some(VideoScan {
                frame_count: frames,
                frame_times: (0..frames).map(|i| i as f64 / 25.0).collect(),
                keyframes: 1,
                keyframe_interval: None,
                frame_rate_type: Some(kind),
                untimed_frames: 0,
                gaps: Vec::new(),
            }),
            cues: None,
        }],
        bad_lines: 0,
        mean_bps: Some(2.0),
    }
}

impl Tools for Recorder {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        Ok(self.media.clone())
    }

    fn packets(
        &self,
        _: &Path,
        duration: Option<f64>,
        range: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        self.packet_durations.lock().unwrap().push(duration);
        self.packet_ranges.lock().unwrap().push(range);
        // A range holds a part of the file, and its frames run at an uneven rate.
        Ok(match range {
            Some(_) => scan(50, FrameRateType::Variable),
            None => scan(2500, FrameRateType::Constant),
        })
    }

    fn loudness(
        &self,
        job: &LoudnessJob,
        _: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        self.loudness_ranges.lock().unwrap().push(job.range);
        Ok(ScanOutcome::Done(LoudnessScan {
            channels: vec![ChannelScan {
                peak_db: -3.0,
                has_signal: true,
            }],
            sources: Vec::new(),
            clips: Vec::new(),
            clips_truncated: false,
            channels_not_shown: 0,
            series: Default::default(),
        }))
    }
}

struct Fake;

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        vec![PlayerEvent::FirstFrame]
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn transport(&self) -> TransportState {
        TransportState {
            duration: 100.0,
            ..TransportState::default()
        }
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn opened(tools: Arc<Recorder>) -> Session {
    let mut s = Session::with_tools(
        Box::new(|| Ok(Box::new(Fake) as Box<dyn Player>)),
        tools,
        None,
    );
    let file: PathBuf =
        std::env::temp_dir().join(format!("anyplay-range-job-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    s.open(&file);
    let end = Instant::now() + Duration::from_secs(5);
    while s.media().is_none() {
        s.poll();
        assert!(Instant::now() < end, "timed out waiting for the probe");
        std::thread::sleep(Duration::from_millis(5));
    }
    s
}

fn finished(s: &mut Session) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        s.poll();
        if !matches!(s.file_view().job, Job::Running { .. }) {
            // The job can end between the poll and this check. One poll more applies its results.
            s.poll();
            return;
        }
        assert!(Instant::now() < end, "timed out waiting for the jobs");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn set_range(s: &mut Session) {
    s.range_action(&Action::SetIn(20.0));
    s.range_action(&Action::SetOut(50.0));
}

#[test]
fn range_job_passes_in_and_out_to_the_tool() {
    // The container starts at 1 s: ffprobe seeks in container times, ffmpeg in file times.
    let tools = Recorder::new(1.0);
    let mut s = opened(tools.clone());
    set_range(&mut s);
    s.measure_range();
    assert_eq!(s.measure_job_count(), 2);
    finished(&mut s);
    assert_eq!(*tools.packet_ranges.lock().unwrap(), [Some((21.0, 51.0))]);
    assert_eq!(*tools.loudness_ranges.lock().unwrap(), [Some((20.0, 50.0))]);
    // The progress counts over the range, not the file.
    assert_eq!(*tools.packet_durations.lock().unwrap(), [Some(30.0)]);

    // ANALYZE FILE still reads everything.
    s.measure_file();
    finished(&mut s);
    assert_eq!(tools.packet_ranges.lock().unwrap()[1], None);
    assert_eq!(tools.loudness_ranges.lock().unwrap()[1], None);
}

#[test]
fn range_with_no_in_or_out_reads_to_the_file_edge() {
    let tools = Recorder::new(0.0);
    let mut s = opened(tools.clone());
    s.range_action(&Action::SetOut(40.0));
    s.measure_range();
    finished(&mut s);
    assert_eq!(*tools.packet_ranges.lock().unwrap(), [Some((0.0, 40.0))]);
}

#[test]
fn analyze_range_with_no_range_starts_nothing() {
    let tools = Recorder::new(0.0);
    let mut s = opened(tools.clone());
    s.measure_range();
    assert_eq!(s.measure_job_count(), 0);
}

#[test]
fn range_results_name_the_range() {
    let mut s = opened(Recorder::new(0.0));
    set_range(&mut s);
    s.measure_range();
    finished(&mut s);
    let vm = view_model(&mut s, false);
    assert_eq!(vm.analyzed_range, Some((20.0, 50.0)));
    assert!(vm.tabs.file.measured.is_some());
    s.measure_file();
    finished(&mut s);
    assert_eq!(view_model(&mut s, false).analyzed_range, None);
}

#[test]
fn range_analysis_keeps_the_approximate_frame_mark() {
    let mut s = opened(Recorder::new(0.0));
    set_range(&mut s);
    s.measure_range();
    finished(&mut s);
    // One range cannot give the frame times of the whole file, and it must not call the file VFR.
    assert!(s.time.scan_times.is_none());
    assert!(!s.time.vfr);

    // A whole-file result stays after a later range run.
    s.measure_file();
    finished(&mut s);
    let times = s.time.scan_times.clone().expect("whole-file frame times");
    s.measure_range();
    finished(&mut s);
    assert_eq!(s.time.scan_times, Some(times));
    assert!(!s.time.vfr);
}

#[test]
fn range_analysis_does_not_change_the_fact_strip() {
    let mut s = opened(Recorder::new(0.0));
    let before = view_model(&mut s, false).fact_strip;
    set_range(&mut s);
    s.measure_range();
    finished(&mut s);
    assert_eq!(view_model(&mut s, false).fact_strip, before);

    // Control: a whole-file run does change it.
    s.measure_file();
    finished(&mut s);
    assert_ne!(view_model(&mut s, false).fact_strip, before);
}

fn media_file(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(p.exists(), "run `cargo xtask gen-media` first");
    p
}

#[test]
#[ignore = "long"]
fn analyze_range_reads_only_the_range() {
    use anyplay_app::measure::RealTools;
    // 10 s, 25 fps, a stereo sine in the audio track.
    let file = media_file("sine_m20_stereo.mov");
    let mut tools = RealTools::locate(None);
    let cancel = CancelToken::new();
    let info = tools.header(&file, &cancel).expect("header");
    let (start, end) = (2.0, 4.0);

    // Packets: only the frames of the range, in file times.
    let scan = tools
        .packets(&file, Some(2.0), Some((start, end)), &cancel, &mut |_| {})
        .expect("range packet scan");
    let video = scan
        .video_tracks()
        .next()
        .and_then(|t| t.video.as_ref())
        .unwrap();
    assert_eq!(video.frame_count, 50, "2 s at 25 fps");
    assert!(video.frame_times.iter().all(|t| (start..end).contains(t)));
    let whole = tools
        .packets(&file, Some(10.0), None, &cancel, &mut |_| {})
        .unwrap();
    let all = whole
        .video_tracks()
        .next()
        .and_then(|t| t.video.as_ref())
        .unwrap();
    assert_eq!(all.frame_count, 250);

    // Loudness: at real time speed a scan of 2 s takes about 2 s, not the 10 s of the file.
    tools.input_args = vec!["-re".into()];
    let tracks = anyplay_app::measure::audio_tracks(&info);
    let job = LoudnessJob {
        file: file.clone(),
        tracks,
        sample_rate: Some(48_000),
        duration_s: end - start,
        pair: None,
        range: Some((start, end)),
    };
    let t0 = Instant::now();
    let out = tools
        .loudness(&job, &cancel, &mut |_| {})
        .expect("range loudness");
    let took = t0.elapsed();
    assert!(matches!(out, ScanOutcome::Done(_)));
    assert!(
        took < Duration::from_secs(5),
        "took {took:?}, the file is 10 s long"
    );
    assert!(took >= Duration::from_millis(1500), "took {took:?}");
}

#[test]
#[ignore = "long"]
fn range_clips_keep_file_times() {
    use anyplay_app::measure::RealTools;
    let file = media_file("clipped.mov");
    let tools = RealTools::locate(None);
    let cancel = CancelToken::new();
    let info = tools.header(&file, &cancel).expect("header");
    let job = |range| LoudnessJob {
        file: file.clone(),
        tracks: anyplay_app::measure::audio_tracks(&info),
        sample_rate: Some(48_000),
        duration_s: 10.0,
        pair: None,
        range,
    };
    let clips = |range| match tools.loudness(&job(range), &cancel, &mut |_| {}).unwrap() {
        ScanOutcome::Done(s) => s.clips,
        other => panic!("{other:?}"),
    };
    // The file clips from start to end, so a range inside it clips for the whole range, and the
    // times are file times: ffmpeg counts from zero after the seek.
    let found = clips(Some((3.0, 6.0)));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((found[0].start_s - 3.0).abs() < 0.11, "{found:?}");
    assert!((found[0].end_s - 6.0).abs() < 0.11, "{found:?}");
}
