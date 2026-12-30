//! The header probe and the two jobs of ANALYZE FILE (SPEC 4.1, 8). Every child process goes
//! through `anyplay-jobs`. The tools are behind a trait, so tests can count starts and fail them.

use anyplay_jobs::CancelToken;
use anyplay_meters::graph::AudioTrack;
use anyplay_meters::scan::{LoudnessScan, ScanError, ScanOutcome, ScanRequest, run_loudness_scan};
use anyplay_probe::{
    CaptionFormat, CropRect, Cue, MediaInfo, PacketScan, ProbeError, TagSources, parse_bbox,
    read_cues, scan_packets_range,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Asks the window to repaint. Called from the job threads.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug)]
pub struct LoudnessJob {
    pub file: PathBuf,
    pub tracks: Vec<AudioTrack>,
    /// Samples per second of the first track, from the header.
    pub sample_rate: Option<u32>,
    pub duration_s: f64,
    pub pair: Option<(u32, u32)>,
    /// IN and OUT in seconds from the start of the file. `None` reads the whole file.
    pub range: Option<(f64, f64)>,
}

pub trait Tools: Send + Sync {
    fn header(&self, file: &Path, cancel: &CancelToken) -> Result<MediaInfo, ProbeError>;
    fn packets(
        &self,
        file: &Path,
        duration_s: Option<f64>,
        // Start and end in the container's own times, which begin at its start time.
        range: Option<(f64, f64)>,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError>;
    fn loudness(
        &self,
        job: &LoudnessJob,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError>;
    /// The active picture area of a few frames from the middle of the file. `Ok(None)` when the
    /// tool cannot say. The default starts nothing, so a set of tools without ffmpeg needs no code.
    fn crop(
        &self,
        _file: &Path,
        _duration_s: Option<f64>,
        _cancel: &CancelToken,
    ) -> Result<Option<CropRect>, ProbeError> {
        Ok(None)
    }
    /// The color tags of the container and of the first picture, apart. `Ok(None)` when nothing
    /// says. The default starts nothing.
    fn tag_sources(
        &self,
        _file: &Path,
        _cancel: &CancelToken,
    ) -> Result<Option<TagSources>, ProbeError> {
        Ok(None)
    }
    /// The cues of one caption track: `stream` in `file`, or the first one of a sidecar.
    fn cues(
        &self,
        _file: &Path,
        _stream: Option<u32>,
        _format: CaptionFormat,
        _cancel: &CancelToken,
    ) -> Result<Vec<Cue>, ProbeError> {
        Err(ProbeError::ToolNotFound { tried: Vec::new() })
    }
}

/// Frames that `bbox` reads. A few are enough: bars do not change.
const CROP_FRAMES: &str = "30";
/// The step is a side check, so it never holds ANALYZE for long.
const CROP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// ffprobe and ffmpeg of this install.
pub struct RealTools {
    ffprobe: Result<PathBuf, ProbeError>,
    ffmpeg: PathBuf,
    /// Extra ffmpeg input options for the loudness scan. Tests use `-re` to slow it down.
    pub input_args: Vec<std::ffi::OsString>,
}

impl RealTools {
    pub fn locate(setting: Option<PathBuf>) -> Self {
        let ffprobe = anyplay_probe::locate_ffprobe(setting);
        // ffmpeg sits next to ffprobe in the bundled layouts; else the environment, else PATH.
        let name = format!("ffmpeg{}", std::env::consts::EXE_SUFFIX);
        let beside = ffprobe
            .as_ref()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(&name)))
            .filter(|p| p.is_file());
        let ffmpeg = std::env::var_os("ANYPLAY_FFMPEG")
            .map(PathBuf::from)
            .or(beside)
            .unwrap_or_else(|| PathBuf::from(name));
        Self {
            ffprobe,
            ffmpeg,
            input_args: Vec::new(),
        }
    }

    fn ffprobe(&self) -> Result<&Path, ProbeError> {
        self.ffprobe.as_deref().map_err(Clone::clone)
    }
}

impl Tools for RealTools {
    fn header(&self, file: &Path, cancel: &CancelToken) -> Result<MediaInfo, ProbeError> {
        anyplay_probe::probe_header_with(
            self.ffprobe()?,
            file,
            anyplay_probe::HEADER_TIMEOUT,
            cancel,
        )
    }

