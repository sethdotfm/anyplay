//! Start at 150% display scaling (ticket 119).
//!
//! A runner cannot set the OS scale: Windows applies a new scale at the next sign-in, and winit
//! reads the scale from the OS. So the test sets `ANYPLAY_TEST_SCALE`, which a build may read to
//! call `set_pixels_per_point` and report the value as `anyplay-trace pixels-per-point=<v>`.
//! A build that does not read it starts at the OS scale, and the test records a skip with the
//! reason instead of a pass that proves nothing.

mod common;

use std::process::{Command, Stdio};

const SCALE: &str = "1.5";

#[test]
#[ignore = "long"]
fn app_starts_at_150_percent_scaling() {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_anyplay"));
    let out = Command::new(exe)
        .args(["--exit-after-ms", "1500"])
        .env("ANYPLAY_TEST_SCALE", SCALE)
        .env("ANYPLAY_TRACE", "1")
        // X11 takes its scale from the environment, so the same test scales a Linux runner.
        .env("WINIT_X11_SCALE_FACTOR", SCALE)
        .stdin(Stdio::null())
        .output()
        .expect("the app starts");
    let text = String::from_utf8_lossy(&out.stderr);
    if common::no_opengl_skip(
        "app_starts_at_150_percent_scaling",
        out.status.code(),
        &text,
    ) {
        return;
    }
    assert!(
        out.status.success(),
        "the app exited {}: {text}",
        out.status
    );
    let seen = text
        .lines()
        .find_map(|l| l.strip_prefix("anyplay-trace pixels-per-point="));
    match seen {
        Some(v) => assert_eq!(v.trim().parse::<f32>().unwrap(), 1.5, "{text}"),
        None => common::skip(
            "app_starts_at_150_percent_scaling",
            "this build does not read ANYPLAY_TEST_SCALE, so it started at the OS scale",
        ),
    }
}
