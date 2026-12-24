//! Camera and audio input enumeration. See ADR 0011.

use std::time::Duration;

mod access;
pub mod aja;
pub mod color;
pub mod decklink;
#[cfg(target_os = "macos")]
mod macos;
mod modes;
pub mod ndi;
pub mod pairing;
pub mod url;
mod windows;

pub use access::{Media, Pending, Requester, SystemRequester};

/// System permission for one kind of input. `Denied` includes parental or MDM restriction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    NotDetermined,
    Denied,
    Granted,
}

/// A frame size and rate that a camera offers. `fps` is the exact value the device reports (29.97 stays 29.97).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// `None` when the device reports no format that FFmpeg takes by name.
    pub format: Option<url::PixelFormat>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// The name FFmpeg's avfoundation input matches. Shown to the operator.
    pub name: String,
    /// Stable across plug cycles, unlike FFmpeg's index. Keys the remembered pairing.
    pub unique_id: String,
    /// Largest picture first, then highest rate. No duplicates.
    pub modes: Vec<Mode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioInput {
    pub name: String,
    pub unique_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Devices {
    pub cameras: Vec<Camera>,
    pub audio_inputs: Vec<AudioInput>,
    pub camera_permission: Permission,
    pub audio_permission: Permission,
    /// `unique_id` of each camera that another application holds. macOS only.
    pub busy: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ListError {
    /// The platform call did not return in time. The worker thread is left behind.
    TimedOut,
    /// The worker thread panicked or could not start.
    Failed,
    /// No enumeration backend for this platform yet.
    Unsupported,
}

impl std::fmt::Display for ListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ListError::TimedOut => "device list timed out",
            ListError::Failed => "device list failed",
            ListError::Unsupported => "device list is not supported on this platform",
        })
    }
}

impl std::error::Error for ListError {}

/// Long enough for a slow USB bus, short enough that a selector never looks frozen.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);

/// Lists devices and reports permission. Never opens a device and never asks for permission,
/// so it cannot show a prompt. Returns within `DEFAULT_TIMEOUT`.
pub fn list_devices() -> Result<Devices, ListError> {
    list_devices_with_timeout(DEFAULT_TIMEOUT)
}

pub fn list_devices_with_timeout(timeout: Duration) -> Result<Devices, ListError> {
    run_bounded(timeout, platform_list)
}

/// Runs `work` on its own thread so a blocked system call cannot block the caller.
fn run_bounded<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce() -> Result<T, ListError> + Send + 'static,
) -> Result<T, ListError> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("capture-list".into())
        .spawn(move || {
            let _ = tx.send(work());
        })
        .map_err(|_| ListError::Failed)?;
    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(ListError::TimedOut),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(ListError::Failed),
    }
}

#[cfg(target_os = "macos")]
fn platform_list() -> Result<Devices, ListError> {
    Ok(macos::list())
}

#[cfg(windows)]
fn platform_list() -> Result<Devices, ListError> {
    Ok(windows::list())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn platform_list() -> Result<Devices, ListError> {
    Err(ListError::Unsupported)
}

/// Groups by aspect ratio, largest picture first, highest rate first, no repeats.
pub(crate) fn normalize_modes(modes: Vec<Mode>) -> Vec<Mode> {
    modes::normalize(modes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, fps: f64) -> Mode {
        Mode {
            width,
            height,
            fps,
            format: None,
        }
    }

    #[test]
    fn types_compile_on_both_platforms() {
        let devices = Devices {
            cameras: vec![Camera {
                name: "Cam".into(),
                unique_id: "id".into(),
                modes: vec![mode(1280, 720, 30.0)],
            }],
            audio_inputs: vec![AudioInput {
                name: "Mic".into(),
                unique_id: "m".into(),
            }],
            camera_permission: Permission::NotDetermined,
            audio_permission: Permission::Granted,
            busy: Vec::new(),
        };
        assert_eq!(devices.clone(), devices);
        assert_eq!(ListError::TimedOut.to_string(), "device list timed out");
    }

    /// What `list_devices` promises: an answer inside its limit. A busy runner can take longer
    /// than the limit to list, and TIMED OUT is then the right answer.
    #[cfg(any(target_os = "macos", windows))]
    pub(crate) fn listed_or_timed_out(
        result: Result<Devices, ListError>,
        start: std::time::Instant,
    ) {
        assert!(
            matches!(result, Ok(_) | Err(ListError::TimedOut)),
            "{result:?}"
        );
        let slack = Duration::from_secs(2);
        assert!(
            start.elapsed() < DEFAULT_TIMEOUT + slack,
            "took {:?}",
            start.elapsed()
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn list_does_not_panic_without_devices() {
        let start = std::time::Instant::now();
        listed_or_timed_out(list_devices(), start);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn permission_state_reported() {
        let devices = list_devices().expect("list returns");
        for p in [devices.camera_permission, devices.audio_permission] {
            assert!(matches!(
                p,
                Permission::NotDetermined | Permission::Denied | Permission::Granted
            ));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn listing_never_asks_for_permission() {
        // requestAccess is the only call that shows the system prompt.
        assert!(!include_str!("macos.rs").contains("requestAccess"));
    }

    #[test]
    fn blocked_call_times_out_instead_of_hanging() {
        let start = std::time::Instant::now();
        let result: Result<(), ListError> = run_bounded(Duration::from_millis(100), || {
            std::thread::sleep(Duration::from_secs(5));
            Ok(())
        });
        assert_eq!(result, Err(ListError::TimedOut));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn finished_call_returns_its_value() {
        assert_eq!(run_bounded(Duration::from_secs(1), || Ok(7)), Ok(7));
    }

    #[test]
    fn panicking_call_is_reported_not_propagated() {
        let result: Result<(), ListError> =
            run_bounded(Duration::from_secs(1), || panic!("platform call blew up"));
        assert_eq!(result, Err(ListError::Failed));
    }

    #[test]
    fn modes_sort_largest_first_then_fastest() {
        let sorted = normalize_modes(vec![
            mode(640, 480, 30.0),
            mode(1920, 1080, 15.0),
            mode(1280, 720, 30.0),
            mode(1920, 1080, 30.0),
        ]);
        assert_eq!(
            sorted,
            vec![
                mode(1920, 1080, 30.0),
                mode(1920, 1080, 15.0),
                mode(1280, 720, 30.0),
                mode(640, 480, 30.0)
            ]
        );
    }

    #[test]
    fn modes_drop_repeats_but_keep_ntsc_apart_from_30() {
        let sorted = normalize_modes(vec![
            mode(1280, 720, 30.0),
            mode(1280, 720, 30.0),
            mode(1280, 720, 29.97),
        ]);
        assert_eq!(sorted, vec![mode(1280, 720, 30.0), mode(1280, 720, 29.97)]);
    }

    #[test]
    fn no_modes_stay_empty() {
        assert!(normalize_modes(vec![]).is_empty());
    }
}
