//! Packet scan: ffprobe lists every packet header with no decode, and this module turns the
//! list into the bit rate graph, keyframe interval, exact frame count, frame times and VFR fact.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

use anyplay_jobs::{CancelToken, JobSpec, run_job};

use crate::model::MediaInfo;
use crate::run::ProbeError;

/// Order matters: `parse_packet_line` reads the CSV columns in this order.
const PACKET_FIELDS: &str =
    "codec_type,stream_index,pts_time,dts_time,duration_time,size,pos,flags";
const FIELD_COUNT: usize = 8;
/// The codec of each track. ffprobe prints these lines after the packets.
const STREAM_FIELDS: &str = "index,codec_name";
/// mov_text marks the gap between cues with an empty sample: a 2-byte length of zero. In other
/// codecs a packet of this size is a short cue, such as "No".
const EMPTY_CUE_BYTES: u64 = 2;

/// Two frame gaps count as the same when they differ by less than this plus 1% of the usual gap.
/// Matroska keeps milliseconds, so a constant 30000/1001 rate alternates between 33 and 34 ms.
const CFR_TOLERANCE_SECS: f64 = 0.0015;
const CFR_TOLERANCE_FRACTION: f64 = 0.01;
/// A frame time lookup treats a time this close below a frame as that frame.
const LOOKUP_EPSILON_SECS: f64 = 1e-6;
/// A gap above this multiple of the usual frame gap is a hole, not jitter.
const GAP_FACTOR: f64 = 1.5;
/// A hole this far from a whole number of frames, as a fraction of a frame, is not whole.
const WHOLE_FRAME_FRACTION: f64 = 0.2;
/// More holes than this fraction of the gaps is a pattern of the track (pulldown, VFR), not a cut.
const GAP_MAX_FRACTION: f64 = 0.1;
/// Tolerance at both ends of a range (timestamp rounding): a packet this close before the start
/// belongs to it, one this close before the end is the frame at the end and does not.
const RANGE_EPSILON_SECS: f64 = 1e-6;
/// The bit rate graph holds one value for each second, so a damaged time must not set its length.
/// Seven days is longer than any recording.
const MAX_GRAPH_SECS: usize = 7 * 24 * 60 * 60;
/// ffprobe stops at the first packet of any track at or after the end of the interval. Frame
/// reorder and interleaving put packets of the range after that one, so it reads on for this
/// long. The scanner drops what lies outside.
const RANGE_READ_ON_SECS: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanKind {
    Video,
    Audio,
    Subtitle,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PacketLine {
    pub kind: ScanKind,
    pub stream_index: u32,
    pub pts_secs: Option<f64>,
    pub dts_secs: Option<f64>,
    pub duration_secs: Option<f64>,
    pub size: u64,
    pub pos: Option<u64>,
    pub keyframe: bool,
    pub corrupt: bool,
    /// Outside the edit list: the decoder needs it, and its frame does not show.
    pub discard: bool,
}

fn optional_secs(field: &str) -> Option<f64> {
    field.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// ffprobe 6.1 ends the line of a packet that has side data with a comma.
fn without_last_comma(line: &str) -> &str {
    let line = line.trim();
    line.strip_suffix(',').unwrap_or(line)
}

/// A line with the `STREAM_FIELDS` columns. A packet line never starts with a number. ffprobe
/// leaves the codec out when it does not know it.
fn parse_stream_line(line: &str) -> Option<(u32, Option<&str>)> {
    let line = without_last_comma(line);
    let (index, codec) = line.split_once(',').unwrap_or((line, ""));
    Some((index.parse().ok()?, Some(codec).filter(|c| !c.is_empty())))
}

/// One line of `ffprobe -of csv=p=0` with the `PACKET_FIELDS` columns. `None` for any other line.
pub fn parse_packet_line(line: &str) -> Option<PacketLine> {
    let f: Vec<&str> = without_last_comma(line).split(',').collect();
    if f.len() != FIELD_COUNT {
        return None;
    }
    let kind = match f[0] {
        "video" => ScanKind::Video,
        "audio" => ScanKind::Audio,
        "subtitle" => ScanKind::Subtitle,
        "data" | "attachment" => ScanKind::Other,
        _ => return None,
    };
    Some(PacketLine {
        kind,
        stream_index: f[1].parse().ok()?,
        pts_secs: optional_secs(f[2]),
        dts_secs: optional_secs(f[3]),
        duration_secs: optional_secs(f[4]),
        size: f[5].parse().ok()?,
        pos: f[6].parse().ok(),
        keyframe: f[7].contains('K'),
        corrupt: f[7].contains('C'),
        discard: f[7].contains('D'),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRateType {
    Constant,
    Variable,
}

/// Frames between keyframes in decode order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyframeInterval {
    pub min: u64,
    /// The most common gap. The smaller one wins a tie.
    pub usual: u64,
    pub max: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BitrateStats {
    pub min_bps: f64,
    pub mean_bps: f64,
    pub max_bps: f64,
}

/// A hole in the video times of a track: frames the recording lacks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameGap {
    /// Time of the first missing frame, in seconds.
    pub time: f64,
    /// Frames that should lie in the hole.
    pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoScan {
    /// Packets that are not marked corrupt.
    pub frame_count: u64,
    /// Presentation times in seconds, sorted. 8 bytes for each frame.
    pub frame_times: Vec<f64>,
    pub keyframes: u64,
    /// `None` with fewer than two keyframes.
    pub keyframe_interval: Option<KeyframeInterval>,
    /// `None` with fewer than three timed frames.
    pub frame_rate_type: Option<FrameRateType>,
    /// Packets that have no time at all, so they are not in `frame_times`.
    pub untimed_frames: u64,
    /// Holes in a track that is constant apart from them, and the one of `add_cut_ends`.
    pub gaps: Vec<FrameGap>,
}

impl VideoScan {
    /// Frames missing in all holes.
    pub fn missing_frames(&self) -> u64 {
        self.gaps.iter().map(|g| g.missing).sum()
    }
}

/// The cues of a caption track: each subtitle packet is one cue, a bitmap one too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CueScan {
    pub count: u64,
    /// Start of the first and of the last cue, in the container's seconds. `None` with no cues.
    pub first_secs: Option<f64>,
    pub last_secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackScan {
    pub stream_index: u32,
    pub kind: ScanKind,
    pub packets: u64,
    pub corrupt_packets: u64,
    pub bytes: u64,
    /// Bits of packet data for each second, counted from the first packet of the track.
    pub bits_per_second: Vec<u64>,
    pub bitrate: Option<BitrateStats>,
    pub video: Option<VideoScan>,
    /// Only for a subtitle track.
    pub cues: Option<CueScan>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PacketScan {
    pub tracks: Vec<TrackScan>,
    /// Lines that did not parse. They are skipped.
    pub bad_lines: u64,
    /// Of all tracks together, from the first packet of the file to the end of its last.
    pub mean_bps: Option<f64>,
}

impl PacketScan {
    pub fn track(&self, stream_index: u32) -> Option<&TrackScan> {
        self.tracks.iter().find(|t| t.stream_index == stream_index)
    }

    pub fn video_tracks(&self) -> impl Iterator<Item = &TrackScan> {
        self.tracks.iter().filter(|t| t.kind == ScanKind::Video)
    }

    /// Adds a hole at the end of each video track whose media ends before the header says, as in
    /// a file that was cut in a copy. Only for a scan of the whole file.
    pub fn add_cut_ends(&mut self, media: &MediaInfo) {
        let start = media.container.start_time_secs.unwrap_or(0.0);
        for t in &mut self.tracks {
            let header = media.tracks.iter().find(|h| h.index == t.stream_index);
            // Matroska and MXF have no frame count: their duration can be that of a longer audio track.
            if let Some(header) = header
                && let (Some(frames), Some(secs)) = (header.nb_frames, header.duration_secs)
                && let Some(v) = &mut t.video
                && let Some(gap) = cut_end(
                    &v.frame_times,
                    start + secs,
                    frames.saturating_sub(t.packets),
                )
            {
                v.gaps.push(gap);
            }
        }
    }
}

#[derive(Default)]
struct TrackState {
    kind: Option<ScanKind>,
    packets: u64,
    corrupt: u64,
    bytes: u64,
    origin: Option<f64>,
    buckets: Vec<u64>,
    first_secs: f64,
    last_end_secs: f64,
    frame_times: Vec<f64>,
    frames: u64,
    untimed: u64,
    keyframes: u64,
    since_keyframe: Option<u64>,
    gaps: BTreeMap<u64, u64>,
    cues: Cues,
    /// Subtitle packets of 1 to `EMPTY_CUE_BYTES` bytes. They are cues unless the codec is mov_text.
    short_cues: Cues,
    codec: Option<String>,
}

#[derive(Default, Clone, Copy)]
struct Cues {
    count: u64,
    starts: Option<(f64, f64)>,
}

impl Cues {
    fn add(&mut self, count: u64, starts: Option<(f64, f64)>) {
        self.count += count;
        self.starts = match (self.starts, starts) {
            (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
            (a, b) => a.or(b),
        };
    }
}

/// Feeds packet lines in file order. `finish` makes the result.
pub struct PacketScanner {
    tracks: BTreeMap<u32, TrackState>,
    bad_lines: u64,
    file_len: u64,
    furthest_pos: u64,
    furthest_secs: f64,
    duration_secs: Option<f64>,
    /// Seconds, in the container's own times. A scan of a range counts progress from its start
    /// and drops packets outside it: ffprobe seeks to the key frame before the start.
    range: Option<(f64, f64)>,
}

impl PacketScanner {
    /// `file_len` and `duration_secs` only drive `progress`.
    pub fn new(file_len: u64, duration_secs: Option<f64>) -> Self {
        Self {
            tracks: BTreeMap::new(),
            bad_lines: 0,
            file_len,
            furthest_pos: 0,
            furthest_secs: 0.0,
            duration_secs,
            range: None,
        }
    }

    /// A scanner of IN to OUT only. Progress runs by time over the range length.
    pub fn for_range(start_secs: f64, end_secs: f64) -> Self {
        let mut s = Self::new(0, Some(end_secs - start_secs));
        s.range = Some((start_secs, end_secs));
        s
    }

    pub fn push_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        if let Some((index, codec)) = parse_stream_line(line) {
            if let Some(st) = self.tracks.get_mut(&index) {
                st.codec = codec.map(str::to_owned);
            }
            return;
        }
        match parse_packet_line(line) {
            Some(p) => self.push(&p),
            None => self.bad_lines += 1,
        }
    }

    fn push(&mut self, p: &PacketLine) {
        if let Some((start, end)) = self.range
            && let Some(t) = p.pts_secs.or(p.dts_secs)
            && (t < start - RANGE_EPSILON_SECS || t >= end - RANGE_EPSILON_SECS)
        {
            return;
        }
        if let Some(pos) = p.pos {
            self.furthest_pos = self.furthest_pos.max(pos);
        }
        // Decode time is steady and starts the graph. Presentation time can lead it.
        let when = p.dts_secs.or(p.pts_secs);
        if let Some(t) = when {
            self.furthest_secs = self.furthest_secs.max(t);
        }
        let st = self.tracks.entry(p.stream_index).or_default();
        st.kind = Some(p.kind);
        st.packets += 1;
        if p.corrupt {
            st.corrupt += 1;
        }
        st.bytes += p.size;
        if let Some(t) = when {
            let origin = *st.origin.get_or_insert_with(|| {
                st.first_secs = t;
                t
            });
            st.first_secs = st.first_secs.min(t);
            let second = (t - origin).max(0.0) as usize;
            // The bytes of a packet past the limit count, its time does not.
            if second < MAX_GRAPH_SECS {
                st.last_end_secs = st.last_end_secs.max(t + p.duration_secs.unwrap_or(0.0));
                if st.buckets.len() <= second {
                    st.buckets.resize(second + 1, 0);
                }
                st.buckets[second] += p.size * 8;
            }
        } else if st.buckets.is_empty() {
            st.buckets.push(0);
        }
        if p.kind == ScanKind::Subtitle && !p.corrupt && p.size > 0 {
            let cues = if p.size > EMPTY_CUE_BYTES {
                &mut st.cues
            } else {
                &mut st.short_cues
            };
            cues.add(1, p.pts_secs.or(p.dts_secs).map(|t| (t, t)));
        }
        if p.kind == ScanKind::Video {
            if p.keyframe {
                st.keyframes += 1;
                if let Some(n) = st.since_keyframe {
                    *st.gaps.entry(n).or_default() += 1;
                }
                st.since_keyframe = Some(0);
            }
            if let Some(n) = &mut st.since_keyframe {
                *n += 1;
            }
            if !p.corrupt && !p.discard {
                st.frames += 1;
                // AVI has no presentation times, and its decode times are in display order.
                match p.pts_secs.or(p.dts_secs) {
                    Some(t) => st.frame_times.push(t),
                    None => st.untimed += 1,
                }
            }
        }
    }

    /// 0 to 99 while lines arrive. Uses the file offset of the packets, or their time when the
    /// container has no offsets.
    pub fn progress(&self) -> u8 {
        let by_pos = (self.file_len > 0 && self.furthest_pos > 0)
            .then(|| self.furthest_pos as f64 / self.file_len as f64);
        let from = self.range.map_or(0.0, |(start, _)| start);
        let by_time = self
            .duration_secs
            .filter(|d| *d > 0.0)
            .map(|d| (self.furthest_secs - from) / d);
        let f = by_pos.or(by_time).unwrap_or(0.0);
        (f * 100.0).clamp(0.0, 99.0) as u8
    }

    pub fn finish(self) -> PacketScan {
        let timed = || self.tracks.values().filter(|t| t.origin.is_some());
        let first = timed().map(|t| t.first_secs).fold(f64::INFINITY, f64::min);
        let end = timed()
            .map(|t| t.last_end_secs)
            .fold(f64::NEG_INFINITY, f64::max);
        let bits = 8 * self.tracks.values().map(|t| t.bytes).sum::<u64>();
        let mean_bps = (end > first).then(|| bits as f64 / (end - first));
        let tracks = self
            .tracks
            .into_iter()
            .map(|(stream_index, st)| finish_track(stream_index, st))
            .collect();
        PacketScan {
            tracks,
            bad_lines: self.bad_lines,
            mean_bps,
        }
    }
}

fn finish_track(stream_index: u32, mut st: TrackState) -> TrackScan {
    let kind = st.kind.unwrap_or(ScanKind::Other);
    let bits: u64 = st.bytes * 8;
    let span = st.last_end_secs - st.first_secs;
    // The last second is usually partial, so it does not set the minimum or maximum. A track with
    // no full second has only its mean.
    let full = &st.buckets[..st.buckets.len().saturating_sub(1)];
    let bitrate = (!st.buckets.is_empty() && span > 0.0).then(|| {
        let mean_bps = bits as f64 / span;
        BitrateStats {
            min_bps: full.iter().min().map_or(mean_bps, |b| *b as f64),
            mean_bps,
            max_bps: full.iter().max().map_or(mean_bps, |b| *b as f64),
        }
    });
    let video = (kind == ScanKind::Video).then(|| {
        st.frame_times.sort_by(f64::total_cmp);
        let keyframe_interval = (!st.gaps.is_empty()).then(|| {
            let (&usual, _) = st
                .gaps
                .iter()
                .max_by_key(|(gap, count)| (**count, std::cmp::Reverse(**gap)))
                .unwrap();
            KeyframeInterval {
                min: *st.gaps.keys().next().unwrap(),
                usual,
                max: *st.gaps.keys().next_back().unwrap(),
            }
        });
        let gaps = frame_gaps(&st.frame_times);
        VideoScan {
            frame_count: st.frames,
            // A hole does not make a constant track variable.
            frame_rate_type: if gaps.is_empty() {
                frame_rate_type(&st.frame_times)
            } else {
                Some(FrameRateType::Constant)
            },
            gaps,
            frame_times: st.frame_times,
            keyframes: st.keyframes,
            keyframe_interval,
            untimed_frames: st.untimed,
        }
    });
    if st.codec.as_deref().is_some_and(|c| c != "mov_text") {
        st.cues.add(st.short_cues.count, st.short_cues.starts);
    }
    let cues = (kind == ScanKind::Subtitle).then(|| CueScan {
        count: st.cues.count,
        first_secs: st.cues.starts.map(|c| c.0),
        last_secs: st.cues.starts.map(|c| c.1),
    });
    TrackScan {
        stream_index,
        kind,
        packets: st.packets,
        corrupt_packets: st.corrupt,
        bytes: st.bytes,
        bits_per_second: st.buckets,
        bitrate,
        video,
        cues,
    }
}

/// CONSTANT when every gap between sorted frame times matches the usual gap.
pub fn frame_rate_type(sorted_times: &[f64]) -> Option<FrameRateType> {
    if sorted_times.len() < 3 {
        return None;
    }
    let mut gaps: Vec<f64> = sorted_times.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps[gaps.len() / 2];
    let tolerance = CFR_TOLERANCE_SECS + CFR_TOLERANCE_FRACTION * usual;
    Some(if gaps.iter().all(|g| (g - usual).abs() <= tolerance) {
        FrameRateType::Constant
    } else {
        FrameRateType::Variable
    })
}

/// The holes in a CFR track: each gap above `GAP_FACTOR` times the usual gap that is a whole
/// number of usual gaps. A track with any other uneven gap, or with holes in more than a tenth of
/// its gaps, is VFR, so it has no holes.
pub fn frame_gaps(sorted_times: &[f64]) -> Vec<FrameGap> {
    if sorted_times.len() < 3 {
        return Vec::new();
    }
    let mut sorted: Vec<f64> = sorted_times.windows(2).map(|w| w[1] - w[0]).collect();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    if median <= 0.0 {
        return Vec::new();
    }
    let tolerance = CFR_TOLERANCE_SECS + CFR_TOLERANCE_FRACTION * median;
    // The median is a rounded gap (33 or 34 ms for 29.97 in Matroska). The mean of the regular
    // gaps is the real one, and its error does not grow over a long hole as the median's does.
    let regular = sorted.iter().filter(|g| (*g - median).abs() <= tolerance);
    let (sum, count) = regular.fold((0.0, 0.0), |(s, n), g| (s + g, n + 1.0));
    let usual = sum / count;
    let mut gaps = Vec::new();
    for (w, g) in sorted_times
        .windows(2)
        .zip(sorted_times.windows(2).map(|w| w[1] - w[0]))
    {
        if (g - usual).abs() <= tolerance {
            continue;
        }
        let n = (g / usual).round();
        // What is left of the rounding error of the mean adds up over the hole.
        let whole = (tolerance + n * CFR_TOLERANCE_SECS / count).min(usual * WHOLE_FRAME_FRACTION);
        if g <= GAP_FACTOR * usual || (g - n * usual).abs() > whole {
            return Vec::new();
        }
        gaps.push(FrameGap {
            time: w[0] + usual,
            missing: n as u64 - 1,
        });
    }
    // A regular run of long gaps is how a VFR track looks, not a damaged recording.
    if gaps.len() as f64 > GAP_MAX_FRACTION * (sorted_times.len() - 1) as f64 {
        return Vec::new();
    }
    gaps
}

/// The hole from the last frame to `end_secs`. `fewer` is the number of frames that the header has
/// and the file does not. An edit list can leave out frames too, so the time must agree.
fn cut_end(sorted_times: &[f64], end_secs: f64, fewer: u64) -> Option<FrameGap> {
    let (first, last) = (*sorted_times.first()?, *sorted_times.last()?);
    let usual = (last - first) / (sorted_times.len() - 1) as f64;
    // With one frame `usual` is not a number.
    if usual.is_nan() || usual <= 0.0 {
        return None;
    }
    let by_time = ((end_secs - last) / usual).round() as u64;
    let missing = by_time.saturating_sub(1).min(fewer);
    (missing > 0).then_some(FrameGap {
        time: last + usual,
        missing,
    })
}

/// Index from 0 of the frame on screen at `secs`: the last frame at or before that time.
/// Times before the first frame give 0. `sorted_times` is `VideoScan::frame_times`.
pub fn frame_number_at(sorted_times: &[f64], secs: f64) -> Option<usize> {
    if sorted_times.is_empty() || secs.is_nan() {
        return None;
    }
    let after = sorted_times.partition_point(|t| *t <= secs + LOOKUP_EPSILON_SECS);
    Some(after.saturating_sub(1))
}

/// Reads every packet header of `file`. `duration_secs` is the container duration from the
/// header probe, used for progress when the container has no packet offsets.
///
/// `on_progress` gets 0 at the start, each rise of the percentage, and 100 at the end.
/// A cancelled scan returns `Err(Cancelled)` and no partial result.
pub fn scan_packets(
    ffprobe: &Path,
    file: &Path,
    duration_secs: Option<f64>,
    cancel: &CancelToken,
    on_progress: impl FnMut(u8),
) -> Result<PacketScan, ProbeError> {
    scan_packets_range(ffprobe, file, duration_secs, None, cancel, on_progress)
}

/// The `-read_intervals` value for a range: `START%END`, in the container's own times, with the
/// end moved by `RANGE_READ_ON_SECS`.
pub fn read_interval(start_secs: f64, end_secs: f64) -> String {
    format!("{start_secs:.6}%{:.6}", end_secs + RANGE_READ_ON_SECS)
}

/// The ffprobe arguments of a packet scan.
pub fn packet_args(file: &Path, range: Option<(f64, f64)>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-v", "error", "-show_entries"].map(OsString::from).into();
    args.push(format!("packet={PACKET_FIELDS}:stream={STREAM_FIELDS}").into());
    args.extend(["-of", "csv=p=0"].map(OsString::from));
    if let Some((start, end)) = range {
        args.extend(["-read_intervals".into(), read_interval(start, end).into()]);
    }
    args.push("-i".into());
    args.push(file.as_os_str().to_owned());
    args
}

/// As `scan_packets`, but with `range` (start and end in the container's times) ffprobe reads
/// only that interval and the progress counts over its length.
pub fn scan_packets_range(
    ffprobe: &Path,
    file: &Path,
    duration_secs: Option<f64>,
    range: Option<(f64, f64)>,
    cancel: &CancelToken,
    mut on_progress: impl FnMut(u8),
) -> Result<PacketScan, ProbeError> {
    let meta = std::fs::metadata(file).map_err(|_| ProbeError::FileNotFound(file.to_path_buf()))?;
    let spec = JobSpec::new(ffprobe, packet_args(file, range));

    let mut scanner = match range {
        Some((start, end)) => PacketScanner::for_range(start, end),
        None => PacketScanner::new(meta.len(), duration_secs),
    };
    let mut shown = 0u8;
    on_progress(0);
    let result = run_job(&spec, cancel, |line| {
        scanner.push_line(line);
        let p = scanner.progress();
        if p > shown {
            shown = p;
            on_progress(p);
        }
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
    on_progress(100);
    Ok(scanner.finish())
}
