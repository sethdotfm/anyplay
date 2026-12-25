use anyplay_app::measure::{RealTools, Tools};
use anyplay_jobs::CancelToken;
use std::process::Command;

/// The full ffmpeg that makes the sample. The shipped one has no lavfi source or encoder, and
/// on the Windows runner it is first on PATH.
fn ref_ffmpeg() -> std::ffi::OsString {
    std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into())
}

#[test]
#[ignore = "long"]
fn letterboxed_sample_reports_its_bars() {
    let dir = std::env::temp_dir().join(format!("anyplay-letterbox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("letterbox.mkv");
    // A 320x136 picture on a 320x180 frame: 22 black rows above and below.
    let made = Command::new(ref_ffmpeg())
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=320x136:rate=25:duration=3,pad=320:180:0:22:black")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&file)
        .status()
        .expect("ffmpeg starts");
    assert!(made.success());

    let tools = RealTools::locate(None);
    let crop = tools
        .crop(&file, Some(3.0), &CancelToken::new())
        .expect("crop step")
        .expect("a rectangle");
    let b = anyplay_probe::bars(320, 180, crop);
    // Compression can blur the edge of a bar, so a pixel of slack on each side.
    assert_eq!((b.left, b.right), (0, 0), "{crop:?}");
    assert!((21..=23).contains(&b.top), "{crop:?}");
    assert!((21..=23).contains(&b.bottom), "{crop:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "long"]
fn turned_picture_has_no_bars() {
    let dir = std::env::temp_dir().join(format!("anyplay-turned-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (flat, file) = (dir.join("flat.mp4"), dir.join("turned.mp4"));
    let ok = |c: &mut Command| c.status().expect("ffmpeg starts").success();
    assert!(ok(Command::new(ref_ffmpeg())
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=320x180:rate=25:duration=1")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&flat)));
    // A phone clip: coded 320x180, with a display matrix that turns it.
    assert!(ok(Command::new(ref_ffmpeg())
        .args(["-y", "-v", "error", "-display_rotation", "90", "-i"])
        .arg(&flat)
        .args(["-c", "copy"])
        .arg(&file)));

    let crop = RealTools::locate(None)
        .crop(&file, Some(1.0), &CancelToken::new())
        .expect("crop step")
        .expect("a rectangle");
    // The header gives the coded size, so the rectangle must be in the same frame.
    assert_eq!((crop.width, crop.height), (320, 180), "{crop:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
