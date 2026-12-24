//! Shared by the window tests that start the real binary.
#![allow(dead_code)]

pub mod rig;

use std::io::Write;

/// Records a skip for the job summary of `cargo xtask test-long`.
pub fn skip(test: &str, reason: &str) {
    eprintln!("skipped {test}: {reason}");
    if let Some(path) = std::env::var_os("ANYPLAY_SKIP_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = f.write_all(format!("{test}: {reason}\n").as_bytes());
    }
}

/// True, after recording a skip, when the app exited because the driver has no OpenGL 2 (a CI
/// runner with only Microsoft's GDI OpenGL 1.1). Any other failure returns false.
pub fn no_opengl_skip(test: &str, code: Option<i32>, output: &str) -> bool {
    let hit = code != Some(0)
        && output.contains("anyplay: cannot open the window")
        && anyplay_app::dialog::is_no_opengl(output);
    if hit {
        skip(test, "the window cannot open: no OpenGL 2 driver");
    }
    hit
}
