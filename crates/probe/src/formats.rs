//! The formats this build opens. One table feeds the open dialog, the CANNOT PLAY THIS FILE check
//! and SPEC section 2. `deps/versions.toml` decides what the build holds; the tests keep the
//! table in step with it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Video,
    Audio,
    Container,
    StillImage,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Video,
        Family::Audio,
        Family::Container,
        Family::StillImage,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Family::Video => "Video",
            Family::Audio => "Audio",
            Family::Container => "Container",
            Family::StillImage => "Still image",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Format {
    pub family: Family,
    /// The name in SPEC and in the open dialog.
    pub name: &'static str,
    /// ffprobe `codec_name` values that this row decodes.
    pub codecs: &'static [&'static str],
    /// FFmpeg decoder names in `versions.toml`.
    pub decoders: &'static [&'static str],
    /// FFmpeg demuxer names in `versions.toml`.
    pub demuxers: &'static [&'static str],
    /// File extensions for the open dialog, lower case, no dot.
    pub extensions: &'static [&'static str],
}

const fn video(
    name: &'static str,
    codecs: &'static [&'static str],
    decoders: &'static [&'static str],
) -> Format {
    Format {
        family: Family::Video,
        name,
        codecs,
        decoders,
        demuxers: &[],
        extensions: &[],
    }
}

const fn audio(
    name: &'static str,
    codecs: &'static [&'static str],
    decoders: &'static [&'static str],
) -> Format {
    Format {
        family: Family::Audio,
        name,
        codecs,
        decoders,
        demuxers: &[],
        extensions: &[],
    }
}

const fn container(
    name: &'static str,
    demuxers: &'static [&'static str],
    extensions: &'static [&'static str],
) -> Format {
    Format {
        family: Family::Container,
        name,
        codecs: &[],
        decoders: &[],
        demuxers,
        extensions,
    }
}

const fn still(
    name: &'static str,
    codecs: &'static [&'static str],
    demuxers: &'static [&'static str],
    extensions: &'static [&'static str],
) -> Format {
    Format {
        family: Family::StillImage,
        name,
        codecs,
        decoders: codecs,
        demuxers,
        extensions,
    }
}

