//! Loudness scan job: one ffmpeg run over all audio with the tap's measuring filters, giving whole
//! file values. ffmpeg writes each measuring stage to its own text file, because the text has no
//! source marker and UDP could lose records. The files are parsed after the run and then deleted.

use crate::graph::{
    AudioTrack, EBUR128, GraphError, GraphShape, Monitor, TapGraph, TapTarget, TapTargets,
    build_graph, loudness_source, measure, pan_filter,
};
use crate::model::{CLIP_DB, NO_SIGNAL_DB};
use crate::parse::{LoudnessSource, TapParser};
use anyplay_jobs::{CancelToken, JobSpec, run_job};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Frames of the peak measurement in one second, 100 ms each (SPEC 8). They set the time resolution
/// of clips and keep the text for a long 32 channel file small.
const LEVEL_FRAMES_PER_S: u32 = 10;
/// For a header that gives no sample rate.
const USUAL_SAMPLE_RATE: u32 = 48_000;
/// Clip runs kept. A file that clips all the time would otherwise fill memory.
pub const MAX_CLIP_RUNS: usize = 1000;
/// A longer header length is more likely a broken clock than a recording, and padding to it would
/// keep the scan running long after the sound ends.
const MAX_PAD_S: f64 = 24.0 * 3600.0;
/// FFmpeg 9.1 can stop on this assertion while it pads a track that starts after the end of the
/// range. It is a race between its threads, about 1 run in 7, so the scan runs again.
const PAD_RACE: &str = "Assertion best_input >= 0 failed";
const PAD_RACE_RUNS: u32 = 8;
/// The default length of one frame, until two frames give the real one.
const DEFAULT_FRAME_S: f64 = 0.1;

#[derive(Clone, Debug)]
pub struct ScanRequest {
    pub ffmpeg: PathBuf,
    pub file: PathBuf,
    /// Audio tracks in file order, as the header probe reports them.
    pub tracks: Vec<AudioTrack>,
    /// Samples per second of the first track: `amerge` brings the other tracks to it.
    pub sample_rate: Option<u32>,
    /// Length of the part to read: the header duration, or the range length. It drives the progress
    /// value and the padding of the shorter tracks. Zero or less gives no progress and no padding.
    pub duration_s: f64,
    /// The monitor pair. Its loudness is measured when it is not inside one qualifying track.
    pub pair: Option<(u32, u32)>,
    /// Extra ffmpeg input options. Tests use `-re` to slow a scan down.
    pub input_args: Vec<OsString>,
    /// Start and end in seconds of the file. Only this part is read. Zero start and file end
    /// need no range.
    pub range: Option<(f64, f64)>,
}

/// The input options that make ffmpeg read `range` only: seek, then stop after the length.
pub fn range_input_args(range: (f64, f64)) -> Vec<OsString> {
    vec![
        "-ss".into(),
        format!("{:.6}", range.0).into(),
        "-t".into(),
        format!("{:.6}", (range.1 - range.0).max(0.0)).into(),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelScan {
    /// Highest sample peak of the whole file in dBFS.
    pub peak_db: f32,
    /// False when the peak stays below -90 dBFS for the whole file.
    pub has_signal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceScan {
    pub source: LoudnessSource,
    pub integrated_lufs: f32,
    pub range_lu: f32,
    pub true_peak_dbtp: f32,
}

/// A stretch of consecutive frames with a sample peak at or above -0.1 dBFS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipRun {
    /// Channel from 1.
    pub channel: u32,
    pub start_s: f64,
    pub end_s: f64,
    /// Highest sample peak of the run in dBFS.
    pub peak_db: f32,
}

/// Most points kept in one series. A longer one is thinned to this by taking the highest value of
/// each group, so a short peak stays in the graph.
pub const MAX_SERIES_POINTS: usize = 4000;

/// Values at an even step: value `i` is at `start_s + i * step_s` of the file. A gap is NaN.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub start_s: f64,
    pub step_s: f64,
    pub values: Vec<f32>,
}

impl Series {
    /// The value at `t` seconds of the file, `None` outside the series or in a gap.
    pub fn at(&self, t: f64) -> Option<f32> {
        if self.step_s <= 0.0 || t < self.start_s {
            return None;
        }
        let i = ((t - self.start_s) / self.step_s).floor() as usize;
        self.values.get(i).copied().filter(|v| v.is_finite())
    }

    /// The same series with at most `max` points, each the highest value of its group.
    fn thinned(mut self, max: usize) -> Series {
        if max == 0 || self.values.len() <= max {
            return self;
        }
        let group = self.values.len().div_ceil(max);
        self.values = self
            .values
            .chunks(group)
            .map(|c| {
                c.iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(f32::NAN, f32::max)
            })
            .collect();
        self.step_s *= group as f64;
        self
    }
}

/// The scan over time, for the graphs of SPEC 8.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScanSeries {
    /// Sample peak in dBFS, one series for each channel in the order of `LoudnessScan::channels`.
    pub peaks: Vec<Series>,
    /// Momentary loudness in LUFS for each source. NaN where the window has no energy.
    pub momentary: Vec<(LoudnessSource, Series)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoudnessScan {
    pub series: ScanSeries,
    pub channels: Vec<ChannelScan>,
    pub sources: Vec<SourceScan>,
    pub clips: Vec<ClipRun>,
    /// More clip runs than `MAX_CLIP_RUNS` happened.
    pub clips_truncated: bool,
    pub channels_not_shown: u32,
}

#[derive(Debug, PartialEq)]
pub enum ScanOutcome {
    /// The file has no audio track. No child process ran.
    NoAudio,
    Done(LoudnessScan),
    Cancelled,
}

#[derive(Debug)]
pub enum ScanError {
    Graph(GraphError),
    /// ffmpeg did not start, or a temporary file failed.
    Io(io::Error),
    /// ffmpeg ended with an error. Carries its last line for MEASUREMENT FAILED.
    Failed {
        last_error: Option<String>,
    },
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::Graph(e) => write!(f, "{e}"),
            ScanError::Io(e) => write!(f, "{e}"),
            ScanError::Failed {
                last_error: Some(l),
            } => write!(f, "{l}"),
            ScanError::Failed { last_error: None } => write!(f, "ffmpeg failed"),
        }
    }
}

