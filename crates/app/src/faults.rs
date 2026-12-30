//! The fault list of SPEC 9 that does not come from the meters: what the header probe, mpv and
//! the jobs say. The meters' own faults come from `audio.rs`. A state with no annunciator (the
//! level above the true-peak limit, HDR tone mapping, VFR) is not in this list.

use anyplay_meters::model::{MeterEvent, MeterEventKind};
use anyplay_meters::scan::LoudnessScan;
use anyplay_meters::targets::{Status, Target};
use anyplay_player::SeekGate;
use anyplay_probe::{FrameGap, MediaInfo, PacketScan, TrackKind};
use anyplay_ui::model::{
    EventData, EventKind, Fault, FaultEvent, FaultKind, Level, LoudnessTargetKind,
    LoudnessTargetView, Mark, Occurrence, Session, ViewModel, group_occurrences,
};

/// The reason for CANNOT PLAY THIS FILE when a video track has no decoder in this build. The
/// format table of `anyplay-probe` lists the codecs that the build decodes: ffprobe names a codec
/// that it cannot, and mpv then plays the sound over a blank picture.
/// Cover art is not a picture of the file, so its codec does not count.
pub fn missing_video_decoder(media: &MediaInfo) -> Option<String> {
    let cover_art = attached_pictures(&media.raw_json);
    let decoders = anyplay_probe::video_codecs();
    let track = media.tracks.iter().find(|t| {
        t.kind == TrackKind::Video
            && !cover_art.contains(&t.index)
            && !t
                .codec_name
                .as_deref()
                .is_some_and(|c| decoders.contains(&c))
    })?;
    Some(match (&track.codec_name, &track.codec_tag) {
        (Some(codec), _) => format!("no decoder for video codec {codec}"),
        (None, Some(tag)) => format!("no decoder for video fourcc {tag}"),
        (None, None) => "no decoder for the video codec".to_string(),
    })
}

/// The reason for CANNOT PLAY THIS FILE when an audio track has no decoder in this build. mpv
/// skips such a track, so the file would play with no sound and no fault.
pub fn missing_audio_decoder(media: &MediaInfo) -> Option<String> {
    let decoders = anyplay_probe::audio_codecs();
    let track = media.tracks.iter().find(|t| {
        t.kind == TrackKind::Audio
            && !t
                .codec_name
                .as_deref()
                .is_some_and(|c| decoders.contains(&c))
    })?;
    Some(match (&track.codec_name, &track.codec_tag) {
        (Some(codec), _) => format!("no decoder for audio codec {codec}"),
        (None, Some(tag)) => format!("no decoder for audio format {tag}"),
        (None, None) => "no decoder for the audio codec".to_string(),
    })
}

/// The reason for CANNOT PLAY THIS FILE when mpv could not start any decoder for a track, as
/// when the libraries next to the app lack one that `decoders.txt` lists. mpv would play on with
/// no picture or no sound.
pub fn decoder_start_failure(prefix: &str, text: &str) -> Option<String> {
    let what = match prefix {
        "vd" => "video",
        "ad" => "audio",
        _ => return None,
    };
    let codec = text
        .strip_prefix("Failed to initialize a decoder for codec '")?
        .split('\'')
        .next()?;
    Some(format!("no decoder for {what} codec {codec}"))
}

/// The first track that the build cannot decode, video before audio.
pub fn missing_decoder(media: &MediaInfo) -> Option<String> {
    missing_video_decoder(media).or_else(|| missing_audio_decoder(media))
}

/// Stream indexes that ffprobe marks `attached_pic`. The probe model does not keep dispositions.
fn attached_pictures(raw_json: &str) -> Vec<u32> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return Vec::new();
    };
    v["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["disposition"]["attached_pic"].as_i64() == Some(1))
        .filter_map(|s| s["index"].as_u64().and_then(|i| u32::try_from(i).ok()))
        .collect()
}

/// A fault that mpv logged during playback.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFault {
    pub kind: PlayerFaultKind,
    /// Playhead seconds when it was seen.
    pub time: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerFaultKind {
    /// The demuxer lost data: the file is damaged, or the share went away.
    Read,
    Decode,
}

/// What `build` reads. One value for each row of SPEC 9 that has a source outside the meters.
#[derive(Default)]
pub struct FaultInputs<'a> {
    /// The header probe failed or timed out.
    pub probe_failed: bool,
    pub color_assumed: bool,
    /// The container and the bitstream have different color tags.
    pub color_conflict: bool,
    /// The picture has a value that the operator put over a color tag.
    pub color_override: bool,
    /// Holes in the video times, from the packet scan. A fact of the file, so RESET keeps them.
    pub file_gaps: &'a [FrameGap],
    pub player_faults: &'a [PlayerFault],
    /// A job exited with an error: its last error line. The line goes to the FILE tab.
    pub measurement_failed: bool,
    /// The probe found an alpha plane that the decoded picture does not have.
    pub alpha_not_decoded: bool,
}

