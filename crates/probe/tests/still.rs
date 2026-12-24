//! Still images: the header probe of a PNG, a JPEG and an APNG, and the files that must not count.

use anyplay_probe::{MediaInfo, parse_ffprobe};

fn fixture(name: &str) -> MediaInfo {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn png_probe_reports_a_single_frame() {
    let still = fixture("still_png").still_image().expect("a still");
    assert_eq!(still.frames, 1);
    assert_eq!((still.width, still.height), (160, 90));
    assert_eq!(still.codec, "png");
}

#[test]
fn jpeg_probe_reports_a_single_frame() {
    let still = fixture("still_jpeg").still_image().expect("a still");
    assert_eq!(still.frames, 1);
    assert_eq!((still.width, still.height), (160, 90));
    assert_eq!(still.codec, "mjpeg");
}

#[test]
fn apng_is_a_still() {
    let still = fixture("still_apng").still_image().expect("a still");
    assert_eq!(still.frames, 1);
    assert_eq!(still.codec, "apng");
}

/// The image2 demuxer gives a JPEG a duration of one frame at 25 fps. That is not a length.
#[test]
fn still_has_no_duration_and_no_audio() {
    for name in ["still_png", "still_jpeg", "still_apng"] {
        let media = fixture(name);
        assert!(media.is_still(), "{name}");
        assert_eq!(media.audio_tracks().count(), 0, "{name}");
        assert_eq!(media.still_duration(), None, "{name}");
    }
}

#[test]
fn a_video_file_is_not_a_still() {
    for name in ["mkv_basic", "mov_prores_16ch", "dnxhd_1080", "vfr"] {
        let media = fixture(name);
        assert!(!media.is_still(), "{name}");
        assert_eq!(media.still_image(), None, "{name}");
    }
}

/// An MJPEG track in a movie is a video. Only the image demuxers make a still.
#[test]
fn mjpeg_in_a_movie_is_not_a_still() {
    let mut media = fixture("still_jpeg");
    media.container.format_name = Some("avi".into());
    assert!(!media.is_still());
}

#[test]
fn a_still_with_sound_is_not_a_still() {
    let mut media = fixture("still_png");
    let audio = fixture("mkv_basic").audio_tracks().next().unwrap().clone();
    media.tracks.push(audio);
    assert!(!media.is_still());
}

#[test]
fn a_jpeg_with_a_multi_picture_index_is_a_still() {
    // The pinned ffprobe reads such a JPEG with its own demuxer and gives each picture a track.
    let track = |i: u32| {
        format!(
            r#"{{"index":{i},"codec_type":"video","codec_name":"mjpeg","width":320,"height":240}}"#
        )
    };
    let media = parse_ffprobe(&format!(
        r#"{{"streams":[{},{}],"format":{{"format_name":"jpeg_mpf"}}}}"#,
        track(0),
        track(1)
    ))
    .unwrap();
    assert!(media.is_still());
}
