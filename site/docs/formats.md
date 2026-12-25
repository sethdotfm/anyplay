# Formats

AnyPlay uses the software decoders of FFmpeg. It decodes many more formats than this list. If it cannot decode a track, it shows CANNOT PLAY THIS FILE with the name of the codec.

## Video

H.264, HEVC, ProRes, DNxHD and DNxHR, MPEG-2, MPEG-1, VP8, VP9, AV1, FFV1, HAP, NotchLC, CineForm, QuickTime Animation, JPEG 2000, Theora, Ut Video, HuffYUV, WMV, MPEG-4 Part 2, H.263, MJPEG, DV and uncompressed.

## Audio

PCM, AAC, AC-3, E-AC-3, DTS, TrueHD, MLP, MP2, MP3, ALAC, FLAC, Opus, Vorbis, WMA, AMR and ADPCM.

## Containers

| Container | File names that end in |
| --- | --- |
| MOV and MP4 | `.mov` `.mp4` `.m4v` `.m4a` |
| Matroska and WebM | `.mkv` `.mka` `.webm` |
| MXF | `.mxf` |
| AVI | `.avi` |
| MPEG-TS | `.ts` `.m2ts` `.mts` |
| MPEG-PS | `.mpg` `.mpeg` `.vob` `.ps` |
| MPEG video | `.m2v` `.mpv` |
| ASF and WMV | `.asf` `.wmv` `.wma` |
| IVF | `.ivf` |
| Ogg | `.ogg` `.oga` `.ogv` `.opus` |
| Audio files | `.wav` `.mp3` `.flac` `.aac` `.ac3` `.eac3` |

## Still images and photos

| Kind | File names that end in |
| --- | --- |
| Images | `.jpg` `.jpeg` `.png` `.apng` `.tif` `.tiff` `.dpx` `.exr` |
| HEIC and AVIF | `.heic` `.heif` `.hif` `.avif` |
| Camera RAW | `.cr2` `.cr3` `.crw` `.nef` `.nrw` `.arw` `.srf` `.sr2` `.raf` `.orf` `.rw2` `.rwl` `.dng` `.pef` `.srw` `.3fr` `.fff` `.iiq` `.mos` `.mef` `.mrw` `.erf` `.kdc` `.dcr` `.x3f` `.gpr` |

Of the RAW formats, only DNG has been tested. An animated PNG shows its first frame. AnyPlay does not play image sequences.

## Live

Cameras that give raw YUV or MJPEG over USB (UVC), and SRT, RTSP, RTMP and RTMPS streams. AJA card inputs show in the list, but they [cannot play yet](cameras.md#aja-cards).