pub fn build(i: &FaultInputs) -> Vec<Fault> {
    let mut out = Vec::new();
    if i.probe_failed {
        out.push(Fault::new(FaultKind::StatsNotAvailable));
    }
    if i.color_assumed {
        out.push(Fault::new(FaultKind::ColorAssumed));
    }
    if i.color_conflict {
        out.push(Fault::new(FaultKind::ColorConflict));
    }
    if i.color_override {
        out.push(Fault::new(FaultKind::ColorOverride));
    }
    // Frames the player dropped are an event for the sidebar only, never a fault of the file.
    if let Some(g) = i.file_gaps.iter().min_by(|a, b| a.time.total_cmp(&b.time)) {
        out.push(Fault::at(FaultKind::FramesMissingInFile, g.time));
    }
    let first = |kind| {
        i.player_faults
            .iter()
            .filter(|f| f.kind == kind)
            .map(|f| f.time)
            .min_by(f64::total_cmp)
    };
    if let Some(t) = first(PlayerFaultKind::Decode) {
        out.push(Fault::at(FaultKind::DecodeError, t));
    }
    if i.player_faults
        .iter()
        .any(|f| f.kind == PlayerFaultKind::Read)
    {
        out.push(Fault::new(FaultKind::CannotReadFile));
    }
    if i.measurement_failed {
        out.push(Fault::new(FaultKind::AnalysisFailed));
    }
    if i.alpha_not_decoded {
        out.push(Fault::new(FaultKind::AlphaNotDecoded));
    }
    out
}

/// Decode errors closer than this join into one range.
const DECODE_JOIN_S: f64 = 0.5;
/// Dropped frames stop being one range after this much playback with no new drop.
const DROP_QUIET_S: f64 = 1.0;
/// A live clip and a scan clip on one channel are the same clip when they are this close.
const SAME_CLIP_S: f64 = 0.25;

/// The event of a meter fault. A silent channel is `None`: silence is normal in many files, so
/// the meter and the AUDIO tab show it and the timeline and the sidebar do not.
pub fn meter_event(e: &MeterEvent) -> Option<FaultEvent> {
    match e.kind {
        MeterEventKind::Clip => Some(FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![e.channel as usize],
                peak_db: Some(e.peak_db),
                frames: (e.frames > 0).then_some(e.frames),
            },
            start: e.start,
            end: e.end,
        }),
        MeterEventKind::NoSignal => None,
    }
}

/// Joins the events that cover the same stretch of the file on the same channels, so a loop or a
/// seek back that plays a fault again does not list it again. The joined range is the union.
pub fn merge_replays(events: impl IntoIterator<Item = FaultEvent>) -> Vec<FaultEvent> {
    let mut sorted: Vec<FaultEvent> = events.into_iter().collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<FaultEvent> = Vec::new();
    for e in sorted {
        // Adjacent ranges stay apart: a lost frame between two runs ends the first one. An open
        // range has no known extent yet, so only the same start joins it.
        let replay = out.iter_mut().rev().find(|o| {
            o.kind == e.kind
                && o.data.channels == e.data.channels
                && (o.start == e.start || o.end.is_some_and(|end| e.start < end))
        });
        match replay {
            Some(o) => {
                o.end = match (o.end, e.end) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
                o.data.peak_db = match (o.data.peak_db, e.data.peak_db) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                // The same frames played twice: the longer pass counts, not the sum.
                o.data.frames = o.data.frames.max(e.data.frames);
            }
            None => out.push(e),
        }
    }
    out
}

/// Decode errors as ranges: each run of errors less than `DECODE_JOIN_S` apart is one event.
/// An error has no duration, so the range ends at its last error and is never open.
pub fn decode_events(faults: &[PlayerFault]) -> Vec<FaultEvent> {
    let mut times: Vec<f64> = faults
        .iter()
        .filter(|f| f.kind == PlayerFaultKind::Decode)
        .map(|f| f.time)
        .collect();
    times.sort_by(f64::total_cmp);
    let mut out: Vec<FaultEvent> = Vec::new();
    for t in times {
        match out.last_mut() {
            Some(e) if t - e.end.unwrap_or(e.start) < DECODE_JOIN_S => {
                e.end = Some(t);
                *e.data.frames.get_or_insert(0) += 1;
            }
            _ => out.push(FaultEvent {
                kind: EventKind::DecodeError,
                data: EventData {
                    frames: Some(1),
                    ..EventData::default()
                },
                start: t,
                end: Some(t),
            }),
        }
    }
    out
}

/// The holes of the packet scan, each at its time with the count of missing frames.
pub fn gap_events(scan: &PacketScan) -> Vec<FaultEvent> {
    video_gaps(scan)
        .into_iter()
        .map(|g| FaultEvent {
            kind: EventKind::FramesMissingInFile,
            data: EventData {
                frames: Some(g.missing),
                ..EventData::default()
            },
            start: g.time,
            end: Some(g.time),
        })
        .collect()
}

