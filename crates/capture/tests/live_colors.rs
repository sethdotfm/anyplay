//! Long test: a camera frame is made with the matrix that the size implies and read back with
//! the assumed tags, and the red, green and blue bands of the pattern must come back as they went
//! in. A wrong matrix or a swapped channel order shows here as a color cast. It uses the full
//! ffmpeg (`ANYPLAY_REF_FFMPEG`, else `ffmpeg` on PATH). Every run is bounded to one frame.

use anyplay_capture::color::assumed_tags;
use std::path::{Path, PathBuf};
use std::process::Command;

fn ffmpeg() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live-colors");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn run(args: &[&str]) {
    let out = Command::new(ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// ffmpeg's name for an mpv matrix name.
fn ffmpeg_matrix(mpv: &str) -> &'static str {
    match mpv {
        "bt.709" => "bt709",
        "bt.601" => "smpte170m",
        other => panic!("no matrix {other}"),
    }
}

/// The pattern's red, green and blue bands at the bright end, as 8 bit RGB.
const BANDS: [[u8; 3]; 3] = [[240, 0, 0], [0, 240, 0], [0, 0, 240]];

/// How the reader names the raw input, and the matrix that it decodes with.
struct Read<'a> {
    pix_fmt: &'a str,
    matrix: Option<&'a str>,
}

/// The camera sends `camera_format` made with `made_with` (a matrix, or none for RGB).
fn bands(
    w: u32,
    h: u32,
    camera_format: &str,
    made_with: Option<&str>,
    read: Read<'_>,
) -> [[u8; 3]; 3] {
    let tag = format!(
        "{w}x{h}-{camera_format}-{}-{}-{}",
        made_with.unwrap_or("none"),
        read.pix_fmt,
        read.matrix.unwrap_or("none")
    );
    let size = format!("{w}x{h}");
    let source = format!("rgbtestsrc=size={size}:rate=1");
    let raw = scratch(&format!("{tag}.raw"));
    let rgb = scratch(&format!("{tag}.rgb"));
    let raw_s = raw.to_str().unwrap();
    let rgb_s = rgb.to_str().unwrap();

    let encode = match made_with {
        Some(m) => format!("scale=out_color_matrix={m}:out_range=tv,format={camera_format}"),
        None => format!("format={camera_format}"),
    };
    run(&[
        "-f",
        "lavfi",
        "-i",
        &source,
        "-frames:v",
        "1",
        "-vf",
        &encode,
        "-f",
        "rawvideo",
        raw_s,
    ]);

    let decode = match read.matrix {
        Some(m) => format!("scale=in_color_matrix={m}:in_range=tv:out_range=pc,format=rgb24"),
        None => "format=rgb24".to_owned(),
    };
    run(&[
        "-f",
        "rawvideo",
        "-pix_fmt",
        read.pix_fmt,
        "-video_size",
        &size,
        "-i",
        raw_s,
        "-frames:v",
        "1",
        "-vf",
        &decode,
        "-f",
        "rawvideo",
        rgb_s,
    ]);
    let data = std::fs::read(&rgb).unwrap();
    assert_eq!(data.len(), (w * h * 3) as usize, "{tag}");
    let at = |y: u32| {
        let x = w * 15 / 16;
        let i = ((y * w + x) * 3) as usize;
        [data[i], data[i + 1], data[i + 2]]
    };
    [at(h / 6), at(h / 2), at(h * 5 / 6)]
}

fn close(got: [[u8; 3]; 3], want: [[u8; 3]; 3], tolerance: i32) -> bool {
    got.iter().zip(want).all(|(g, w)| {
        g.iter()
            .zip(w)
            .all(|(&a, b)| (i32::from(a) - i32::from(b)).abs() <= tolerance)
    })
}

#[test]
#[ignore = "long"]
fn live_test_pattern_has_the_right_colors() {
    // An HD camera encodes with BT.709, and the assumed tags decode with it.
    let hd = ffmpeg_matrix(assumed_tags(720, false).matrix);
    let read = Read {
        pix_fmt: "uyvy422",
        matrix: Some(hd),
    };
    let got = bands(1280, 720, "uyvy422", Some("bt709"), read);
    assert!(close(got, BANDS, 8), "HD with the assumed matrix: {got:?}");

    // An SD camera encodes with BT.601.
    let sd = ffmpeg_matrix(assumed_tags(480, false).matrix);
    let read = Read {
        pix_fmt: "yuyv422",
        matrix: Some(sd),
    };
    let got = bands(640, 480, "yuyv422", Some("smpte170m"), read);
    assert!(close(got, BANDS, 8), "SD with the assumed matrix: {got:?}");

    // The wrong matrix is a visible cast. This is what the check is for.
    let read = Read {
        pix_fmt: "uyvy422",
        matrix: Some("smpte170m"),
    };
    let wrong = bands(1280, 720, "uyvy422", Some("bt709"), read);
    assert!(
        !close(wrong, BANDS, 8),
        "a wrong matrix reads right: {wrong:?}"
    );
}

#[test]
#[ignore = "long"]
fn live_bgr_frames_keep_their_channel_order() {
    let read = Read {
        pix_fmt: "bgr0",
        matrix: None,
    };
    let got = bands(640, 480, "bgr0", None, read);
    assert!(close(got, BANDS, 2), "bgr0 read as bgr0: {got:?}");
    // Read as `rgb0`, red turns to blue and blue to red.
    let read = Read {
        pix_fmt: "rgb0",
        matrix: None,
    };
    let swapped = bands(640, 480, "bgr0", None, read);
    assert!(swapped[0][2] > 200 && swapped[2][0] > 200, "{swapped:?}");
}
