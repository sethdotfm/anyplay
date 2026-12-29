//! The formats this build opens. The build holds every decoder, demuxer and parser that FFmpeg has
//! built in (`deps/versions.toml`). Two lists come from the build itself: `decoders.txt` and
//! `demuxers.txt`. The CANNOT PLAY THIS FILE check reads the first. The table below is the short
//! list for the open dialog and SPEC section 2, grouped by family; the tests keep it inside the
//! build lists.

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
        &["msmpeg4v1", "msmpeg4v2", "msmpeg4"],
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
    video("FFV1", &["ffv1"], &["ffv1"]),
    video("HAP", &["hap"], &["hap"]),
    video("NotchLC", &["notchlc"], &["notchlc"]),
    video("CineForm", &["cfhd"], &["cfhd"]),
    video("QuickTime Animation", &["qtrle"], &["qtrle"]),
    video("JPEG 2000", &["jpeg2000"], &["jpeg2000"]),
    video("Theora", &["theora"], &["theora"]),
    video("MPEG-1", &["mpeg1video"], &["mpeg1video"]),
    video("Ut Video", &["utvideo"], &["utvideo"]),
    video("HuffYUV", &["huffyuv"], &["huffyuv"]),
    video("WMV", &["wmv3"], &["wmv3"]),
    audio("TrueHD and MLP", &["truehd", "mlp"], &["truehd", "mlp"]),
    audio("WMA", &["wmav2"], &["wmav2"]),
    audio("AMR", &["amr_nb"], &["amrnb"]),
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
    still("DPX", &["dpx"], &["dpx_pipe"], &["dpx"]),
    still("OpenEXR", &["exr"], &["exr_pipe"], &["exr"]),
    container("ASF and WMV", &["asf"], &["asf", "wmv", "wma"]),
    container("IVF", &["ivf"], &["ivf"]),
    container("MPEG-TS", &["mpegts"], &["ts", "m2ts", "mts"]),
    container("MPEG-PS", &["mpeg"], &["mpg", "mpeg", "vob", "ps"]),
    // Also the probe of the video stream inside MPEG-PS: without it that stream reads as MP3.
    container("MPEG video file", &["mpegvideo"], &["m2v", "mpv"]),
];

/// Subtitle decoders in the build. They are not a format family of the dialog.
pub const SUBTITLE_DECODERS: &[&str] = &["ass", "ssa", "subrip", "srt", "webvtt", "mov_text"];

/// One decoder of the build, from `decoders.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildDecoder {
    /// `V` video, `A` audio or `S` subtitle.
    pub kind: char,
    pub decoder: String,
    /// The ffprobe `codec_name` that the decoder handles.
    pub codec: String,
}

/// Reads `decoders.txt`, or the `ffprobe -decoders` text after it was reduced the same way.
pub fn parse_decoder_list(text: &str) -> Vec<BuildDecoder> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let (k, d, c) = (it.next()?, it.next()?, it.next()?);
            Some(BuildDecoder {
                kind: k.chars().next()?,
                decoder: d.to_owned(),
                codec: c.to_owned(),
            })
        })
        .collect()
}

/// Every decoder in the pinned build.
pub fn build_decoders() -> Vec<BuildDecoder> {
    parse_decoder_list(include_str!("decoders.txt"))
}

fn codecs_of(kind: char) -> Vec<&'static str> {
    static ALL: std::sync::OnceLock<Vec<BuildDecoder>> = std::sync::OnceLock::new();
    ALL.get_or_init(build_decoders)
        .iter()
        .filter(|d| d.kind == kind)
        .map(|d| d.codec.as_str())
        .collect()
}

/// ffprobe names of the video codecs that the build decodes. A still image is a video track to
/// ffprobe, so its codecs are here too.
pub fn video_codecs() -> Vec<&'static str> {
    codecs_of('V')
}

/// ffprobe names of the audio codecs that the build decodes.
pub fn audio_codecs() -> Vec<&'static str> {
    codecs_of('A')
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

    /// Every demuxer format name in the pinned build.
    fn build_demuxers() -> Vec<&'static str> {
        include_str!("demuxers.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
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

    #[test]
    fn dialog_filters_name_each_extension_once() {
        let filters = dialog_filters();
        for f in &filters[1..] {
            let mut seen = f.extensions.clone();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), f.extensions.len(), "{}", f.name);
            // The first filter opens everything that the others do.
            assert!(
                f.extensions
                    .iter()
                    .all(|e| filters[0].extensions.contains(e))
            );
        }
        assert!(filters[0].extensions.contains(&"mov"));
    }

    #[test]
    fn format_table_lists_only_built_decoders() {
        let built = build_decoders();
        for d in table_decoders() {
            assert!(
                built.iter().any(|b| b.decoder == d),
                "{d} is not in the build"
            );
        }
        // The ffprobe name of every row is one that a built decoder handles.
        for f in FORMATS {
            for c in f.codecs {
                assert!(built.iter().any(|b| b.codec == *c), "{}: {c}", f.name);
            }
        }
        let demuxers = build_demuxers();
        for d in table_demuxers() {
            assert!(demuxers.contains(&d), "{d} is not in the build");
        }
    }

    /// The build is the wide list: the table is the short one, so the build has more.
    #[test]
    fn the_build_decodes_more_than_the_table_lists() {
        let (video, audio) = (video_codecs(), audio_codecs());
        for c in [
            "ffv1",
            "hap",
            "cfhd",
            "qtrle",
            "jpeg2000",
            "dpx",
            "exr",
            "theora",
            "mpeg1video",
        ] {
            assert!(video.contains(&c), "{c}");
        }
        for c in ["truehd", "mlp", "wmav2", "amr_nb", "dts"] {
            assert!(audio.contains(&c), "{c}");
        }
        let demuxers = build_demuxers();
        for d in ["asf", "scc", "srt", "webvtt", "ass"] {
            assert!(demuxers.contains(&d), "{d}");
        }
    }

    #[test]
    fn decoder_list_text_parses() {
        let l = parse_decoder_list("# x\nV libdav1d av1\nA dca dts\n\n");
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[1].kind, l[1].decoder.as_str(), l[1].codec.as_str()),
            ('A', "dca", "dts")
        );
        assert!(build_decoders().len() > 400);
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

    /// The GPU codecs of media servers: HAP (all variants share one decoder) and NotchLC.
    #[test]
    fn format_table_lists_hap_and_notchlc() {
        let video = video_codecs();
        for c in ["hap", "notchlc"] {
            assert!(video.contains(&c), "{c}");
        }
        let built = build_decoders();
        for d in ["hap", "notchlc"] {
            assert!(built.iter().any(|b| b.decoder == d), "{d} not built");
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
        for d in ["ivf", "mpegts", "mpeg"] {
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