/// The holes of every video track, in order of time.
pub fn video_gaps(scan: &PacketScan) -> Vec<FrameGap> {
    let mut gaps: Vec<FrameGap> = scan
        .video_tracks()
        .filter_map(|t| t.video.as_ref())
        .flat_map(|v| v.gaps.iter().copied())
        .collect();
    gaps.sort_by(|a, b| a.time.total_cmp(&b.time));
    gaps
}

/// Frames that the player dropped, as ranges. mpv gives a running total, so the log watches the total rise.
#[derive(Debug, Default)]
pub struct DropLog {
    events: Vec<FaultEvent>,
    total: u64,
    /// Playhead at the last rise of the open range.
    last_rise: f64,
    open: bool,
    gate: SeekGate,
}

impl DropLog {
    /// Like `observe`, but a rise during a seek, or in the settle time after it, is not a drop
    /// event: the total is taken in without a new range. `now` is in seconds.
    pub fn observe_at(&mut self, total: u64, position: f64, seeking: bool, now: f64) {
        self.gate.update(seeking, now);
        if total > 0 && self.gate.closed(now) {
            self.total = self.total.max(total);
            return;
        }
        self.observe(total, position);
    }

    /// `total` is the counter since the last RESET, `position` the playhead in seconds.
    pub fn observe(&mut self, total: u64, position: f64) {
        if total == 0 {
            self.reset();
            return;
        }
        let last = self.events.last_mut().filter(|_| self.open);
        if total > self.total {
            let delta = total - self.total;
            match last {
                Some(e) => {
                    *e.data.frames.get_or_insert(0) += delta;
                }
                None => {
                    self.events.push(FaultEvent {
                        kind: EventKind::PlayerDroppedFrames,
                        data: EventData {
                            frames: Some(delta),
                            ..EventData::default()
                        },
                        start: position,
                        end: None,
                    });
                    self.open = true;
                }
            }
            self.last_rise = position;
        } else if let Some(e) = last
            && (position - self.last_rise >= DROP_QUIET_S || position < self.last_rise)
        {
            e.end = Some(self.last_rise);
            self.open = false;
        }
        self.total = total;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn events(&self) -> &[FaultEvent] {
        &self.events
    }
}

/// One event for each clip run of the loudness scan, with the run's highest peak.
pub fn scan_clip_events(scan: &LoudnessScan) -> Vec<FaultEvent> {
    scan.clips
        .iter()
        .map(|c| FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![c.channel as usize],
                peak_db: Some(c.peak_db),
                ..EventData::default()
            },
            start: c.start_s,
            end: Some(c.end_s),
        })
        .collect()
}

/// The events of the file and of the live meters, in order of start. The scan reads the whole
/// file, so where a live clip and a scan clip are the same one, the scan's event stays.
pub fn join_events(file: Vec<FaultEvent>, live: Vec<FaultEvent>) -> Vec<FaultEvent> {
    let same_clip = |a: &FaultEvent, b: &FaultEvent| {
        a.kind == EventKind::Clip
            && b.kind == EventKind::Clip
            && a.data.channels == b.data.channels
            && a.start <= b.end.unwrap_or(f64::INFINITY) + SAME_CLIP_S
            && b.start <= a.end.unwrap_or(f64::INFINITY) + SAME_CLIP_S
    };
    let kept: Vec<FaultEvent> = live
        .into_iter()
        .filter(|l| !file.iter().any(|f| same_clip(f, l)))
        .collect();
    let mut all = file;
    all.extend(kept);
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    all
}

/// Adds the events that the meter model dropped at its cap to the counts of their entries.
pub fn count_uncounted(occurrences: &mut [Occurrence], uncounted: &[(EventKind, usize, u64)]) {
    for &(kind, channel, n) in uncounted {
        if let Some(o) = occurrences
            .iter_mut()
            .find(|o| o.kind == kind && o.channels == [channel])
        {
            o.count += n as usize;
        }
    }
}

/// The target of the setting in use, as the view shows it, before any reading is checked.
fn target_view(kind: LoudnessTargetKind, t: &Target) -> LoudnessTargetView {
    LoudnessTargetView {
        name: kind.label().to_owned(),
        integrated_lufs: t.integrated_lufs as f32,
        tolerance_lu: t.tolerance_lu as f32,
        true_peak_dbtp: t.true_peak_dbtp as f32,
        integrated_caution: false,
        true_peak_caution: false,
    }
}