    fn tag_sources(
        &self,
        file: &Path,
        cancel: &CancelToken,
    ) -> Result<Option<TagSources>, ProbeError> {
        anyplay_probe::read_tag_sources(
            self.ffprobe()?,
            file,
            anyplay_probe::HEADER_TIMEOUT,
            cancel,
        )
    }

    fn packets(
        &self,
        file: &Path,
        duration_s: Option<f64>,
        range: Option<(f64, f64)>,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        scan_packets_range(self.ffprobe()?, file, duration_s, range, cancel, progress)
    }

    fn loudness(
        &self,
        job: &LoudnessJob,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        run_loudness_scan(
            &ScanRequest {
                ffmpeg: self.ffmpeg.clone(),
                file: job.file.clone(),
                tracks: job.tracks.clone(),
                sample_rate: job.sample_rate,
                duration_s: job.duration_s,
                pair: job.pair,
                input_args: self.input_args.clone(),
                range: job.range,
            },
            cancel,
            progress,
        )
    }

    fn cues(
        &self,
        file: &Path,
        stream: Option<u32>,
        format: CaptionFormat,
        cancel: &CancelToken,
    ) -> Result<Vec<Cue>, ProbeError> {
        read_cues(self.ffprobe()?, file, stream, format, cancel)
    }

    fn crop(
        &self,
        file: &Path,
        duration_s: Option<f64>,
        cancel: &CancelToken,
    ) -> Result<Option<CropRect>, ProbeError> {
        let spec = anyplay_jobs::JobSpec::new(&self.ffmpeg, Self::crop_args(file, duration_s))
            .timeout(CROP_TIMEOUT);
        let mut text = String::new();
        let result = anyplay_jobs::run_job(&spec, cancel, |line| {
            text.push_str(line);
            text.push('\n');
        })
        .map_err(|e| ProbeError::Spawn(e.to_string()))?;
        if result.cancelled {
            return Err(ProbeError::Cancelled);
        }
        if !result.status.success() {
            return Err(ProbeError::Failed {
                code: result.status.code(),
                stderr: result.last_stderr,
            });
        }
        Ok(parse_bbox(&text))
    }
}

impl RealTools {
    fn crop_args(file: &Path, duration_s: Option<f64>) -> Vec<std::ffi::OsString> {
        let mut args: Vec<std::ffi::OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error"]
            .map(Into::into)
            .into();
        if let Some(d) = duration_s.filter(|d| *d > 2.0) {
            args.extend(["-ss".into(), format!("{:.3}", d / 2.0).into()]);
        }
        // In the frame that the header gives, so a turned clip has no false bars.
        args.push("-noautorotate".into());
        // The first picture track, without cover art.
        args.extend(["-i".into(), file.into(), "-map".into(), "0:V:0".into()]);
        args.extend(
            [
                "-an",
                "-sn",
                "-dn",
                "-frames:v",
                CROP_FRAMES,
                "-vf",
                // Gray first, so the limit is 8-bit luma at any input depth.
                "format=gray,bbox=min_val=24,metadata=mode=print:file=-",
                "-f",
                "null",
                "-",
            ]
            .map(Into::into),
        );
        args
    }
}

/// A set of tools that start nothing, for a session that has none. Every call fails as if no
/// ffprobe were installed.
pub struct NoTools;

impl Tools for NoTools {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        Err(ProbeError::ToolNotFound { tried: Vec::new() })
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Err(ProbeError::ToolNotFound { tried: Vec::new() })
    }
    fn loudness(
        &self,
        _: &LoudnessJob,
        _: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        Err(ScanError::Failed {
            last_error: Some("ffmpeg not found".into()),
        })
    }
}

/// The one line of reason for MEASUREMENT FAILED: the tool's last error line.
fn probe_reason(e: &ProbeError) -> String {
    match e {
        ProbeError::Failed {
            stderr: Some(s), ..
        } => s.clone(),
        other => other.to_string(),
    }
}

/// A small read of the file on its own thread, so the picture does not wait for it.
pub struct FileRead<T> {
    rx: Receiver<Result<T, ProbeError>>,
    cancel: CancelToken,
    thread: Option<JoinHandle<()>>,
}

pub type HeaderProbe = FileRead<MediaInfo>;
/// The second read of the color tags, for a file that can state them two times.
pub type TagProbe = FileRead<Option<TagSources>>;

impl HeaderProbe {
    pub fn start(tools: Arc<dyn Tools>, file: PathBuf, wake: Option<Wake>) -> Self {
        Self::spawn("anyplay-header-probe", wake, move |c| {
            tools.header(&file, c)
        })
    }
}

