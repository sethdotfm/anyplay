//! DNxHD and DNxHR headers. One FFmpeg decoder (`dnxhd`) covers both; the profile tells them apart.
//! The two fixtures were captured with ffprobe 6.1.1 (same command as VERSION.txt) from clips
//! that the reference ffmpeg's `dnxhd` encoder made, as in `xtask/media/dnx.toml`.

use anyplay_probe::{MediaInfo, Track, TrackKind, parse_ffprobe};

fn fixture(name: &str) -> MediaInfo {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn only_video(info: &MediaInfo) -> &Track {
    let v: Vec<_> = info.video_tracks().collect();
    assert_eq!(v.len(), 1, "{:?}", info.tracks);
    v[0]
}

#[test]
fn probe_reads_dnxhd_profile() {
    let info = fixture("dnxhr_hq_uhd");
    assert_eq!(info.container.format_name.as_deref(), Some("mxf"));
    let t = only_video(&info);
    assert_eq!(t.kind, TrackKind::Video);
    // The VIDEO tab CODEC row shows the long name, else the short one; PROFILE shows `profile`.
    assert_eq!(t.codec_name.as_deref(), Some("dnxhd"));
    assert_eq!(t.codec_long_name.as_deref(), Some("VC3/DNxHD"));
    assert_eq!(t.profile.as_deref(), Some("DNXHR HQ"));
    // DNx has no level: ffprobe writes -99, which means no value.
    assert_eq!(t.level, None);
    assert_eq!(t.bit_depth, Some(8));
    let v = t.video().unwrap();
    assert_eq!((v.width, v.height), (Some(3840), Some(2160)));
    assert_eq!(v.pix_fmt.as_deref(), Some("yuv422p"));
    let rate = v.r_frame_rate.unwrap();
    assert_eq!((rate.num, rate.den), (25, 1));
    // MXF from FFmpeg gives avg_frame_rate 0/0: that is no value, not a second rate.
    assert_eq!(v.avg_frame_rate, None);
    assert!(!v.vfr_likely);
    assert_eq!(info.audio_tracks().count(), 0);
}

#[test]
fn probe_reads_dnxhd_1080_profile() {
    let info = fixture("dnxhd_1080");
    let t = only_video(&info);
    assert_eq!(t.codec_name.as_deref(), Some("dnxhd"));
    assert_eq!(t.codec_long_name.as_deref(), Some("VC3/DNxHD"));
    assert_eq!(t.profile.as_deref(), Some("DNXHD"));
    assert_eq!(t.codec_tag.as_deref(), Some("AVdn"));
    let v = t.video().unwrap();
    assert_eq!((v.width, v.height), (Some(1920), Some(1080)));
    assert_eq!(v.pix_fmt.as_deref(), Some("yuv422p"));
    assert!(!v.vfr_likely);
}
