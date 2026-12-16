//! The header probe and the two jobs of ANALYZE FILE (SPEC 4.1, 8). Every child process goes
//! through `anyplay-jobs`. The tools are behind a trait, so tests can count starts and fail them.

use anyplay_jobs::CancelToken;
use anyplay_meters::graph::AudioTrack;
use anyplay_meters::scan::{LoudnessScan, ScanError, ScanOutcome, ScanRequest, run_loudness_scan};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError, scan_packets_range};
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
}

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
                duration_s: job.duration_s,
                pair: job.pair,
                input_args: self.input_args.clone(),
                range: job.range,
            },
            cancel,
            progress,
        )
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

/// The header probe, on its own thread so the picture does not wait for it.
pub struct HeaderProbe {
    rx: Receiver<Result<MediaInfo, ProbeError>>,
    cancel: CancelToken,
    thread: Option<JoinHandle<()>>,
}

impl HeaderProbe {
    pub fn start(tools: Arc<dyn Tools>, file: PathBuf, wake: Option<Wake>) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let thread = std::thread::Builder::new()
            .name("anyplay-header-probe".into())
            .spawn(move || {
                let r = tools.header(&file, &token);
                let _ = tx.send(r);
                if let Some(w) = wake {
                    w();
                }
            })
            .ok();
        Self { rx, cancel, thread }
    }

    pub fn poll(&mut self) -> Option<Result<MediaInfo, ProbeError>> {
        self.rx.try_recv().ok()
    }
}

impl Drop for HeaderProbe {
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
        .filter_map(|t| t.audio())
        .enumerate()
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

impl Measure {
    pub fn start(
        tools: Arc<dyn Tools>,
        file: &Path,
        media: &MediaInfo,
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
        let mut threads = Vec::new();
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
                    let mut g = shared.lock().unwrap();
                    g.packet_running = false;
                    match r {
                        Ok(scan) => {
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

        let tracks = audio_tracks(media);
        if !tracks.is_empty() {
            let job = LoudnessJob {
                file: file.to_path_buf(),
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