pub const FORMATS: &[Format] = &[
    video("H.264", &["h264"], &["h264"]),
    video("HEVC", &["hevc"], &["hevc"]),
    video("ProRes", &["prores"], &["prores"]),
    video("DNxHD and DNxHR", &["dnxhd"], &["dnxhd"]),
    video("MPEG-4 Part 2 (Xvid, DivX)", &["mpeg4"], &["mpeg4"]),
    video(
        "MS-MPEG4 v1 to v3",
        &["msmpeg4v1", "msmpeg4v2", "msmpeg4v3"],
        &["msmpeg4v1", "msmpeg4v2", "msmpeg4v3"],
    ),
    video("H.263", &["h263"], &["h263"]),
    video("MJPEG", &["mjpeg"], &["mjpeg"]),
    video("MPEG-2", &["mpeg2video"], &["mpeg2video"]),
    video("VP8", &["vp8"], &["vp8"]),
    video("VP9", &["vp9"], &["vp9"]),
    // The native `av1` decoder needs a hardware decoder, so the software one is dav1d.
    video("AV1", &["av1"], &["libdav1d"]),
    video("DV", &["dvvideo"], &["dvvideo"]),
    video(
        "Uncompressed",
        &["rawvideo", "v210", "v210x", "r210"],
        &["rawvideo", "v210", "v210x", "r210"],
    ),
    audio("AAC", &["aac"], &["aac"]),
    audio("AC-3", &["ac3"], &["ac3"]),
    audio("E-AC-3", &["eac3"], &["eac3"]),
    audio("MP2", &["mp2"], &["mp2float"]),
    audio("MP3", &["mp3"], &["mp3float"]),
    audio("ALAC", &["alac"], &["alac"]),
    audio("FLAC", &["flac"], &["flac"]),
    audio("Opus", &["opus"], &["opus"]),
    audio("Vorbis", &["vorbis"], &["vorbis"]),
    audio("DTS", &["dts"], &["dca"]),
    audio(
        "ADPCM (MS and IMA WAV)",
        &["adpcm_ms", "adpcm_ima_wav"],
        &["adpcm_ms", "adpcm_ima_wav"],
    ),
    audio(
        "PCM",
        &[
            "pcm_alaw",
            "pcm_mulaw",
            "pcm_s8",
            "pcm_u8",
            "pcm_s16le",
            "pcm_s16be",
            "pcm_s24le",
            "pcm_s24be",
            "pcm_s32le",
            "pcm_s32be",
            "pcm_f32le",
            "pcm_f32be",
            "pcm_f64le",
            "pcm_f64be",
        ],
        &[
            "pcm_alaw",
            "pcm_mulaw",
            "pcm_s8",
            "pcm_u8",
            "pcm_s16le",
            "pcm_s16be",
            "pcm_s24le",
            "pcm_s24be",
            "pcm_s32le",
            "pcm_s32be",
            "pcm_f32le",
            "pcm_f32be",
            "pcm_f64le",
            "pcm_f64be",
        ],
    ),
    container("MOV and MP4", &["mov"], &["mov", "mp4", "m4v", "m4a"]),
    container("MKV and WebM", &["matroska"], &["mkv", "mka", "webm"]),
    container("MXF", &["mxf"], &["mxf"]),
    container("AVI", &["avi"], &["avi"]),
    container("WAV", &["wav"], &["wav"]),
    container("MP3", &["mp3"], &["mp3"]),
    container("FLAC", &["flac"], &["flac"]),
    container("AAC", &["aac"], &["aac"]),
    container("AC-3", &["ac3"], &["ac3"]),
    container("E-AC-3", &["eac3"], &["eac3"]),
    container("Ogg", &["ogg"], &["ogg", "oga", "ogv", "opus"]),
    // A JPEG decodes with the mjpeg decoder of the MJPEG row, so this row has no decoder of its own.
    Format {
        family: Family::StillImage,
        name: "JPEG",
        codecs: &[],
        decoders: &[],
        demuxers: &[],
        extensions: &["jpg", "jpeg"],
    },
    still("PNG", &["png"], &["image2"], &["png"]),
    still("APNG", &["apng"], &["apng"], &["apng"]),
    still("TIFF", &["tiff"], &[], &["tif", "tiff"]),
    container("IVF", &["ivf"], &["ivf"]),
    container("MPEG-TS", &["mpegts"], &["ts", "m2ts", "mts"]),
    container("MPEG-PS", &["mpegps"], &["mpg", "mpeg", "vob", "ps"]),
    // Also the probe of the video stream inside MPEG-PS: without it that stream reads as MP3.
    container("MPEG video file", &["mpegvideo"], &["m2v", "mpv"]),
];

/// Subtitle decoders in the build. They are not a format family of the dialog.
pub const SUBTITLE_DECODERS: &[&str] = &["ass", "ssa", "subrip", "srt", "webvtt", "mov_text"];

fn codecs_of(families: &[Family]) -> Vec<&'static str> {
    FORMATS
        .iter()
        .filter(|f| families.contains(&f.family))
        .flat_map(|f| f.codecs.iter().copied())
        .collect()
}

/// ffprobe names of the video codecs that the build decodes. A still image is a video track to
/// ffprobe, so its codecs are here too.
pub fn video_codecs() -> Vec<&'static str> {
    codecs_of(&[Family::Video, Family::StillImage])
}

/// ffprobe names of the audio codecs that the build decodes.
pub fn audio_codecs() -> Vec<&'static str> {
    codecs_of(&[Family::Audio])
}

/// One filter of the open dialog: a name and the extensions it lets through.
#[derive(Debug, PartialEq, Eq)]
pub struct DialogFilter {
    pub name: &'static str,
    pub extensions: Vec<&'static str>,
}