/// Puts the loudness target in the view: the marks, the cautions of the readout and, for an
/// integrated value outside the tolerance, one event over the counted stretch of a file. A
/// true peak above the limit is already an event of the meters, because the limit of the meters
/// is the limit of the target. With no target the view is not touched.
pub fn apply_target(vm: &mut ViewModel, kind: LoudnessTargetKind, target: Option<Target>) {
    let Some(target) = target else { return };
    vm.audio.true_peak_limit_dbtp = target.true_peak_dbtp as f32;
    let has_audio = !vm.audio.channels.is_empty();
    let l = &vm.loudness;
    let check = if has_audio {
        target.check(
            l.integrated_lufs.map(f64::from),
            l.true_peak_dbtp.map(f64::from),
        )
    } else {
        target.check(None, None)
    };
    let mut view = target_view(kind, &target);
    view.integrated_caution = check.integrated == Some(Status::Caution);
    view.true_peak_caution = check.true_peak == Some(Status::Caution);
    let caution = view.integrated_caution;
    vm.loudness_target = Some(view);
    if !caution || vm.session != Session::File {
        return;
    }
    let from = vm.loudness.counted_from.unwrap_or(0.0);
    let to = vm.transport.duration;
    let event = FaultEvent {
        kind: EventKind::OutOfTarget,
        data: EventData::default(),
        start: from,
        end: (to > from).then_some(to),
    };
    vm.marks.push(Mark {
        seconds: from,
        level: event.level(),
    });
    let mut entries = group_occurrences(std::slice::from_ref(&event));
    vm.events.push(event);
    vm.events.sort_by(|a, b| a.start.total_cmp(&b.start));
    vm.occurrences.append(&mut entries);
    vm.occurrences
        .sort_by(|a, b| a.first_start.total_cmp(&b.first_start));
}

