//! Short codec names for the fact strip. The cell is sized for `SHORT_NAME_MAX` characters.

use crate::Track;

pub const SHORT_NAME_MAX: usize = 20;

/// ffprobe `codec_name` to the name the operator knows. A codec not listed shows its ffprobe name in capitals.
pub const CODEC_NAMES: &[(&str, &str)] = &[
    ("h264", "H.264"),
    ("hevc", "H.265"),
    ("av1", "AV1"),
    ("vp8", "VP8"),
    ("vp9", "VP9"),
    ("mpeg2video", "MPEG-2"),
    ("mpeg4", "MPEG-4"),
    ("mjpeg", "Motion JPEG"),
    ("dnxhd", "DNxHD"),
    ("cfhd", "CineForm"),
    ("jpeg2000", "JPEG 2000"),
    ("rawvideo", "Uncompressed"),
    ("v210", "Uncompressed 10 bit"),
    ("png", "PNG"),
    ("qtrle", "QuickTime Animation"),
    ("hap", "HAP"),
    ("theora", "Theora"),
    ("prores", "ProRes"),
    ("aac", "AAC"),
    ("ac3", "AC-3"),
    ("eac3", "E-AC-3"),
    ("mp3", "MP3"),
    ("opus", "Opus"),
    ("vorbis", "Vorbis"),
    ("flac", "FLAC"),
    ("alac", "ALAC"),
    ("pcm_s16le", "PCM 16 bit"),
    ("pcm_s24le", "PCM 24 bit"),
    ("pcm_s32le", "PCM 32 bit"),
    ("pcm_f32le", "PCM float"),
];

/// ProRes profile text from ffprobe to the suffix of the short name.
pub const PRORES_PROFILES: &[(&str, &str)] = &[
    ("Proxy", "ProRes 422 Proxy"),
    ("LT", "ProRes 422 LT"),
    ("Standard", "ProRes 422"),
    ("HQ", "ProRes 422 HQ"),
    ("4444", "ProRes 4444"),
    ("XQ", "ProRes 4444 XQ"),
];

fn cut(text: &str) -> String {
    text.chars().take(SHORT_NAME_MAX).collect()
}

/// The short name of a track's codec, at most `SHORT_NAME_MAX` characters. `None` without a codec name.
pub fn codec_short_name(track: &Track) -> Option<String> {
    let codec = track.codec_name.as_deref()?;
    if codec == "prores"
        && let Some(profile) = track.profile.as_deref()
        && let Some((_, name)) = PRORES_PROFILES.iter().find(|(p, _)| *p == profile)
    {
        return Some((*name).to_owned());
    }
    Some(match CODEC_NAMES.iter().find(|(c, _)| *c == codec) {
        Some((_, name)) => (*name).to_owned(),
        None => cut(&codec.to_uppercase()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tags, TrackDetail, TrackKind};

    fn track(codec: &str, profile: Option<&str>) -> Track {
        Track {
            index: 0,
            kind: TrackKind::Video,
            codec_name: Some(codec.into()),
            codec_long_name: None,
            codec_tag: None,
            profile: profile.map(Into::into),
            level: None,
            bit_rate: None,
            bit_depth: None,
            duration_secs: None,
            start_time_secs: None,
            nb_frames: None,
            tags: Tags::default(),
            disposition: Vec::new(),
            side_data: Vec::new(),
            fields: Vec::new(),
            detail: TrackDetail::Other,
        }
    }

    /// The text of `ff_prores_profiles` in FFmpeg.
    #[test]
    fn prores_4444_xq_shows_its_profile() {
        assert_eq!(
            codec_short_name(&track("prores", Some("XQ"))).as_deref(),
            Some("ProRes 4444 XQ")
        );
    }

    #[test]
    fn codec_short_name_is_at_most_20_characters() {
        let listed = CODEC_NAMES.iter().chain(PRORES_PROFILES);
        for (_, name) in listed {
            assert!(name.chars().count() <= SHORT_NAME_MAX, "{name}");
        }
        for (codec, _) in CODEC_NAMES {
            let name = codec_short_name(&track(codec, None)).unwrap();
            assert!(name.chars().count() <= SHORT_NAME_MAX, "{name}");
        }
        for (profile, want) in PRORES_PROFILES {
            assert_eq!(
                codec_short_name(&track("prores", Some(profile))).as_deref(),
                Some(*want)
            );
        }
        let unknown = codec_short_name(&track("a_codec_with_a_very_long_ffprobe_name", None));
        assert_eq!(unknown.unwrap().chars().count(), SHORT_NAME_MAX);
        assert_eq!(
            codec_short_name(&track("prores", None)).as_deref(),
            Some("ProRes")
        );
        assert_eq!(
            codec_short_name(&track("h264", None)).as_deref(),
            Some("H.264")
        );
    }
}