/// The dialog filters: everything first, then one for each family that has file extensions.
pub fn dialog_filters() -> Vec<DialogFilter> {
    let of = |family: Family| -> Vec<&'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        for ext in FORMATS
            .iter()
            .filter(|f| f.family == family)
            .flat_map(|f| f.extensions.iter().copied())
        {
            if !out.contains(&ext) {
                out.push(ext);
            }
        }
        out
    };
    let mut filters = vec![DialogFilter {
        name: "All supported files",
        extensions: Vec::new(),
    }];
    for family in Family::ALL {
        let extensions = of(family);
        if !extensions.is_empty() {
            filters.push(DialogFilter {
                name: family.name(),
                extensions,
            });
        }
    }
    filters[0].extensions = filters[1..]
        .iter()
        .flat_map(|f| f.extensions.iter().copied())
        .collect();
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = include_str!("../../../deps/versions.toml");

    /// The comma list after `--enable-<kind>=` in the `[ffmpeg]` configure array.
    fn built(kind: &str) -> Vec<&'static str> {
        let prefix = format!("\"--enable-{kind}=");
        TOML.lines()
            .find_map(|l| l.trim().strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("an --enable-{kind} line"))
            .trim_end_matches(['"', ','])
            .split(',')
            .collect()
    }

    fn table_decoders() -> Vec<&'static str> {
        FORMATS
            .iter()
            .flat_map(|f| f.decoders.iter().copied())
            .collect()
    }

    fn table_demuxers() -> Vec<&'static str> {
        FORMATS
            .iter()
            .flat_map(|f| f.demuxers.iter().copied())
            .collect()
    }

    fn sorted(mut v: Vec<&'static str>) -> Vec<&'static str> {
        v.sort_unstable();
        v.dedup();
        v
    }

    #[test]
    fn format_table_lists_only_built_decoders() {
        let decoders = built("decoder");
        for d in table_decoders() {
            assert!(decoders.contains(&d), "{d} is not in --enable-decoder");
        }
        let demuxers = built("demuxer");
        for d in table_demuxers() {
            assert!(demuxers.contains(&d), "{d} is not in --enable-demuxer");
        }
    }

    /// A decoder or a demuxer in the build that the table does not name is a format that the
    /// dialog and SPEC would hide.
    #[test]
    fn format_table_names_every_built_decoder_and_demuxer() {
        let mut want = table_decoders();
        want.extend(SUBTITLE_DECODERS);
        assert_eq!(sorted(built("decoder")), sorted(want));
        assert_eq!(sorted(built("demuxer")), sorted(table_demuxers()));
    }

    #[test]
    fn every_codec_has_a_decoder_and_every_decoder_a_codec() {
        for f in FORMATS.iter().filter(|f| !f.decoders.is_empty()) {
            assert!(!f.codecs.is_empty(), "{} has no ffprobe codec", f.name);
        }
        for f in FORMATS.iter().filter(|f| f.decoders.is_empty()) {
            assert!(f.codecs.is_empty(), "{} names a codec, no decoder", f.name);
        }
    }

    #[test]
    fn format_table_lists_the_wave_11_codecs() {
        let video = video_codecs();
        for c in ["vp8", "vp9", "av1", "mpeg2video"] {
            assert!(video.contains(&c), "{c}");
        }
        let audio = audio_codecs();
        for c in ["vorbis", "dts"] {
            assert!(audio.contains(&c), "{c}");
        }
        let demuxers = table_demuxers();
        for d in ["ivf", "mpegts", "mpegps"] {
            assert!(demuxers.contains(&d), "{d}");
        }
    }

    #[test]
    fn extensions_are_lower_case_without_a_dot() {
        for f in FORMATS {
            for e in f.extensions {
                assert!(
                    !e.is_empty() && !e.starts_with('.') && *e == e.to_ascii_lowercase(),
                    "{}: {e}",
                    f.name
                );
            }
        }
    }

    #[test]
    fn container_rows_have_extensions_and_codec_rows_do_not() {
        for f in FORMATS {
            match f.family {
                Family::Container | Family::StillImage => {
                    assert!(!f.extensions.is_empty(), "{}", f.name)
                }
                Family::Video | Family::Audio => assert!(f.extensions.is_empty(), "{}", f.name),
            }
        }
    }
}