impl TagProbe {
    pub fn start(tools: Arc<dyn Tools>, file: PathBuf, wake: Option<Wake>) -> Self {
        Self::spawn("anyplay-tag-probe", wake, move |c| {
            tools.tag_sources(&file, c)
        })
    }
}

impl<T: Send + 'static> FileRead<T> {
    fn spawn(
        name: &str,
        wake: Option<Wake>,
        read: impl FnOnce(&CancelToken) -> Result<T, ProbeError> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = tx.send(read(&token));
                if let Some(w) = wake {
                    w();
                }
            })
            .ok();
        Self { rx, cancel, thread }
    }
}

impl<T> FileRead<T> {
    pub fn poll(&mut self) -> Option<Result<T, ProbeError>> {
        self.rx.try_recv().ok()
    }
}

impl<T> Drop for FileRead<T> {
    fn drop(&mut self) {
        // The child dies on cancel, so the join is short.
        self.cancel.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Default)]
struct Shared {
    packet_percent: f32,
    loudness_percent: f32,
    packets: Option<Result<Arc<PacketScan>, String>>,
    loudness: Option<Result<Arc<LoudnessScan>, String>>,
    active_picture: Option<CropRect>,
    /// A job was started and has not ended.
    packet_running: bool,
    loudness_running: bool,
}

/// What the view reads from a measurement.
#[derive(Clone, Debug, Default)]
pub struct MeasureView {
    /// 0 to 100, of the file duration.
    pub percent: f32,
    pub running: bool,
    pub packets: Option<Arc<PacketScan>>,
    pub loudness: Option<Arc<LoudnessScan>>,
    /// The picture without its letterbox or pillarbox bars. Frame pixels.
    pub active_picture: Option<CropRect>,
    /// The last error line of each job that failed.
    pub errors: Vec<String>,
    /// IN and OUT of an ANALYZE RANGE run, in seconds from the start of the file.
    pub range: Option<(f64, f64)>,
}

/// ANALYZE FILE: the packet scan and, if the file has audio, the loudness scan, as two children
/// at the same time. If one fails the other continues. Dropping it kills both.
pub struct Measure {
    shared: Arc<Mutex<Shared>>,
    cancel: CancelToken,
    threads: Vec<JoinHandle<()>>,
    range: Option<(f64, f64)>,
}

pub fn audio_tracks(media: &MediaInfo) -> Vec<AudioTrack> {
    media
        .audio_tracks()
        // Numbered before the filter, as mpv numbers `aid` and as `TrackFacts::of` counts.
        .enumerate()
        .filter_map(|(i, t)| Some((i, t.audio()?)))
        // A transport stream can have a track whose channels are not known. The graph refuses it.
        .filter(|(_, a)| a.channels > 0)
        .map(|(i, a)| AudioTrack {
            aid: i as u32 + 1,
            channels: a.channels,
            standard_layout: a
                .channel_layout
                .as_deref()
                .is_some_and(|l| !l.is_empty() && !l.starts_with("unknown")),
        })
        .collect()
}

/// The sample rate of the first of `tracks`, which `audio_tracks` numbered.
fn first_rate(media: &MediaInfo, tracks: &[AudioTrack]) -> Option<u32> {
    let n = tracks.first()?.aid as usize - 1;
    media.audio_tracks().nth(n)?.audio()?.sample_rate
}

impl Measure {
    /// ANALYZE over every audio track.
    pub fn start(
        tools: Arc<dyn Tools>,
        file: &Path,
        media: &MediaInfo,
        pair: Option<(u32, u32)>,
        range: Option<(f64, f64)>,
        wake: Option<Wake>,
    ) -> Self {
        let tracks = audio_tracks(media);
        Self::start_on(tools, file, media, tracks, pair, range, wake)
    }

    /// ANALYZE with the loudness scan on `tracks` (the active track, or all of them).
    pub fn start_on(
        tools: Arc<dyn Tools>,
        file: &Path,
        media: &MediaInfo,
        tracks: Vec<AudioTrack>,
        pair: Option<(u32, u32)>,
        range: Option<(f64, f64)>,
        wake: Option<Wake>,
    ) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let cancel = CancelToken::new();
        let duration = media.container.duration_secs;
        // ffprobe seeks in the container's times, ffmpeg in times from the start of the file.
        let base = media.container.start_time_secs.unwrap_or(0.0);
        let packet_range = range.map(|(a, b)| (a + base, b + base));
        let work = range.map_or(duration, |(a, b)| Some(b - a));
        // A range says nothing about the end of the file.
        let whole = range.is_none().then(|| media.clone());
        let mut threads = Vec::new();
        let has_video = media.video_tracks().next().is_some();
        let ping = move |w: &Option<Wake>| {
            if let Some(w) = w {
                w();
            }
        };