impl std::error::Error for ScanError {}

impl From<io::Error> for ScanError {
    fn from(e: io::Error) -> Self {
        ScanError::Io(e)
    }
}

/// A directory for the measuring files, removed on every exit path.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> io::Result<Self> {
        static N: AtomicU64 = AtomicU64::new(0);
        loop {
            let dir = std::env::temp_dir().join(format!(
                "anyplay-scan-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&dir) {
                // A crashed process with this number left it.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                made => return made.map(|()| TempDir(dir)),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The ffmpeg filter graph and the files it writes.
struct Plan {
    graph: TapGraph,
    levels_file: PathBuf,
    /// One for each qualifying track, in `graph.sources` order.
    track_files: Vec<(LoudnessSource, PathBuf)>,
    pair_file: Option<PathBuf>,
}

/// The filters that put each track at its time and pad it to `duration_s`. The padding is always
/// finite: with no usable length there is none, and the merge ends with the shortest track.
fn align_filters(duration_s: f64) -> String {
    let mut f = String::from("aresample=async=1:first_pts=0");
    if duration_s > 0.0 && duration_s <= MAX_PAD_S {
        f.push_str(&format!(",apad=whole_dur={duration_s:.6}"));
    }
    f
}

fn plan(req: &ScanRequest, dir: &Path) -> Result<Plan, ScanError> {
    let levels_file = dir.join("levels.txt");
    let targets = TapTargets {
        levels: TapTarget::Path(levels_file.to_string_lossy().into_owned()),
        tracks: (0..req.tracks.len())
            .map(|i| {
                TapTarget::Path(
                    dir.join(format!("track{i}.txt"))
                        .to_string_lossy()
                        .into_owned(),
                )
            })
            .collect(),
    };
    let channels: u32 = req.tracks.iter().map(|t| t.channels).sum::<u32>().min(32);

    let pair_file = req
        .pair
        .filter(|&p| loudness_source(p, &req.tracks) == LoudnessSource::Pair)
        .map(|_| dir.join("pair.txt"));
    let pair_branch = match (&pair_file, req.pair) {
        (Some(f), Some(pair)) => {
            let monitor = Monitor::with_pair(pair.0, pair.1, channels);
            let target = TapTarget::Path(f.to_string_lossy().into_owned());
            Some(format!(
                "{},{}",
                pan_filter(&monitor, channels),
                measure(EBUR128, &target)
            ))
        }
        _ => None,
    };

    let rate = req.sample_rate.filter(|r| *r >= LEVEL_FRAMES_PER_S);
    let level_samples = rate.unwrap_or(USUAL_SAMPLE_RATE) / LEVEL_FRAMES_PER_S;
    let levels = |target: &TapTarget| {
        format!(
            "asetnsamples=n={level_samples}:p=0,{}",
            measure(
                "astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none",
                target
            )
        )
    };
    let shape = GraphShape {
        pad: |t| format!("[0:a:{}]", t.aid - 1),
        levels: &levels,
        pair_branch,
        align: Some(align_filters(req.duration_s)),
    };
    let graph = build_graph(&req.tracks, &targets, &shape).map_err(ScanError::Graph)?;
    let track_files = graph
        .sources
        .iter()
        .map(|s| {
            (
                LoudnessSource::Track(s.track as u8),
                dir.join(format!("track{}.txt", s.track)),
            )
        })
        .collect();
    Ok(Plan {
        graph,
        levels_file,
        track_files,
        pair_file,
    })
}

/// Runs the scan. `progress` gets 0.0 to 1.0 on the calling thread. The child is dead when this
/// returns, whatever the result.
pub fn run_loudness_scan(
    req: &ScanRequest,
    cancel: &CancelToken,
    mut progress: impl FnMut(f32),
) -> Result<ScanOutcome, ScanError> {
    if req.tracks.is_empty() {
        return Ok(ScanOutcome::NoAudio);
    }
    let dir = TempDir::new()?;
    let plan = plan(req, &dir.0)?;

    let mut args: Vec<OsString> = [
        "-nostdin",
        "-hide_banner",
        "-v",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
    ]
    .map(OsString::from)
    .into();
    args.extend(req.input_args.iter().cloned());
    if let Some(range) = req.range {
        args.extend(range_input_args(range));
    }
    args.push("-i".into());
    args.push(req.file.clone().into_os_string());
    args.extend([
        "-filter_complex".into(),
        plan.graph.lavfi_complex.clone().into(),
    ]);
    args.extend(["-map", "[ao]", "-f", "null", "-"].map(OsString::from));

    let spec = JobSpec::new(&req.ffmpeg, args);
    let mut reached = 0.0f32;
    let mut run = || {
        run_job(&spec, cancel, |line| {
            if let Some(us) = line
                .strip_prefix("out_time_us=")
                .and_then(|v| v.trim().parse::<i64>().ok())
                && req.duration_s > 0.0
            {
                // A second run does not move the progress back.
                reached = reached.max(((us as f64 / 1e6) / req.duration_s).clamp(0.0, 1.0) as f32);
                progress(reached);
            }
        })
    };
    let mut result = run()?;
    for _ in 1..PAD_RACE_RUNS {
        let raced = result
            .last_stderr
            .as_deref()
            .is_some_and(|l| l.contains(PAD_RACE));
        if result.cancelled || result.success() || !raced {
            break;
        }
        result = run()?;
    }
    if result.cancelled {
        return Ok(ScanOutcome::Cancelled);
    }
    if !result.success() {
        return Err(ScanError::Failed {
            last_error: result.last_stderr,
        });
    }
    progress(1.0);

    let (channels, mut clips, clips_truncated) = read_levels(&plan.levels_file)?;
    // ffmpeg restarts the times at zero after the seek. The marks use file times.
    if let Some((start, _)) = req.range {
        for c in &mut clips {
            c.start_s += start;
            c.end_s += start;
        }
    }
    let mut sources = Vec::new();
    for (source, file) in plan.track_files.iter().cloned().chain(
        plan.pair_file
            .iter()
            .map(|f| (LoudnessSource::Pair, f.clone())),
    ) {
        if let Some(s) = read_loudness(&file, source)? {
            sources.push(s);
        }
    }
    let mut series = ScanSeries {
        peaks: read_peak_series(&plan.levels_file)?,
        momentary: Vec::new(),
    };
    for (source, file) in plan.track_files.iter().cloned().chain(
        plan.pair_file
            .iter()
            .map(|f| (LoudnessSource::Pair, f.clone())),
    ) {
        let m = read_momentary(&file, source)?;
        if !m.values.is_empty() {
            series.momentary.push((source, m));
        }
    }
    // ffmpeg restarts the times at zero after the seek.
    if let Some((start, _)) = req.range {
        for s in series
            .peaks
            .iter_mut()
            .chain(series.momentary.iter_mut().map(|(_, s)| s))
        {
            s.start_s += start;
        }
    }
    Ok(ScanOutcome::Done(LoudnessScan {
        series,
        channels,
        sources,
        clips,
        clips_truncated,
        channels_not_shown: plan.graph.channels_not_shown,
    }))
}

/// Feeds a file to a parser in chunks, so a long scan never sits in memory.
fn parse_file(
    path: &Path,
    source: Option<LoudnessSource>,
    mut on_frame: impl FnMut(&crate::parse::TapFrame),
) -> io::Result<()> {
    let mut parser = source.map_or_else(TapParser::new, TapParser::for_source);
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        parser.feed(&buf[..n], &mut on_frame);
    }
    parser.finish(&mut on_frame);
    Ok(())
}

#[derive(Clone, Copy)]
struct Open {
    start: f64,
    last_frame: u64,
    last_pts: f64,
    peak_db: f32,
}

fn read_levels(path: &Path) -> io::Result<(Vec<ChannelScan>, Vec<ClipRun>, bool)> {
    let mut peaks: Vec<f32> = Vec::new();
    let mut open: Vec<Option<Open>> = Vec::new();
    let mut clips = Vec::new();
    let mut truncated = false;
    let mut prev: Option<(u64, f64)> = None;
    let mut frame_s = DEFAULT_FRAME_S;
    let mut last_end = 0.0;

    let mut close = |clips: &mut Vec<ClipRun>, ch: usize, o: Open, end: f64| {
        if clips.len() >= MAX_CLIP_RUNS {
            truncated = true;
        } else {
            clips.push(ClipRun {
                channel: ch as u32 + 1,
                start_s: o.start,
                end_s: end,
                peak_db: o.peak_db,
            });
        }
    };

    parse_file(path, None, |f| {
        // Only neighbours give the frame length. A lost frame would double it.
        if let Some((n, p)) = prev
            && f.frame == n + 1
            && f.pts_time > p
        {
            frame_s = f.pts_time - p;
        }
        prev = Some((f.frame, f.pts_time));
        last_end = f.pts_time + frame_s;
        let levels = f.channels();
        if levels.len() > peaks.len() {
            peaks.resize(levels.len(), f32::NEG_INFINITY);
            open.resize(levels.len(), None);
        }
        for (ch, l) in levels.iter().enumerate() {
            peaks[ch] = peaks[ch].max(l.peak_db);
            let clipping = l.peak_db >= CLIP_DB;
            match (open[ch], clipping) {
                (Some(o), true) if f.frame == o.last_frame + 1 => {
                    open[ch] = Some(Open {
                        last_frame: f.frame,
                        last_pts: f.pts_time,
                        peak_db: o.peak_db.max(l.peak_db),
                        ..o
                    });
                }
                (Some(o), true) => {
                    // A gap in the frame counter: the old run ended where its last frame ended.
                    close(&mut clips, ch, o, o.last_pts + frame_s);
                    open[ch] = Some(Open {
                        start: f.pts_time,
                        last_frame: f.frame,
                        last_pts: f.pts_time,
                        peak_db: l.peak_db,
                    });
                }
                (Some(o), false) => {
                    close(&mut clips, ch, o, f.pts_time);
                    open[ch] = None;
                }
                (None, true) => {
                    open[ch] = Some(Open {
                        start: f.pts_time,
                        last_frame: f.frame,
                        last_pts: f.pts_time,
                        peak_db: l.peak_db,
                    });
                }
                (None, false) => {}
            }
        }
    })?;
    for (ch, o) in open.iter().enumerate() {
        if let Some(o) = *o {
            close(&mut clips, ch, o, last_end);
        }
    }
    clips.sort_by(|a, b| {
        a.start_s
            .total_cmp(&b.start_s)
            .then(a.channel.cmp(&b.channel))
    });
    let channels = peaks
        .into_iter()
        .map(|p| ChannelScan {
            peak_db: p,
            has_signal: p >= NO_SIGNAL_DB,
        })
        .collect();
    Ok((channels, clips, truncated))
}

/// Steps with no value between the last frame and this one: lost records, or a hole in the times.
fn missing_steps(f: &crate::parse::TapFrame, last: u64, last_pts: f64, step: f64) -> u64 {
    const MOST: f64 = 864_000.0;
    let by_time = ((f.pts_time - last_pts) / step).round() - 1.0;
    f.frame
        .saturating_sub(last + 1)
        .max(by_time.clamp(0.0, MOST) as u64)
}

/// The sample peak of each channel in each frame of the levels file.
fn read_peak_series(path: &Path) -> io::Result<Vec<Series>> {
    let mut cols: Vec<Vec<f32>> = Vec::new();
    let mut known = false;
    let mut prev: Option<(u64, f64)> = None;
    let mut first = None;
    let mut step = DEFAULT_FRAME_S;
    parse_file(path, None, |f| {
        if let Some((n, p)) = prev
            && f.frame == n + 1
            && f.pts_time > p
            && (!known || f.pts_time - p < 1.5 * step)
        {
            known = true;
            step = f.pts_time - p;
        }
        let gap = prev.map_or(0, |(n, p)| missing_steps(f, n, p, step));
        prev = Some((f.frame, f.pts_time));
        first.get_or_insert(f.pts_time);
        let levels = f.channels();
        if levels.len() > cols.len() {
            let have = cols.first().map_or(0, Vec::len);
            cols.resize(levels.len(), vec![f32::NAN; have]);
        }
        for (ch, col) in cols.iter_mut().enumerate() {
            col.extend(std::iter::repeat_n(f32::NAN, gap as usize));
            col.push(levels.get(ch).map_or(f32::NAN, |l| l.peak_db));
        }
    })?;
    let start_s = first.unwrap_or(0.0);
    Ok(cols
        .into_iter()
        .map(|values| {
            Series {
                start_s,
                step_s: step,
                values,
            }
            .thinned(MAX_SERIES_POINTS)
        })
        .collect())
}

/// The momentary loudness of one source in each frame of its file.
fn read_momentary(path: &Path, source: LoudnessSource) -> io::Result<Series> {
    let mut out = Series {
        step_s: DEFAULT_FRAME_S,
        ..Series::default()
    };
    let mut known = false;
    let mut prev: Option<(u64, f64)> = None;
    let mut first = true;
    parse_file(path, Some(source), |f| {
        let Some(l) = f.loudness else { return };
        if let Some((n, p)) = prev
            && f.frame == n + 1
            && f.pts_time > p
            && (!known || f.pts_time - p < 1.5 * out.step_s)
        {
            known = true;
            out.step_s = f.pts_time - p;
        }
        let gap = prev.map_or(0, |(n, p)| missing_steps(f, n, p, out.step_s));
        prev = Some((f.frame, f.pts_time));
        if first {
            out.start_s = f.pts_time;
            first = false;
        }
        out.values
            .extend(std::iter::repeat_n(f32::NAN, gap as usize));
        out.values
            .push(crate::parse::window_reading(l.momentary_lufs).unwrap_or(f32::NAN));
    })?;
    Ok(out.thinned(MAX_SERIES_POINTS))
}

fn read_loudness(path: &Path, source: LoudnessSource) -> io::Result<Option<SourceScan>> {
    let mut last = None;
    parse_file(path, Some(source), |f| {
        if let Some(l) = f.loudness {
            last = Some(l);
        }
    })?;
    Ok(last.map(|l| SourceScan {
        source,
        integrated_lufs: l.integrated_lufs,
        range_lu: l.range_lu,
        true_peak_dbtp: l.true_peak_dbtp,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyplay_jobs::live_children;
    use std::sync::{Mutex, MutexGuard};

    /// Tests that count children or temporary directories cannot overlap.
    fn serial() -> MutexGuard<'static, ()> {
        static L: Mutex<()> = Mutex::new(());
        L.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn mono(aid: u32) -> AudioTrack {
        AudioTrack {
            aid,
            channels: 1,
            standard_layout: false,
        }
    }

    fn request(ffmpeg: &str, tracks: Vec<AudioTrack>) -> ScanRequest {
        ScanRequest {
            ffmpeg: ffmpeg.into(),
            file: "in.mov".into(),
            tracks,
            sample_rate: Some(48_000),
            duration_s: 10.0,
            pair: None,
            input_args: vec![],
            range: None,
        }
    }

    fn scan_dirs() -> usize {
        let prefix = format!("anyplay-scan-{}-", std::process::id());
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&prefix)
            })
            .count()
    }

    fn write_levels(name: &str, text: &str) -> PathBuf {
        let dir = TempDir::new().unwrap();
        let path = dir.0.join(name);
        std::fs::write(&path, text).unwrap();
        // Keep the directory alive for the caller by leaking the guard's path only.
        std::mem::forget(dir);
        path
    }

    fn rec(n: u64, peaks: &[&str]) -> String {
        let mut s = format!(
            "frame:{n}    pts:{}       pts_time:{}\n",
            n * 4800,
            n as f64 * 0.1
        );
        for (i, p) in peaks.iter().enumerate() {
            s += &format!("lavfi.astats.{}.Peak_level={p}\n", i + 1);
        }
        s
    }

    #[test]
    fn series_keep_file_time_across_a_gap() {
        // write_levels adds a scan directory that scan_no_audio counts.
        let _lock = serial();
        // Frames 5, 6 and 9, so the records of 0.7 s and 0.8 s are lost.
        let level = |n: u64| {
            format!(
                "frame:{n} pts:0 pts_time:{}\nlavfi.astats.1.Peak_level=-{n}\n",
                n as f64 / 10.0
            )
        };
        let levels = write_levels("gap.txt", &(level(5) + &level(6) + &level(9)));
        let peaks = read_peak_series(&levels).unwrap();
        let loud = |n: u64| {
            format!(
                "frame:{n} pts:0 pts_time:{}\nlavfi.r128.M=-{n}\n",
                n as f64 / 10.0
            )
        };
        let text = write_levels("gap-m.txt", &(loud(5) + &loud(6) + &loud(9)));
        let momentary = read_momentary(&text, LoudnessSource::Pair).unwrap();
        for f in [&levels, &text] {
            std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        }
        for s in [&peaks[0], &momentary] {
            assert_eq!(s.at(0.45), None, "before the first record");
            assert_eq!(s.at(0.55), Some(-5.0));
            assert_eq!(s.at(0.65), Some(-6.0));
            assert_eq!(s.at(0.85), None, "lost records");
            assert_eq!(s.at(0.95), Some(-9.0));
        }
    }

    #[test]
    fn scan_returns_a_peak_and_loudness_time_series() {
        // write_levels adds a scan directory that scan_no_audio counts.
        let _lock = serial();
        let text = [
            rec(0, &["-20.0", "-30.0"]),
            rec(1, &["-10.0", "-inf"]),
            rec(2, &["-6.0", "-25.0"]),
        ]
        .concat();
        let path = write_levels("levels.txt", &text);
        let peaks = read_peak_series(&path).unwrap();
        assert_eq!(peaks.len(), 2, "one series for each channel");
        assert_eq!(peaks[0].values, vec![-20.0, -10.0, -6.0]);
        assert!((peaks[0].step_s - 0.1).abs() < 1e-9);
        assert_eq!(peaks[0].at(0.15), Some(-10.0));
        assert_eq!(peaks[0].at(5.0), None);

        let text = "frame:0 pts:0 pts_time:0\nlavfi.r128.M=-120.691\nlavfi.r128.I=-70.0\n\
                    frame:1 pts:0 pts_time:0.1\nlavfi.r128.M=-23.5\nlavfi.r128.I=-23.5\n";
        let path = write_levels("track0.txt", text);
        let m = read_momentary(&path, LoudnessSource::Track(0)).unwrap();
        assert_eq!(m.values.len(), 2);
        assert!(m.values[0].is_nan(), "an empty window is a gap");
        assert_eq!(m.values[1], -23.5);
    }

    #[test]
    fn series_thin_to_the_limit_and_keep_the_highest_value() {
        let s = Series {
            start_s: 0.0,
            step_s: 0.1,
            values: (0..10).map(|i| if i == 4 { 5.0 } else { 0.0 }).collect(),
        }
        .thinned(5);
        assert_eq!(s.values, vec![0.0, 0.0, 5.0, 0.0, 0.0]);
        assert!((s.step_s - 0.2).abs() < 1e-9);
    }

    #[test]
    fn a_folder_from_a_crash_does_not_stop_the_scan() {
        let _lock = serial();
        // The names that the next folders would get.
        let next = TempDir::new().unwrap();
        let name = next.0.to_string_lossy().into_owned();
        let (stem, n) = name.rsplit_once('-').unwrap();
        let n: u64 = n.parse().unwrap();
        let left: Vec<PathBuf> = (1..=3)
            .map(|i| format!("{stem}-{}", n + i).into())
            .collect();
        for d in &left {
            std::fs::create_dir(d).unwrap();
        }
        let made = TempDir::new();
        for d in &left {
            std::fs::remove_dir(d).unwrap();
        }
        assert_eq!(made.unwrap().0, PathBuf::from(format!("{stem}-{}", n + 4)));
    }

    #[test]
    fn scan_no_audio() {
        let _lock = serial();
        let before = scan_dirs();
        let out = run_loudness_scan(
            &request("/nonexistent/ffmpeg", vec![]),
            &CancelToken::new(),
            |_| panic!("no progress without a child"),
        )
        .unwrap();
        assert_eq!(out, ScanOutcome::NoAudio);
        assert_eq!(live_children(), 0);
        assert_eq!(scan_dirs(), before);
    }

    #[test]
    fn scan_plan_uses_ffmpeg_pads_and_per_source_files() {
        let _lock = serial();
        let dir = TempDir::new().unwrap();
        let mut req = request(
            "ffmpeg",
            vec![
                AudioTrack {
                    aid: 1,
                    channels: 2,
                    standard_layout: true,
                },
                mono(2),
                mono(3),
            ],
        );
        req.pair = Some((3, 4));
        let p = plan(&req, &dir.0).unwrap();
        let g = &p.graph.lavfi_complex;
        assert!(
            g.starts_with("[0:a:0]asplit[a1][b1];[b1]ebur128=metadata=1:peak=true,"),
            "{g}"
        );
        assert!(g.contains("[0:a:1]pan=FL|c0=c0[m2];"), "{g}");
        // The loudness stage of a track is before the padding.
        assert!(g.contains("[a1]aresample=async=1:first_pts=0,apad=whole_dur=10.000000,channelmap=map=0|1:channel_layout=0x3[e1];"), "{g}");
        assert!(g.contains("[m2]aresample=async=1:first_pts=0,apad=whole_dur=10.000000,channelmap=map=0:channel_layout=0x1[e2];"), "{g}");
        assert!(g.contains("[e1][e2][e3]amerge=inputs=3,asetpts=N/SR/TB,asplit=3[ao][t][p];[p]pan=stereo|c0=c2|c1=c3,ebur128"), "{g}");
        assert!(g.contains("[t]asetnsamples=n=4800:p=0,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none,"), "{g}");
        assert!(g.ends_with(",anullsink"));
        assert_eq!(p.track_files.len(), 1);
        assert_eq!(p.track_files[0].0, LoudnessSource::Track(0));
        assert!(p.pair_file.is_some());
        // A pair inside the stereo track needs no pair branch.
        req.pair = Some((1, 2));
        let p = plan(&req, &dir.0).unwrap();
        assert!(p.pair_file.is_none());
        assert!(!p.graph.lavfi_complex.contains("asplit=3"));
    }

    #[test]
    fn scan_level_frames_are_100_ms_at_each_rate() {
        let _lock = serial();
        let dir = TempDir::new().unwrap();
        for (rate, samples) in [
            (Some(8_000), 800),
            (Some(44_100), 4410),
            (Some(48_000), 4800),
            (Some(192_000), 19_200),
            (None, 4800),
            (Some(0), 4800),
        ] {
            let mut req = request("ffmpeg", vec![mono(1)]);
            req.sample_rate = rate;
            let g = plan(&req, &dir.0).unwrap().graph.lavfi_complex;
            let want = format!("[t]asetnsamples=n={samples}:p=0,");
            assert!(g.contains(&want), "{rate:?}: {g}");
        }
    }

    #[test]
    fn scan_pads_only_a_merge_and_never_without_end() {
        let _lock = serial();
        let dir = TempDir::new().unwrap();
        let graph = |tracks: Vec<AudioTrack>, duration_s: f64| {
            let mut req = request("ffmpeg", tracks);
            req.duration_s = duration_s;
            plan(&req, &dir.0).unwrap().graph.lavfi_complex
        };
        let one = graph(vec![mono(1)], 10.0);
        assert!(one.starts_with("[0:a:0]asplit[ao][t];"), "{one}");
        for unknown in [0.0, -1.0, f64::NAN, f64::INFINITY, MAX_PAD_S + 1.0] {
            let g = graph(vec![mono(1), mono(2)], unknown);
            assert!(!g.contains("apad"), "{unknown}: {g}");
            assert!(g.contains("first_pts=0"), "{g}");
        }
        // Channels past 32 are cut before the padding.
        let wide = AudioTrack {
            aid: 2,
            channels: 40,
            standard_layout: false,
        };
        let g = graph(vec![mono(1), wide], 10.0);
        assert!(g.contains("[t2]aresample="), "{g}");
        assert!(g.contains(":channel_layout=0x7fffffff[e2];"), "{g}");
    }

    #[test]
    fn scan_clip_runs_are_merged_and_timed() {
        let _lock = serial();
        // Channel 1 clips in frames 2 and 3, and again in frame 6. Channel 2 clips at the end.
        let mut t = String::new();
        t += &rec(0, &["-6", "-6"]);
        t += &rec(1, &["-0.2", "-6"]);
        t += &rec(2, &["0.000000", "-6"]);
        t += &rec(3, &["-0.1", "-6"]);
        t += &rec(4, &["-3", "-6"]);
        t += &rec(5, &["-3", "-6"]);
        t += &rec(6, &["0", "-inf"]);
        t += &rec(7, &["-3", "0"]);
        let path = write_levels("levels.txt", &t);
        let (channels, clips, truncated) = read_levels(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(!truncated);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].peak_db, 0.0);
        assert!(channels.iter().all(|c| c.has_signal));
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert_eq!(clips.len(), 3, "{clips:?}");
        assert!(
            clips[0].channel == 1 && close(clips[0].start_s, 0.2) && close(clips[0].end_s, 0.4)
        );
        assert!(
            clips[1].channel == 1 && close(clips[1].start_s, 0.6) && close(clips[1].end_s, 0.7)
        );
        // The last run ends one frame after its last frame.
        assert!(
            clips[2].channel == 2 && close(clips[2].start_s, 0.7) && close(clips[2].end_s, 0.8)
        );
    }

    #[test]
    fn scan_clip_run_keeps_its_highest_peak() {
        let _lock = serial();
        let mut t = rec(0, &["-0.05"]);
        t += &rec(1, &["-0.02"]);
        t += &rec(2, &["-0.08"]);
        t += &rec(3, &["-6"]);
        t += &rec(4, &["-0.09"]);
        let path = write_levels("levels.txt", &t);
        let (_, clips, _) = read_levels(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!(clips.len(), 2, "{clips:?}");
        assert!((clips[0].peak_db + 0.02).abs() < 1e-6, "{clips:?}");
        assert!((clips[1].peak_db + 0.09).abs() < 1e-6, "{clips:?}");
    }

    #[test]
    fn scan_clip_run_splits_at_a_lost_frame() {
        let _lock = serial();
        let mut t = rec(0, &["0"]);
        t += &rec(1, &["0"]);
        t += &rec(5, &["0"]);
        let path = write_levels("levels.txt", &t);
        let (_, clips, _) = read_levels(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!(clips.len(), 2);
        assert!((clips[0].end_s - 0.2).abs() < 1e-9);
    }

    #[test]
    fn scan_clip_runs_are_capped() {
        let _lock = serial();
        let mut t = String::new();
        for n in 0..(MAX_CLIP_RUNS as u64 * 2 + 10) {
            t += &rec(n, &[if n % 2 == 0 { "0" } else { "-6" }]);
        }
        let path = write_levels("levels.txt", &t);
        let (_, clips, truncated) = read_levels(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!(clips.len(), MAX_CLIP_RUNS);
        assert!(truncated);
    }

    #[test]
    fn scan_silent_channel_and_empty_file() {
        let _lock = serial();
        let path = write_levels(
            "levels.txt",
            &(rec(0, &["-91", "-inf", "-90"]) + &rec(1, &["-95", "-inf", "-89.9"])),
        );
        let (channels, clips, _) = read_levels(&path).unwrap();
        assert_eq!(
            channels.iter().map(|c| c.has_signal).collect::<Vec<_>>(),
            vec![false, false, true]
        );
        assert!(clips.is_empty());
        std::fs::write(&path, "").unwrap();
        let (channels, clips, _) = read_levels(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(channels.is_empty() && clips.is_empty());
    }

    #[test]
    fn scan_loudness_takes_the_last_record() {
        let _lock = serial();
        let text = "frame:0 pts:0 pts_time:0\nlavfi.r128.I=-70.0\nlavfi.r128.LRA=0.0\n\
                    frame:1 pts:0 pts_time:0.1\nlavfi.r128.I=-20.1\nlavfi.r128.LRA=1.5\nlavfi.r128.true_peak=0.1\n";
        let path = write_levels("t.txt", text);
        let s = read_loudness(&path, LoudnessSource::Pair).unwrap().unwrap();
        assert_eq!(s.integrated_lufs, -20.1);
        assert_eq!(s.range_lu, 1.5);
        assert!((s.true_peak_dbtp + 20.0).abs() < 1e-4);
        std::fs::write(&path, "").unwrap();
        assert_eq!(read_loudness(&path, LoudnessSource::Pair).unwrap(), None);
        assert!(read_loudness(&path.with_file_name("missing.txt"), LoudnessSource::Pair).is_err());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn scan_spawn_failure_is_an_error_and_cleans_up() {
        let _lock = serial();
        let before = scan_dirs();
        let err = run_loudness_scan(
            &request("/nonexistent/ffmpeg", vec![mono(1)]),
            &CancelToken::new(),
            |_| {},
        )
        .unwrap_err();
        assert!(matches!(err, ScanError::Io(_)), "{err}");
        assert_eq!(scan_dirs(), before);
        assert_eq!(live_children(), 0);
    }

    #[cfg(unix)]
    fn script(body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let p = dir.0.join("fake-ffmpeg.sh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::mem::forget(dir);
        p
    }

    #[cfg(unix)]
    #[test]
    fn scan_ffmpeg_failure_reports_last_error_line() {
        let _lock = serial();
        let before = scan_dirs();
        let f = script(
            "echo out_time_us=2500000; echo 'first' >&2; echo 'Invalid data found' >&2; exit 1",
        );
        let mut seen = vec![];
        let err = run_loudness_scan(
            &request(f.to_str().unwrap(), vec![mono(1)]),
            &CancelToken::new(),
            |p| seen.push(p),
        )
        .unwrap_err();
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        match err {
            ScanError::Failed { last_error } => {
                assert_eq!(last_error.as_deref(), Some("Invalid data found"))
            }
            e => panic!("{e}"),
        }
        assert_eq!(seen, vec![0.25]);
        assert_eq!(scan_dirs(), before);
        assert_eq!(live_children(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn scan_runs_again_only_after_the_padding_race() {
        let _lock = serial();
        for (error, runs) in [
            (PAD_RACE, PAD_RACE_RUNS as usize),
            ("Invalid data found", 1),
        ] {
            let f = script(&format!(
                "echo run >> \"$0.runs\"; echo '{error}' >&2; exit 134"
            ));
            let out = run_loudness_scan(
                &request(f.to_str().unwrap(), vec![mono(1)]),
                &CancelToken::new(),
                |_| {},
            );
            assert!(matches!(out, Err(ScanError::Failed { .. })));
            let count = std::fs::read_to_string(format!("{}.runs", f.display())).unwrap();
            std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
            assert_eq!(count.lines().count(), runs, "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn scan_cancel_kills_the_child_quickly() {
        let _lock = serial();
        let before = scan_dirs();
        let f = script("while true; do echo out_time_us=1000; sleep 0.05; done");
        let cancel = CancelToken::new();
        let mut at = None;
        let out = run_loudness_scan(
            &request(f.to_str().unwrap(), vec![mono(1)]),
            &cancel,
            |_| {
                if at.is_none() {
                    at = Some(std::time::Instant::now());
                    cancel.cancel();
                }
            },
        )
        .unwrap();
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        assert_eq!(out, ScanOutcome::Cancelled);
        assert!(at.unwrap().elapsed() < std::time::Duration::from_millis(200));
        assert_eq!(scan_dirs(), before);
        assert_eq!(live_children(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn scan_success_without_output_files_is_an_io_error() {
        let _lock = serial();
        // ffmpeg exited 0 but wrote no measuring file: that is a failed scan, not an empty result.
        let f = script("exit 0");
        let err = run_loudness_scan(
            &request(f.to_str().unwrap(), vec![mono(1)]),
            &CancelToken::new(),
            |_| {},
        )
        .unwrap_err();
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        assert!(matches!(err, ScanError::Io(_)), "{err}");
    }
}
