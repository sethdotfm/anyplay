//! A window that cannot open must say so. The Windows build has no console, so stderr is unseen.

use crate::cli::Cli;
use anyplay_ui::labels;

/// eframe's text when the driver has no OpenGL 2. Tests also use it to tell this one failure
/// from a real one, so it must match the exact text of egui_glow.
pub fn is_no_opengl(error: &str) -> bool {
    error.to_ascii_lowercase().contains("requires opengl 2")
}

/// A flag variable is on when it is set, not empty and not "0".
fn flag_on(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

fn env_flag(key: &str) -> bool {
    flag_on(std::env::var_os(key).as_deref())
}

/// Tests and CI must never wait on a modal box.
fn quiet(cli: &Cli, env: impl Fn(&str) -> bool) -> bool {
    cli.is_test_run()
        || ["ANYPLAY_TRACE", "ANYPLAY_NO_DIALOG", "CI"]
            .iter()
            .any(|k| env(k))
}

/// True for a test, bench or CI run: no box may show, and the window opens at its fixed size.
pub fn is_quiet(cli: &Cli) -> bool {
    quiet(cli, env_flag)
}

/// The text of the box for this open failure, or `None` for no box.
pub fn text_for(error: &str, cli: &Cli, env: impl Fn(&str) -> bool) -> Option<&'static str> {
    (is_no_opengl(error) && !quiet(cli, env)).then_some(labels::NO_OPENGL)
}

/// Shows the box on Windows. macOS keeps the message on stderr.
pub fn window_failed(error: &str, cli: &Cli) {
    if let Some(text) = text_for(error, cli, env_flag) {
        message_box(text);
    }
}

/// Shows a modal error box. Only Windows has one: macOS keeps the message on stderr.
#[cfg(windows)]
pub fn message_box(text: &str) {
    const MB_OK_ICON_ERROR: u32 = 0x10;
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; no owner window.
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(text), wide("AnyPlay"));
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK_ICON_ERROR,
        )
    };
}

#[cfg(not(windows))]
pub fn message_box(_text: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    // The text that GitHub's windows-latest runner (GDI OpenGL 1.1) gave.
    const WIN_ERROR: &str = "egui_glow: OpenGL: egui_glow requires opengl 2.0+.";
    const NONE: fn(&str) -> bool = |_| false;

    #[test]
    fn a_flag_is_on_when_set_and_not_zero() {
        use std::ffi::OsStr;
        assert!(flag_on(Some(OsStr::new("1"))));
        assert!(flag_on(Some(OsStr::new("yes"))));
        for off in [None, Some(OsStr::new("")), Some(OsStr::new("0"))] {
            assert!(!flag_on(off), "{off:?}");
        }
    }

    #[test]
    fn is_quiet_follows_the_cli_flags() {
        assert!(is_quiet(&Cli {
            exit_after_ms: Some(1),
            ..Cli::default()
        }));
    }

    #[test]
    fn no_opengl_is_told_from_other_failures() {
        assert!(is_no_opengl(WIN_ERROR));
        assert!(is_no_opengl("OpenGL: egui_glow requires OpenGL 2.0+."));
        assert!(!is_no_opengl("failed to create the context"));
    }

    #[test]
    fn dialog_text_is_the_no_opengl_label_only_for_no_opengl() {
        let cli = Cli::default();
        assert_eq!(text_for(WIN_ERROR, &cli, NONE), Some(labels::NO_OPENGL));
        assert_eq!(text_for("failed to create the context", &cli, NONE), None);
    }

    #[test]
    fn dialog_is_off_for_tests_and_ci() {
        let cli = Cli::default();
        for key in ["ANYPLAY_TRACE", "ANYPLAY_NO_DIALOG", "CI"] {
            assert_eq!(text_for(WIN_ERROR, &cli, |k| k == key), None, "{key}");
        }
        let flags = [
            Cli {
                exit_after_first_frame: true,
                ..Cli::default()
            },
            Cli {
                exit_after_ms: Some(1),
                ..Cli::default()
            },
            Cli {
                check_play: true,
                ..Cli::default()
            },
            Cli {
                screenshot: Some("a.ppm".into()),
                ..Cli::default()
            },
            Cli {
                release_cycles: Some(1),
                ..Cli::default()
            },
        ];
        for cli in flags {
            assert_eq!(text_for(WIN_ERROR, &cli, NONE), None, "{cli:?}");
        }
    }
}