        {
            let (tools, shared, cancel, file, wake) = (
                tools.clone(),
                shared.clone(),
                cancel.clone(),
                file.to_path_buf(),
                wake.clone(),
            );
            shared.lock().unwrap().packet_running = true;
            let s2 = shared.clone();
            let w2 = wake.clone();
            if let Ok(t) = std::thread::Builder::new()
                .name("anyplay-packet-scan".into())
                .spawn(move || {
                    let mut progress = |p: u8| {
                        s2.lock().unwrap().packet_percent = f32::from(p);
                        ping(&w2);
                    };
                    let r = tools.packets(&file, work, packet_range, &cancel, &mut progress);
                    // The crop step follows in this thread, so the job count stays. A failure
                    // leaves the area unset: the rest of ANALYZE does not depend on it.
                    let crop = if has_video && !cancel.is_cancelled() {
                        tools.crop(&file, duration, &cancel).ok().flatten()
                    } else {
                        None
                    };
                    let mut g = shared.lock().unwrap();
                    g.packet_running = false;
                    g.active_picture = crop;
                    match r {
                        Ok(mut scan) => {
                            if let Some(media) = &whole {
                                scan.add_cut_ends(media);
                            }
                            g.packet_percent = 100.0;
                            g.packets = Some(Ok(Arc::new(scan)));
                        }
                        Err(ProbeError::Cancelled) => {}
                        Err(e) => g.packets = Some(Err(probe_reason(&e))),
                    }
                    drop(g);
                    ping(&wake);
                })
            {
                threads.push(t);
            }
        }

