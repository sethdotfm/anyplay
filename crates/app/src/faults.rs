//! The fault list of SPEC 9 that does not come from the meters: what the header probe, mpv and
//! the jobs say. The meters' own faults come from `audio.rs`. A state with no annunciator (the
//! level above the true-peak limit, HDR tone mapping, VFR) is not in this list.

use anyplay_meters::model::{MeterEvent, MeterEventKind};
use anyplay_meters::scan::LoudnessScan;
use anyplay_probe::{MediaInfo, TrackKind};
use anyplay_ui::model::{
    EventData, EventKind, Fault, FaultEvent, FaultKind, Level, Mark, Occurrence,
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
    /// Frames dropped since the last reset, and the playhead when the first one was seen.
    pub dropped_frames: u64,
    pub dropped_first_time: Option<f64>,
    pub player_faults: &'a [PlayerFault],
    /// A job exited with an error: its last error line. The line goes to the FILE tab.
    pub measurement_failed: bool,
}

pub fn build(i: &FaultInputs) -> Vec<Fault> {
    let mut out = Vec::new();
    if i.probe_failed {
        out.push(Fault::new(FaultKind::StatsNotAvailable));
    }
    if i.color_assumed {
        out.push(Fault::new(FaultKind::ColorAssumed));
    }
    if i.dropped_frames > 0 {
        out.push(match i.dropped_first_time {
            Some(t) => Fault::at(FaultKind::DroppedFrames, t),
            None => Fault::new(FaultKind::DroppedFrames),
        });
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
    out
}

/// Decode errors closer than this join into one range.
const DECODE_JOIN_S: f64 = 0.5;
/// Dropped frames stop being one range after this much playback with no new drop.
const DROP_QUIET_S: f64 = 1.0;
/// A live clip and a scan clip on one channel are the same clip when they are this close.
const SAME_CLIP_S: f64 = 0.25;

pub fn meter_event(e: &MeterEvent) -> FaultEvent {
    FaultEvent {
        kind: match e.kind {
            MeterEventKind::Clip => EventKind::Clip,
            MeterEventKind::NoSignal => EventKind::NoSignal,
        },
        data: EventData {
            channels: vec![e.channel as usize],
            peak_db: (e.kind == MeterEventKind::Clip).then_some(e.peak_db),
            frames: (e.frames > 0).then_some(e.frames),
        },
        start: e.start,
        end: e.end,
    }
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

/// Dropped frames as ranges. mpv gives a running total, so the log watches the total rise.
#[derive(Debug, Default)]
pub struct DropLog {
    events: Vec<FaultEvent>,
    total: u64,
    /// Playhead at the last rise of the open range.
    last_rise: f64,
    open: bool,
}

impl DropLog {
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
                        kind: EventKind::DroppedFrames,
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
    }

    #[test]
    fn scan_clip_event_keeps_the_peak() {
        let mut scan = anyplay_meters::scan::LoudnessScan {
            channels: Vec::new(),
            sources: Vec::new(),
            clips: Vec::new(),
            clips_truncated: false,
            channels_not_shown: 0,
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
                r#""codec_name": "cinepak", "codec_long_name": "Cinepak","#,
                "cvid"
            )
        ));
        let reason = missing_video_decoder(&m).unwrap();
        assert!(reason.contains("cinepak"), "{reason}");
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
            video(2, r#""codec_name": "huffyuv","#, "HFYU")
        ));
        assert!(missing_video_decoder(&m).unwrap().contains("huffyuv"));
    }

    #[test]
    fn cover_art_without_decoder_is_not_a_fault() {
        let art = r#"{"index": 0, "codec_type": "video", "codec_name": "png",
            "width": 500, "height": 500, "disposition": {"attached_pic": 1}}"#;
        assert_eq!(missing_video_decoder(&probe(&format!("{art},{PCM}"))), None);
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

    /// Decoder names in the pinned build, from the `--enable-decoder` line of the toml.
    fn built_decoders() -> Vec<&'static str> {
        include_str!("../../../deps/versions.toml")
            .lines()
            .find_map(|l| l.trim().strip_prefix("\"--enable-decoder="))
            .expect("an --enable-decoder line")
            .trim_end_matches(['"', ','])
            .split(',')
            .collect()
    }

    fn table_decoders(families: &[anyplay_probe::Family]) -> Vec<&'static str> {
        let mut v: Vec<&str> = anyplay_probe::FORMATS
            .iter()
            .filter(|f| families.contains(&f.family))
            .flat_map(|f| f.decoders.iter().copied())
            .collect();
        v.sort_unstable();
        v
    }

    /// What the build decodes, less the other kinds, is what the format table lists.
    fn built_except(others: &[Vec<&str>]) -> Vec<&'static str> {
        let mut v: Vec<&str> = built_decoders()
            .into_iter()
            .filter(|d| !others.iter().any(|o| o.contains(d)))
            .collect();
        v.sort_unstable();
        v
    }

    /// The table and the pinned build cannot drift apart.
    #[test]
    fn video_decoders_match_versions_toml() {
        use anyplay_probe::Family::{Audio, StillImage, Video};
        let others = [
            table_decoders(&[Audio]),
            anyplay_probe::SUBTITLE_DECODERS.to_vec(),
        ];
        assert_eq!(built_except(&others), table_decoders(&[Video, StillImage]));
    }

    #[test]
    fn audio_decoders_match_versions_toml() {
        use anyplay_probe::Family::{Audio, StillImage, Video};
        let others = [
            table_decoders(&[Video, StillImage]),
            anyplay_probe::SUBTITLE_DECODERS.to_vec(),
        ];
        assert_eq!(built_except(&others), table_decoders(&[Audio]));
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
            r#"{},{{"index": 1, "codec_type": "audio", "codec_name": "wmav2", "channels": 2}}"#,
            video(0, r#""codec_name": "h264","#, "avc1")
        ));
        let reason = missing_audio_decoder(&m).unwrap();
        assert!(reason.contains("wmav2"), "{reason}");
        assert_eq!(missing_decoder(&m), Some(reason));
    }

    #[test]
    fn video_fault_comes_before_audio_fault() {
        let m = probe(&format!(
            r#"{},{{"index": 1, "codec_type": "audio", "codec_name": "wmav2", "channels": 2}}"#,
            video(0, r#""codec_name": "cinepak","#, "cvid")
        ));
        assert!(missing_decoder(&m).unwrap().contains("cinepak"));
    }
}
