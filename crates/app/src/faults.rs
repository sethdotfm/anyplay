//! The fault list of SPEC 9 that does not come from the meters: what the header probe, mpv and
//! the jobs say. The meters' own faults come from `audio.rs`. A state with no annunciator (the
//! level above the true-peak limit, HDR tone mapping, VFR) is not in this list.

use anyplay_meters::scan::LoudnessScan;
use anyplay_probe::{MediaInfo, TrackKind};
use anyplay_ui::model::{Fault, FaultKind, Level, Mark};

/// Video codecs that the pinned FFmpeg decodes: the video part of `--enable-decoder` in
/// `deps/versions.toml`. ffprobe names a codec that this build cannot decode, and mpv then plays
/// the sound over a blank picture.
pub const VIDEO_DECODERS: &[&str] = &[
    "h264",
    "hevc",
    "prores",
    "mjpeg",
    "rawvideo",
    "mpeg4",
    "msmpeg4v1",
    "msmpeg4v2",
    "msmpeg4v3",
    "h263",
    "dvvideo",
    "dnxhd",
    "v210",
    "v210x",
    "r210",
];

/// The reason for CANNOT PLAY THIS FILE when a video track has no decoder in this build.
/// Cover art is not a picture of the file, so its codec does not count.
pub fn missing_video_decoder(media: &MediaInfo) -> Option<String> {
    let cover_art = attached_pictures(&media.raw_json);
    let track = media.tracks.iter().find(|t| {
        t.kind == TrackKind::Video
            && !cover_art.contains(&t.index)
            && !t
                .codec_name
                .as_deref()
                .is_some_and(|c| VIDEO_DECODERS.contains(&c))
    })?;
    Some(match (&track.codec_name, &track.codec_tag) {
        (Some(codec), _) => format!("no decoder for video codec {codec}"),
        (None, Some(tag)) => format!("no decoder for video fourcc {tag}"),
        (None, None) => "no decoder for the video codec".to_string(),
    })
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
        out.push(Fault::new(FaultKind::MeasurementFailed));
    }
    out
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
    fn decodable_video_has_no_reason() {
        for codec in VIDEO_DECODERS {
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

    /// The list above and the pinned build cannot drift apart.
    #[test]
    fn video_decoders_match_versions_toml() {
        let toml = include_str!("../../../deps/versions.toml");
        let line = toml
            .lines()
            .find_map(|l| l.trim().strip_prefix("\"--enable-decoder="))
            .expect("an --enable-decoder line");
        let built: Vec<&str> = line.trim_end_matches(['"', ',']).split(',').collect();
        const AUDIO_AND_TEXT: &[&str] = &[
            "aac", "ac3", "eac3", "mp2float", "mp3float", "alac", "flac", "opus", "ass", "ssa",
            "subrip", "srt", "webvtt", "mov_text",
        ];
        let video: Vec<&str> = built
            .iter()
            .copied()
            .filter(|d| {
                !d.starts_with("pcm_") && !d.starts_with("adpcm_") && !AUDIO_AND_TEXT.contains(d)
            })
            .collect();
        assert_eq!(video, VIDEO_DECODERS);
    }
}