        if !tracks.is_empty() {
            let job = LoudnessJob {
                file: file.to_path_buf(),
                sample_rate: first_rate(media, &tracks),
                tracks,
                duration_s: work.unwrap_or(0.0),
                pair,
                range,
            };
            shared.lock().unwrap().loudness_running = true;
            let (shared, cancel) = (shared.clone(), cancel.clone());
            let s2 = shared.clone();
            let w2 = wake.clone();
            if let Ok(t) = std::thread::Builder::new()
                .name("anyplay-loudness-scan".into())
                .spawn(move || {
                    let mut progress = |p: f32| {
                        s2.lock().unwrap().loudness_percent = p * 100.0;
                        ping(&w2);
                    };
                    let r = tools.loudness(&job, &cancel, &mut progress);
                    let mut g = shared.lock().unwrap();
                    g.loudness_running = false;
                    match r {
                        Ok(ScanOutcome::Done(scan)) => {
                            g.loudness_percent = 100.0;
                            g.loudness = Some(Ok(Arc::new(scan)));
                        }
                        Ok(ScanOutcome::NoAudio | ScanOutcome::Cancelled) => {}
                        Err(e) => g.loudness = Some(Err(e.to_string())),
                    }
                    drop(g);
                    ping(&wake);
                })
            {
                threads.push(t);
            }
        }
        Self {
            shared,
            cancel,
            threads,
            range,
        }
    }

    /// The jobs that this measurement started: one without audio, two with.
    pub fn job_count(&self) -> usize {
        self.threads.len()
    }

    pub fn view(&self) -> MeasureView {
        let g = self.shared.lock().unwrap();
        // A job that has ended, with a result or an error, counts as all done.
        let part = |running: bool, percent: f32| if running { percent } else { 100.0 };
        let mut parts = vec![part(g.packet_running, g.packet_percent)];
        if g.loudness_running || g.loudness.is_some() {
            parts.push(part(g.loudness_running, g.loudness_percent));
        }
        let mut errors = Vec::new();
        let mut packets = None;
        let mut loudness = None;
        match &g.packets {
            Some(Ok(p)) => packets = Some(p.clone()),
            Some(Err(e)) => errors.push(e.clone()),
            None => {}
        }
        match &g.loudness {
            Some(Ok(l)) => loudness = Some(l.clone()),
            Some(Err(e)) => errors.push(e.clone()),
            None => {}
        }
        MeasureView {
            percent: parts.iter().sum::<f32>() / parts.len() as f32,
            running: g.packet_running || g.loudness_running,
            packets,
            loudness,
            active_picture: g.active_picture,
            errors,
            range: self.range,
        }
    }

    /// CANCEL: both children die, and no result is kept.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl Drop for Measure {
    fn drop(&mut self) {
        self.cancel.cancel();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyplay_probe::{CropRect, parse_ffprobe};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    use std::time::{Duration, Instant};

    /// Header and packets answer at once; the crop step answers with a letterboxed rectangle.
    struct Letterbox;

    impl Tools for Letterbox {
        fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
            Err(ProbeError::Cancelled)
        }
        fn packets(
            &self,
            _: &Path,
            _: Option<f64>,
            _: Option<(f64, f64)>,
            _: &CancelToken,
            _: &mut dyn FnMut(u8),
        ) -> Result<PacketScan, ProbeError> {
            Err(ProbeError::Cancelled)
        }
        fn loudness(
            &self,
            _: &LoudnessJob,
            _: &CancelToken,
            _: &mut dyn FnMut(f32),
        ) -> Result<ScanOutcome, ScanError> {
            Ok(ScanOutcome::Cancelled)
        }
        fn crop(
            &self,
            _: &Path,
            _: Option<f64>,
            _: &CancelToken,
        ) -> Result<Option<CropRect>, ProbeError> {
            Ok(Some(CropRect {
                width: 320,
                height: 136,
                x: 0,
                y: 22,
            }))
        }
    }

    #[test]
    fn analyze_reports_the_active_picture_area() {
        let json = include_str!("../../probe/tests/fixtures/df.json");
        let media = parse_ffprobe(json).unwrap();
        let measure = Measure::start(
            Arc::new(Letterbox),
            Path::new("clip.mov"),
            &media,
            None,
            None,
            None,
        );
        // Dropping joins the jobs, so the result is in when the view is read after the wait.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while measure.view().running && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let crop = measure
            .view()
            .active_picture
            .expect("an active picture area");
        assert_eq!((crop.width, crop.height, crop.x, crop.y), (320, 136, 0, 22));
        // The crop step runs after the packet scan in the same thread: no extra job.
        assert_eq!(measure.job_count(), 1);
    }

    fn media(streams: &str) -> MediaInfo {
        parse_ffprobe(&format!(
            r#"{{"streams":[{streams}],"format":{{"format_name":"mov","duration":"10.0"}}}}"#
        ))
        .unwrap()
    }

    const VIDEO: &str = r#"{"index":0,"codec_type":"video","codec_name":"h264"}"#;
    const AUDIO: &str = r#"{"index":1,"codec_type":"audio","codec_name":"aac","channels":2,"channel_layout":"stereo"}"#;

    #[test]
    fn the_loudness_scan_gets_the_rate_of_its_first_track() {
        let audio = |i: u32, rate: &str| {
            format!(
                r#"{{"index":{i},"codec_type":"audio","codec_name":"pcm_s16le","channels":1{rate}}}"#
            )
        };
        let media = media(
            &[
                audio(0, r#","sample_rate":"8000""#),
                audio(1, r#","sample_rate":"96000""#),
                audio(2, ""),
            ]
            .join(","),
        );
        let tracks = audio_tracks(&media);
        assert_eq!(first_rate(&media, &tracks), Some(8000));
        // The active track alone, as ANALYZE sends it.
        assert_eq!(first_rate(&media, &tracks[1..2]), Some(96_000));
        assert_eq!(first_rate(&media, &tracks[2..]), None);
        assert_eq!(first_rate(&media, &[]), None);
    }

    /// Each job reports some progress, then waits for its gate or for the cancel.
    #[derive(Default)]
    struct Steps {
        packets_gate: AtomicBool,
        loudness_gate: AtomicBool,
        /// Jobs that ended because of the cancel.
        cancelled: AtomicUsize,
    }

    impl Steps {
        fn wait(&self, gate: &AtomicBool, cancel: &CancelToken) {
            let end = Instant::now() + Duration::from_secs(10);
            while !gate.load(SeqCst) && Instant::now() < end {
                if cancel.is_cancelled() {
                    self.cancelled.fetch_add(1, SeqCst);
                    return;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    impl Tools for Steps {
        fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
            Err(ProbeError::Cancelled)
        }
        fn packets(
            &self,
            _: &Path,
            _: Option<f64>,
            _: Option<(f64, f64)>,
            cancel: &CancelToken,
            progress: &mut dyn FnMut(u8),
        ) -> Result<PacketScan, ProbeError> {
            progress(40);
            self.wait(&self.packets_gate, cancel);
            Err(ProbeError::Failed {
                code: Some(1),
                stderr: Some("moov atom not found".into()),
            })
        }
        fn loudness(
            &self,
            _: &LoudnessJob,
            cancel: &CancelToken,
            progress: &mut dyn FnMut(f32),
        ) -> Result<ScanOutcome, ScanError> {
            progress(0.5);
            self.wait(&self.loudness_gate, cancel);
            Err(ScanError::Failed { last_error: None })
        }
    }

    /// ANALYZE with `tools`, and a receiver that gets one message for each wake of the window.
    fn started(tools: &Arc<Steps>) -> (Measure, Receiver<()>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let wake: Wake = Arc::new(move || {
            let _ = tx.lock().unwrap().send(());
        });
        let media = media(&format!("{VIDEO},{AUDIO}"));
        let file = Path::new("clip.mov");
        let m = Measure::start(tools.clone(), file, &media, None, None, Some(wake));
        (m, rx)
    }

    #[test]
    fn progress_is_the_mean_of_both_jobs_and_each_step_wakes_the_window() {
        let tools = Arc::new(Steps::default());
        let (measure, woken) = started(&tools);
        let next = |what: &str| {
            woken
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| panic!("no wake: {what}"));
        };
        next("the progress of one job");
        next("the progress of the other job");
        assert_eq!(measure.view().percent, 45.0);
        assert!(measure.view().running);
        tools.packets_gate.store(true, SeqCst);
        next("the end of the packet scan");
        let v = measure.view();
        assert_eq!(v.percent, 75.0, "a job that ended counts as all done");
        assert!(v.running, "the loudness scan still runs");
        // The line of the tool, not the wording of the error around it.
        assert_eq!(v.errors, ["moov atom not found"]);
        tools.loudness_gate.store(true, SeqCst);
        next("the end of the loudness scan");
        let v = measure.view();
        assert_eq!((v.percent, v.running, v.errors.len()), (100.0, false, 2));
    }

    #[test]
    fn cancel_and_drop_stop_both_jobs() {
        let tools = Arc::new(Steps::default());
        let (measure, woken) = started(&tools);
        measure.cancel();
        // Two steps of progress, then two ends.
        for _ in 0..4 {
            woken.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert!(!measure.view().running);
        assert_eq!(tools.cancelled.load(SeqCst), 2);

        let tools = Arc::new(Steps::default());
        drop(started(&tools).0);
        assert_eq!(tools.cancelled.load(SeqCst), 2, "the drop waits for both");
    }

    #[test]
    fn a_file_with_no_picture_has_no_active_picture_area() {
        let file = Path::new("clip.wav");
        let mut m = Measure::start(Arc::new(Letterbox), file, &media(AUDIO), None, None, None);
        for t in m.threads.drain(..) {
            t.join().unwrap();
        }
        assert_eq!(m.view().active_picture, None);
    }

    #[test]
    fn only_a_named_layout_is_a_standard_layout() {
        let layout = |l: &str| {
            let m = media(&AUDIO.replace("stereo", l));
            audio_tracks(&m)[0].standard_layout
        };
        assert!(layout("stereo"));
        assert!(!layout("unknown"));
        assert!(!layout(""));
    }

    #[test]
    fn the_crop_step_reads_gray_frames_from_the_middle() {
        let args = |d| {
            RealTools::crop_args(Path::new("clip.mov"), d)
                .into_iter()
                .map(|a| a.into_string().unwrap())
                .collect::<Vec<_>>()
        };
        let long = args(Some(10.0));
        // Before the input, so ffmpeg seeks and does not decode up to the middle.
        let at = |name: &str| long.iter().position(|a| a == name).unwrap();
        assert!(at("-ss") < at("-i"), "{long:?}");
        assert_eq!(long[at("-ss") + 1], "5.000");
        assert_eq!(long[at("-i") + 1], "clip.mov");
        assert!(long.iter().any(|a| a.starts_with("format=gray,bbox")));
        for d in [None, Some(1.0)] {
            assert!(!args(d).contains(&"-ss".to_owned()), "{d:?}");
        }
    }
}