/// Timeline marks (SPEC 7.7): every fault that has a time, and each clip run of the loudness scan.
pub fn marks(faults: &[Fault], scan: Option<&LoudnessScan>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = faults
        .iter()
        .filter_map(|f| {
            f.first_time.map(|t| Mark {
                seconds: t,
                level: f.level(),
            })
        })
        .collect();
    if let Some(s) = scan {
        marks.extend(s.clips.iter().map(|c| Mark {
            seconds: c.start_s,
            level: Level::Warning,
        }));
    }
    marks.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    marks.dedup_by(|a, b| a.seconds == b.seconds && a.level == b.level);
    marks
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyplay_probe::parse_ffprobe;

    fn probe(streams: &str) -> MediaInfo {
        parse_ffprobe(&format!(r#"{{"streams": [{streams}], "format": {{}}}}"#)).unwrap()
    }

    const PCM: &str = r#"{"index": 1, "codec_type": "audio", "codec_name": "pcm_s16le",
        "channels": 2}"#;

    fn video(index: u32, codec: &str, tag: &str) -> String {
        format!(
            r#"{{"index": {index}, "codec_type": "video", {codec} "codec_tag_string": "{tag}",
            "width": 320, "height": 180, "disposition": {{"attached_pic": 0}}}}"#
        )
    }

    #[test]
    fn dropped_events_still_count_in_their_entry() {
        let clip = |ch, start| FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![ch],
                ..EventData::default()
            },
            start,
            end: Some(start + 0.1),
        };
        let mut occ =
            anyplay_ui::model::group_occurrences(&[clip(1, 1.0), clip(1, 2.0), clip(2, 3.0)]);
        count_uncounted(
            &mut occ,
            &[(EventKind::Clip, 1, 5), (EventKind::NoSignal, 1, 9)],
        );
        let count = |ch: usize| occ.iter().find(|o| o.channels == [ch]).unwrap().count;
        assert_eq!((count(1), count(2)), (7, 1));
        count_uncounted(&mut occ, &[(EventKind::Clip, 2, 3)]);
        let count = |ch: usize| occ.iter().find(|o| o.channels == [ch]).unwrap().count;
        assert_eq!((count(1), count(2)), (7, 4));
    }

    fn clip_at(ch: usize, start: f64, end: Option<f64>, frames: u64) -> FaultEvent {
        FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![ch],
                peak_db: Some(-0.05),
                frames: Some(frames),
            },
            start,
            end,
        }
    }

    #[test]
    fn replayed_ranges_join_and_others_stay_apart() {
        let events = merge_replays([
            clip_at(1, 0.44, Some(3.68), 78),
            clip_at(1, 0.44, Some(3.76), 80),
            // Starts inside the first range: the same clip seen after a seek into it.
            clip_at(1, 2.0, Some(3.0), 24),
            // Starts where the first one ended: a separate run.
            clip_at(1, 3.76, Some(4.0), 6),
            // The same time on another channel is its own fault.
            clip_at(2, 0.44, Some(3.68), 78),
        ]);
        let ranges: Vec<_> = events
            .iter()
            .map(|e| (e.data.channels[0], e.start, e.end, e.data.frames))
            .collect();
        assert_eq!(
            ranges,
            [
                (1, 0.44, Some(3.76), Some(80)),
                (2, 0.44, Some(3.68), Some(78)),
                (1, 3.76, Some(4.0), Some(6)),
            ]
        );
    }

    #[test]
    fn an_open_range_joins_only_a_replay_of_its_start() {
        // The second pass is still in its clip at 1.0; the clip at 5.0 is later in the file.
        let events = merge_replays([
            clip_at(1, 1.0, Some(2.0), 24),
            clip_at(1, 5.0, Some(6.0), 24),
            clip_at(1, 1.0, None, 3),
        ]);
        let ranges: Vec<_> = events.iter().map(|e| (e.start, e.end)).collect();
        assert_eq!(ranges, [(1.0, None), (5.0, Some(6.0))]);
    }

    #[test]
    fn silent_channel_meter_event_is_no_fault_event() {
        let e = |kind| MeterEvent {
            kind,
            channel: 1,
            start: 1.0,
            end: Some(4.0),
            peak_db: f32::NEG_INFINITY,
            frames: 0,
        };
        assert_eq!(meter_event(&e(MeterEventKind::NoSignal)), None);
        assert!(meter_event(&e(MeterEventKind::Clip)).is_some());
    }

    #[test]
    fn scan_clip_event_keeps_the_peak() {
        let mut scan = anyplay_meters::scan::LoudnessScan {
            channels: Vec::new(),
            sources: Vec::new(),
            clips: Vec::new(),
            clips_truncated: false,
            channels_not_shown: 0,
            series: Default::default(),
        };
        scan.clips.push(anyplay_meters::scan::ClipRun {
            channel: 2,
            start_s: 1.0,
            end_s: 1.2,
            peak_db: -0.02,
        });
        let events = scan_clip_events(&scan);
        assert_eq!(events[0].data.peak_db, Some(-0.02));
        assert_eq!(events[0].data.channels, vec![2]);
        assert_eq!((events[0].start, events[0].end), (1.0, Some(1.2)));
    }

    #[test]
    fn decodable_video_has_no_reason() {
        for codec in anyplay_probe::video_codecs() {
            let m = probe(&format!(
                "{},{PCM}",
                video(0, &format!(r#""codec_name": "{codec}","#), "XXXX")
            ));
            assert_eq!(missing_video_decoder(&m), None, "{codec}");
        }
        assert_eq!(missing_video_decoder(&probe(PCM)), None, "audio only");
    }

    #[test]
    fn undecodable_video_names_the_codec() {
        let m = probe(&format!(
            "{},{PCM}",
            video(
                0,
                r#""codec_name": "evc", "codec_long_name": "EVC","#,
                "evc1"
            )
        ));
        let reason = missing_video_decoder(&m).unwrap();
        assert!(reason.contains("evc"), "{reason}");
    }

    #[test]
    fn unknown_codec_names_the_fourcc() {
        let m = probe(&format!("{},{PCM}", video(0, "", "IV50")));
        let reason = missing_video_decoder(&m).unwrap();
        assert!(reason.contains("IV50"), "{reason}");
    }

    #[test]
    fn second_video_track_without_decoder_counts() {
        let m = probe(&format!(
            "{},{},{PCM}",
            video(0, r#""codec_name": "h264","#, "avc1"),
            video(2, r#""codec_name": "jpegxl","#, "jxl ")
        ));
        assert!(missing_video_decoder(&m).unwrap().contains("jpegxl"));
    }

    #[test]
    fn cover_art_without_decoder_is_not_a_fault() {
        let art = |attached: u8| {
            probe(&format!(
                r#"{{"index": 0, "codec_type": "video", "codec_name": "jpegxl",
                "width": 500, "height": 500, "disposition": {{"attached_pic": {attached}}}}},{PCM}"#
            ))
        };
        assert_eq!(missing_video_decoder(&art(1)), None);
        assert!(
            missing_video_decoder(&art(0)).is_some(),
            "the build decodes the codec, so the case above shows nothing"
        );
    }

    #[test]
    fn unknown_audio_codec_names_the_format_tag() {
        let m = probe(
            r#"{"index": 1, "codec_type": "audio", "codec_tag_string": "enca", "channels": 2}"#,
        );
        let reason = missing_audio_decoder(&m).unwrap();
        assert!(reason.contains("enca"), "{reason}");
    }

    #[test]
    fn clip_meter_event_keeps_its_peak_and_frames() {
        let e = |frames| {
            meter_event(&MeterEvent {
                kind: MeterEventKind::Clip,
                channel: 3,
                start: 1.0,
                end: Some(4.0),
                peak_db: -0.02,
                frames,
            })
            .unwrap()
        };
        let clip = e(12);
        assert_eq!((clip.start, clip.end), (1.0, Some(4.0)));
        assert_eq!(clip.data.channels, [3]);
        assert_eq!(clip.data.peak_db, Some(-0.02));
        assert_eq!(clip.data.frames, Some(12));
        // No count is not a count of zero.
        assert_eq!(e(0).data.frames, None);
    }

    #[test]
    fn a_replayed_clip_keeps_the_highest_peak() {
        let clip = |peak_db, end| FaultEvent {
            data: EventData {
                channels: vec![1],
                peak_db,
                frames: Some(1),
            },
            ..clip_at(1, 2.0, end, 1)
        };
        // The first pass is still open when the second one starts at the same time.
        let events = merge_replays([clip(Some(-0.05), None), clip(Some(-0.01), Some(3.0))]);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].data.peak_db, Some(-0.01));
        let events = merge_replays([clip(Some(-0.05), Some(3.0)), clip(None, Some(3.0))]);
        assert_eq!(events[0].data.peak_db, Some(-0.05));
    }

    #[test]
    fn a_decode_error_range_goes_on_from_its_last_error() {
        // Each error is close to the one before it, and the last is far from the first.
        let ev = decode_events(&[decode(10.0), decode(10.4), decode(10.8)]);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!(ev[0].end, Some(10.8));
        let ev = decode_events(&[decode(10.0), decode(10.6)]);
        assert_eq!(ev.len(), 2, "{ev:?}");
    }

    #[test]
    fn a_loop_back_ends_the_range_of_dropped_frames() {
        let mut log = DropLog::default();
        log.observe(2, 8.0);
        log.observe(2, 1.0);
        assert_eq!(log.events()[0].end, Some(8.0));
        // A drop after the loop is its own range, not a range that ends before it starts.
        log.observe(3, 1.1);
        assert_eq!(log.events().len(), 2);
    }

    #[test]
    fn a_live_clip_near_a_scan_clip_is_the_same_clip() {
        let clip = |start, end| clip_at(1, start, end, 1);
        let joined = |live| {
            let events = join_events(vec![clip(10.0, Some(10.5))], vec![live]);
            events.iter().map(|e| e.start).collect::<Vec<_>>()
        };
        assert_eq!(joined(clip(10.7, Some(10.8))), [10.0]);
        assert_eq!(joined(clip(9.0, Some(9.8))), [10.0]);
        // Farther away it is another clip, and the list is in order of time.
        assert_eq!(joined(clip(11.0, Some(11.1))), [10.0, 11.0]);
        assert_eq!(joined(clip(9.0, Some(9.5))), [9.0, 10.0]);
    }

    #[test]
    fn marks_at_one_time_and_level_are_one_mark() {
        let faults = [
            Fault::at(FaultKind::DecodeError, 3.0),
            Fault::at(FaultKind::TruePeak, 3.0),
            Fault::at(FaultKind::FramesMissingInFile, 3.0),
        ];
        let levels: Vec<Level> = marks(&faults, None).iter().map(|m| m.level).collect();
        assert_eq!(
            faults
                .iter()
                .filter(|f| f.level() == Level::Warning)
                .count(),
            2
        );
        assert_eq!(levels.len(), 2, "{levels:?}");
    }

    fn decode(time: f64) -> PlayerFault {
        PlayerFault {
            kind: PlayerFaultKind::Decode,
            time,
            text: String::new(),
        }
    }

    #[test]
    fn decode_errors_close_together_are_one_range() {
        let ev = decode_events(&[decode(10.2), decode(10.0), decode(10.4), decode(20.0)]);
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert_eq!(
            (ev[0].start, ev[0].end, ev[0].data.frames),
            (10.0, Some(10.4), Some(3))
        );
        assert_eq!((ev[1].start, ev[1].data.frames), (20.0, Some(1)));
        let read = PlayerFault {
            kind: PlayerFaultKind::Read,
            ..decode(1.0)
        };
        assert!(decode_events(&[read]).is_empty());
    }

    #[test]
    fn dropped_frames_join_until_playback_is_quiet() {
        let mut log = DropLog::default();
        log.observe(0, 1.0);
        log.observe(2, 2.0);
        log.observe(5, 2.5);
        assert_eq!(log.events().len(), 1);
        assert_eq!(log.events()[0].end, None, "still active");
        assert_eq!(log.events()[0].data.frames, Some(5));
        log.observe(5, 3.4);
        assert_eq!(log.events()[0].end, None);
        log.observe(5, 3.5);
        assert_eq!(log.events()[0].end, Some(2.5));
        log.observe(6, 9.0);
        assert_eq!(log.events().len(), 2);
        assert_eq!(
            (log.events()[1].start, log.events()[1].data.frames),
            (9.0, Some(1))
        );
        log.observe(0, 9.5);
        assert!(log.events().is_empty());
    }

    fn gapped_scan(gaps: &[FrameGap]) -> PacketScan {
        use anyplay_probe::{ScanKind, TrackScan, VideoScan};
        PacketScan {
            tracks: vec![TrackScan {
                stream_index: 0,
                kind: ScanKind::Video,
                packets: 0,
                corrupt_packets: 0,
                bytes: 0,
                bits_per_second: Vec::new(),
                bitrate: None,
                video: Some(VideoScan {
                    frame_count: 0,
                    frame_times: Vec::new(),
                    keyframes: 0,
                    keyframe_interval: None,
                    frame_rate_type: None,
                    untimed_frames: 0,
                    gaps: gaps.to_vec(),
                }),
                cues: None,
            }],
            bad_lines: 0,
            mean_bps: None,
        }
    }

    #[test]
    fn file_gap_is_a_caution_with_its_time_and_count() {
        let gaps = [
            FrameGap {
                time: 9.0,
                missing: 1,
            },
            FrameGap {
                time: 4.5,
                missing: 3,
            },
        ];
        let events = gap_events(&gapped_scan(&gaps));
        let seen: Vec<_> = events
            .iter()
            .map(|e| (e.kind, e.start, e.data.frames, e.level()))
            .collect();
        assert_eq!(
            seen,
            [
                (EventKind::FramesMissingInFile, 4.5, Some(3), Level::Caution),
                (EventKind::FramesMissingInFile, 9.0, Some(1), Level::Caution),
            ]
        );
        // The fault of the strip points at the first hole.
        let list = build(&FaultInputs {
            file_gaps: &gaps,
            ..FaultInputs::default()
        });
        assert_eq!(list, [Fault::at(FaultKind::FramesMissingInFile, 4.5)]);
        assert_eq!(list[0].level(), Level::Caution);
        assert!(gap_events(&gapped_scan(&[])).is_empty());
    }

    #[test]
    fn player_drop_is_not_a_file_fault() {
        let mut log = DropLog::default();
        log.observe(0, 1.0);
        log.observe(4, 2.0);
        let e = &log.events()[0];
        assert_eq!(e.kind, EventKind::PlayerDroppedFrames);
        assert_eq!(e.level(), Level::Info);
        // No fault, no mark, no gap: the file is fine.
        assert!(build(&FaultInputs::default()).is_empty());
        assert!(marks(&build(&FaultInputs::default()), None).is_empty());
        assert!(gap_events(&gapped_scan(&[])).is_empty());
    }

    #[test]
    fn drop_log_ignores_drops_while_seeking() {
        let mut log = DropLog::default();
        log.observe_at(0, 1.0, false, 1.0);
        log.observe_at(3, 2.0, true, 2.0);
        assert!(log.events().is_empty());
    }

    #[test]
    fn drop_log_ignores_drops_for_the_settle_time_after_a_seek() {
        let mut log = DropLog::default();
        log.observe_at(0, 1.0, false, 1.0);
        log.observe_at(3, 2.0, true, 2.0);
        log.observe_at(5, 2.1, false, 2.1);
        log.observe_at(6, 2.4, false, 2.4);
        assert!(log.events().is_empty());
    }

    #[test]
    fn drop_log_counts_drops_after_the_settle_time() {
        let mut log = DropLog::default();
        log.observe_at(0, 1.0, false, 1.0);
        log.observe_at(3, 2.0, true, 2.0);
        log.observe_at(5, 2.1, false, 2.1);
        log.observe_at(6, 2.7, false, 2.7);
        assert_eq!(log.events().len(), 1);
        assert_eq!(log.events()[0].data.frames, Some(1));
    }

    #[test]
    fn scan_clip_replaces_the_live_clip_it_matches() {
        let clip = |ch, start, end| FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![ch],
                ..EventData::default()
            },
            start,
            end,
        };
        let joined = join_events(
            vec![clip(1, 10.0, Some(10.5))],
            vec![
                clip(1, 10.1, Some(10.2)),
                clip(2, 10.1, None),
                clip(1, 30.0, None),
            ],
        );
        let starts: Vec<(usize, f64)> = joined
            .iter()
            .map(|e| (e.data.channels[0], e.start))
            .collect();
        assert_eq!(starts, [(1, 10.0), (2, 10.1), (1, 30.0)]);
    }

    fn file_with_loudness(integrated: f32) -> ViewModel {
        let mut vm = anyplay_ui::testing::normal_file();
        vm.loudness.integrated_lufs = Some(integrated);
        vm.loudness.counted_from = Some(0.0);
        vm.transport.duration = 120.0;
        vm
    }

    #[test]
    fn out_of_target_adds_a_timeline_event() {
        use anyplay_meters::targets::Preset;
        let target = Some(Target::preset(Preset::R128));
        let mut vm = file_with_loudness(-30.0);
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        let e: Vec<_> = vm
            .events
            .iter()
            .filter(|e| e.kind == EventKind::OutOfTarget)
            .collect();
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].start, e[0].end), (0.0, Some(120.0)));
        assert_eq!(e[0].level(), Level::Caution);
        assert!(
            vm.occurrences
                .iter()
                .any(|o| o.kind == EventKind::OutOfTarget)
        );
        assert!(vm.marks.iter().any(|m| m.level == Level::Caution));
        let t = vm.loudness_target.as_ref().unwrap();
        assert!(t.integrated_caution && !t.true_peak_caution);

        // A reading in tolerance has marks and no event.
        let mut vm = file_with_loudness(-23.4);
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        assert!(vm.events.is_empty());
        assert!(!vm.loudness_target.as_ref().unwrap().integrated_caution);
    }

    #[test]
    fn out_of_target_event_covers_the_counted_stretch() {
        use anyplay_meters::targets::Preset;
        let target = Some(Target::preset(Preset::R128));
        let event = |vm: &ViewModel| {
            let at = vm
                .events
                .iter()
                .position(|e| e.kind == EventKind::OutOfTarget)?;
            Some((at, vm.events[at].start, vm.events[at].end))
        };
        let mut vm = file_with_loudness(-30.0);
        vm.loudness.counted_from = Some(40.0);
        vm.events = vec![clip_at(1, 10.0, None, 1), clip_at(1, 50.0, None, 1)];
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        // Between the clips, because the list is in order of time.
        assert_eq!(event(&vm), Some((1, 40.0, Some(120.0))));

        // A file with no duration gives a range that is open, not one that ends at 0.
        let mut vm = file_with_loudness(-30.0);
        vm.transport.duration = 0.0;
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        assert_eq!(event(&vm), Some((0, 0.0, None)));
    }

    #[test]
    fn live_input_and_no_audio_give_no_out_of_target_event() {
        use anyplay_meters::targets::Preset;
        let target = Some(Target::preset(Preset::R128));
        let mut vm = file_with_loudness(-30.0);
        vm.session = Session::Live;
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        assert!(vm.loudness_target.as_ref().unwrap().integrated_caution);
        assert!(vm.events.is_empty(), "{:?}", vm.events);

        let mut vm = file_with_loudness(-30.0);
        vm.audio.channels.clear();
        apply_target(&mut vm, LoudnessTargetKind::R128, target);
        assert!(!vm.loudness_target.as_ref().unwrap().integrated_caution);
        assert!(vm.events.is_empty(), "{:?}", vm.events);
    }

    #[test]
    fn true_peak_above_the_target_limit_is_a_caution() {
        use anyplay_meters::targets::Preset;
        for (peak, caution) in [(-0.5, true), (-1.5, false)] {
            let mut vm = file_with_loudness(-23.0);
            vm.loudness.true_peak_dbtp = Some(peak);
            let target = Some(Target::preset(Preset::R128));
            apply_target(&mut vm, LoudnessTargetKind::R128, target);
            let view = vm.loudness_target.unwrap();
            assert_eq!(view.true_peak_caution, caution, "{peak} dBTP");
        }
    }

    #[test]
    fn target_limit_becomes_the_true_peak_limit_of_the_meters() {
        use anyplay_meters::targets::Preset;
        let mut vm = file_with_loudness(-24.0);
        apply_target(
            &mut vm,
            LoudnessTargetKind::Atsc,
            Some(Target::preset(Preset::Atsc)),
        );
        assert_eq!(vm.audio.true_peak_limit_dbtp, -2.0);
    }

    #[test]
    fn no_target_changes_nothing() {
        let mut vm = file_with_loudness(-30.0);
        let before = vm.clone();
        apply_target(&mut vm, LoudnessTargetKind::None, None);
        assert_eq!(vm, before);
    }

    fn names(kind: char) -> Vec<String> {
        let mut v: Vec<String> = anyplay_probe::build_decoders()
            .into_iter()
            .filter(|d| d.kind == kind)
            .map(|d| d.codec)
            .collect();
        v.sort_unstable();
        v
    }

    fn sorted(v: Vec<&str>) -> Vec<String> {
        let mut v: Vec<String> = v.into_iter().map(String::from).collect();
        v.sort_unstable();
        v
    }

    /// The check reads the decoder list of the build, and the build has the one external
    /// decoder that the toml asks for.
    #[test]
    fn video_decoders_match_versions_toml() {
        assert_eq!(sorted(anyplay_probe::video_codecs()), names('V'));
        let toml = include_str!("../../../deps/versions.toml");
        let dav1d = toml.contains("\"--enable-libdav1d\"");
        let listed = anyplay_probe::build_decoders()
            .iter()
            .any(|d| d.decoder == "libdav1d");
        assert_eq!(dav1d, listed, "libdav1d in the toml and in decoders.txt");
        // The wide build has no hand-kept allow-list for decoders.
        assert!(!toml.contains("--enable-decoder="));
    }

    #[test]
    fn audio_decoders_match_versions_toml() {
        assert_eq!(sorted(anyplay_probe::audio_codecs()), names('A'));
        assert!(!include_str!("../../../deps/versions.toml").contains("--enable-demuxer="));
    }

    #[test]
    fn decodable_audio_has_no_reason() {
        for codec in anyplay_probe::audio_codecs() {
            let m = probe(&format!(
                r#"{{"index": 1, "codec_type": "audio", "codec_name": "{codec}", "channels": 2}}"#
            ));
            assert_eq!(missing_audio_decoder(&m), None, "{codec}");
        }
    }

    #[test]
    fn unsupported_audio_codec_raises_a_fault() {
        let m = probe(&format!(
            r#"{},{{"index": 1, "codec_type": "audio", "codec_name": "lc3", "channels": 2}}"#,
            video(0, r#""codec_name": "h264","#, "avc1")
        ));
        let reason = missing_audio_decoder(&m).unwrap();
        assert!(reason.contains("lc3"), "{reason}");
        assert_eq!(missing_decoder(&m), Some(reason));
    }

    #[test]
    fn video_fault_comes_before_audio_fault() {
        let m = probe(&format!(
            r#"{},{{"index": 1, "codec_type": "audio", "codec_name": "lc3", "channels": 2}}"#,
            video(0, r#""codec_name": "evc","#, "evc1")
        ));
        assert!(missing_decoder(&m).unwrap().contains("evc"));
    }
}
