//! Live mode: a camera or an audio input opened as an mpv URL with the low-latency options.
//!
//! Opening can hang. On macOS the camera waits for a permission that a terminal cannot answer, and
//! the spike saw it ignore SIGTERM. So the caller checks the permission first, the open has a
//! deadline, and a core that never answers is destroyed on its own thread (`destroy_detached`).
//! Nothing here seeks: a camera has no timeline.

use crate::core::{Core, Error};
use crate::events::{EndReason, Event, LogLine};
use crate::options::{AudioOut, Options, VideoOut};
use anyplay_capture::url::{
    Device, PixelFormat, Platform, UrlError, device_url, lavf_option_string, mode_options,
};
use anyplay_capture::{AudioInput, Camera, Devices, Mode, Permission};
use std::fmt;
use std::time::{Duration, Instant};

/// How long an open may take before it counts as failed.
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(3);

/// How long to collect log lines after a failed open before the error is classified.
const LOG_GRACE: Duration = Duration::from_millis(150);

/// After this long without a result, with the permission not yet decided, the window shows
/// "waiting for camera permission".
pub const PERMISSION_NOTICE_AFTER: Duration = Duration::from_millis(700);

/// Commands that need a timeline. A live session refuses them.
pub const SEEK_COMMANDS: &[&str] = &["seek", "frame-step", "frame-back-step", "revert-seek"];

pub fn is_seek_command(name: &str) -> bool {
    SEEK_COMMANDS.contains(&name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveError {
    /// The device went away, or never was there. SPEC 5.4 "CAMERA DISCONNECTED".
    CameraDisconnected,
    /// The system denies the camera (or does not answer yet). "NO CAMERA PERMISSION".
    NoCameraPermission,
    /// "NO AUDIO INPUT PERMISSION".
    NoAudioInputPermission,
    Other(String),
}

impl fmt::Display for LiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LiveError::CameraDisconnected => f.write_str("camera disconnected"),
            LiveError::NoCameraPermission => f.write_str("no camera permission"),
            LiveError::NoAudioInputPermission => f.write_str("no audio input permission"),
            LiveError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for LiveError {}

/// What was asked for, so that an error can be read in its light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub video: bool,
    pub audio: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    pub camera: Permission,
    pub audio: Permission,
}

/// Messages (from FFmpeg's libavdevice sources and the spike) that say the device is not there.
const NOT_FOUND: &[&str] = &[
    "video device not found",
    "audio device not found",
    "invalid device index",
    "invalid audio device index",
    "could not find video device",
    "could not find audio device",
    "i/o error",
    "no such device",
    "device not found",
    // dshow.c when the system lists no device of that type, as on a PC with no camera.
    "devices (or none found)",
];

const DENIED: &[&str] = &[
    "not authorized",
    "not authorised",
    "permission",
    "access denied",
    "not permitted",
    "access not granted",
    "tcc",
];

/// Reads an open failure. `reason` is mpv's end-of-file error text and `log` is its recent
/// warnings. A device that could not be created while the system has not granted access reads as a
/// permission problem, and so does an open that timed out in that state.
pub fn classify_open_failure(
    reason: &str,
    log: &[LogLine],
    wanted: Wanted,
    perms: Permissions,
) -> LiveError {
    let texts: Vec<String> = log
        .iter()
        .map(|l| l.text.to_ascii_lowercase())
        .chain(std::iter::once(reason.to_ascii_lowercase()))
        .collect();
    let any = |needles: &[&str]| texts.iter().any(|t| needles.iter().any(|n| t.contains(n)));
    let camera_blocked = wanted.video && perms.camera != Permission::Granted;
    let audio_blocked = wanted.audio && perms.audio != Permission::Granted;
    let permission_error = || {
        if camera_blocked {
            LiveError::NoCameraPermission
        } else {
            LiveError::NoAudioInputPermission
        }
    };

    if any(DENIED) && (camera_blocked || audio_blocked) {
        return permission_error();
    }
    if any(&["failed to create av capture input device"]) && (camera_blocked || audio_blocked) {
        return permission_error();
    }
    if any(NOT_FOUND) {
        return LiveError::CameraDisconnected;
    }
    LiveError::Other(reason.to_string())
}

/// The device names that a dshow URL asks for, as `(is_video, name)`. dshow splits the URL on `:`
/// and has no escape, so a name holds no colon (`anyplay-capture::url`).
fn dshow_names(url: &str) -> Vec<(bool, &str)> {
    let Some(rest) = url.strip_prefix("av://dshow:") else {
        return Vec::new();
    };
    rest.split(':')
        .filter_map(|p| match p.split_once('=') {
            Some(("video", n)) => Some((true, n)),
            Some(("audio", n)) => Some((false, n)),
            _ => None,
        })
        .collect()
}

/// True when a dshow URL names a device that the list does not have. A URL with no dshow name
/// is never absent.
pub fn dshow_device_absent(url: &str, devices: &Devices) -> bool {
    dshow_names(url).into_iter().any(|(video, name)| {
        if video {
            !devices
                .cameras
                .iter()
                .any(|c| c.unique_id == name || c.name == name)
        } else {
            !devices
                .audio_inputs
                .iter()
                .any(|a| a.unique_id == name || a.name == name)
        }
    })
}

/// dshow's failure text depends on the system: with some drivers it only says the format is
/// unrecognized. An unclassified dshow failure is a missing device when the device list does not
/// have the device. `list` runs only then, and a list that fails changes nothing.
pub fn refine_dshow_failure(
    e: LiveError,
    url: &str,
    list: impl FnOnce() -> Option<Devices>,
) -> LiveError {
    match e {
        LiveError::Other(_) if !dshow_names(url).is_empty() => match list() {
            Some(d) if dshow_device_absent(url, &d) => LiveError::CameraDisconnected,
            _ => e,
        },
        e => e,
    }
}

/// An open that did not answer in time. While the system has not decided on the permission, the
/// likely cause is the prompt that nobody can answer (the spike saw a hang), so it reads as a
/// permission problem. Otherwise it is an ordinary failure.
pub fn classify_timeout(wanted: Wanted, perms: Permissions) -> LiveError {
    if wanted.video && perms.camera == Permission::NotDetermined {
        LiveError::NoCameraPermission
    } else if wanted.audio && perms.audio == Permission::NotDetermined {
        LiveError::NoAudioInputPermission
    } else {
        LiveError::Other("open timed out".into())
    }
}

/// Set after the low-latency profile, so they win over it. The profile's `video-sync=audio` shows
/// each frame at its time on a clock that starts with the first frame shown, so the frames that
/// the device delivered while the window and the audio output started stay as delay, and a paired
/// audio input holds the picture to its output buffers. `desync` shows a late frame at once.
/// The live latency test measures each option: none other moved the number.
const LOW_LATENCY: &[(&str, &str)] = &[("video-sync", "desync")];

/// What mpv needs to open one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveRequest {
    pub url: String,
    /// `framerate`, `video_size` and the like, for `demuxer-lavf-o`.
    pub lavf_options: Vec<(String, String)>,
    pub wanted: Wanted,
}

impl LiveRequest {
    /// From the device lists of `anyplay-capture`. On macOS FFmpeg addresses a device by its
    /// position in its list (`index`). On Windows the dshow URL takes the alternative name, which
    /// is `unique_id`, because a friendly name may contain a colon.
    pub fn new(
        platform: Platform,
        camera: Option<(&Camera, usize)>,
        audio: Option<(&AudioInput, usize)>,
        mode: Option<&Mode>,
        pixel_format: Option<PixelFormat>,
    ) -> Result<LiveRequest, UrlError> {
        let video = camera.map(|(c, index)| Device {
            name: match platform {
                Platform::Windows => &c.unique_id,
                Platform::MacOs => &c.name,
            },
            index,
        });
        let audio_dev = audio.map(|(a, index)| Device {
            name: match platform {
                Platform::Windows => &a.unique_id,
                Platform::MacOs => &a.name,
            },
            index,
        });
        let url = device_url(platform, video, audio_dev)?;
        let lavf_options = match (camera.is_some(), mode) {
            (true, Some(m)) => mode_options(m, pixel_format),
            _ => Vec::new(),
        };
        Ok(LiveRequest {
            url,
            lavf_options,
            wanted: Wanted {
                video: camera.is_some(),
                audio: audio.is_some(),
            },
        })
    }

    /// The core options: no cache, the low-latency profile and the options that cut latency
    /// further, starts playing at once, and the device options. Seeking is not available, and
    /// `LiveSession` refuses seek commands.
    pub fn options(&self) -> Options {
        let mut extra: Vec<(String, String)> = vec![
            ("profile".into(), "low-latency".into()),
            ("cache".into(), "no".into()),
            ("pause".into(), "no".into()),
            // A lost device ends the stream, and the file must not stay on its last frame.
            ("keep-open".into(), "no".into()),
        ];
        extra.extend(
            LOW_LATENCY
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string())),
        );
        if !self.lavf_options.is_empty() {
            extra.push((
                "demuxer-lavf-o".into(),
                lavf_option_string(&self.lavf_options),
            ));
        }
        Options {
            video_out: if self.wanted.video {
                VideoOut::Render
            } else {
                VideoOut::Null
            },
            audio_out: AudioOut::Default,
            extra,
            ..Options::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEvent {
    /// The open has not finished and the system has not decided on the permission.
    WaitingForPermission,
    /// The first data arrived.
    Opened,
    /// The session is over. The operator opens the device again (no reconnect).
    Failed(LiveError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Opening,
    /// The open failed and the log lines are still coming in.
    Failing,
    Open,
    Failed,
}

/// How a session ended.
#[derive(Debug)]
pub enum Closed {
    /// The core was destroyed here, in this long.
    Destroyed(Duration),
    /// The core did not answer or a render context still holds it. It goes on its own thread.
    Detached(std::thread::JoinHandle<()>),
}

pub struct LiveSession {
    core: Option<Core>,
    request: LiveRequest,
    perms: Permissions,
    state: State,
    started: Instant,
    deadline: Instant,
    notified_waiting: bool,
    timed_out: bool,
    failing: Option<(Instant, String)>,
}

impl fmt::Debug for LiveSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveSession")
            .field("url", &self.request.url)
            .field("state", &self.state)
            .finish()
    }
}

impl LiveSession {
    /// Starts the open and returns at once. A denied permission fails here, with no core made.
    /// Poll for the result.
    pub fn open(
        request: LiveRequest,
        perms: Permissions,
        timeout: Duration,
    ) -> Result<LiveSession, LiveError> {
        let options = request.options();
        Self::open_with(request, options, perms, timeout)
    }

    /// As `open`, with core options of the caller's (headless tests: no video or audio output).
    pub fn open_with(
        request: LiveRequest,
        options: Options,
        perms: Permissions,
        timeout: Duration,
    ) -> Result<LiveSession, LiveError> {
        if request.wanted.video && perms.camera == Permission::Denied {
            return Err(LiveError::NoCameraPermission);
        }
        if request.wanted.audio && perms.audio == Permission::Denied {
            return Err(LiveError::NoAudioInputPermission);
        }
        let core = Core::create(&options).map_err(|e| LiveError::Other(e.to_string()))?;
        core.load_url(&request.url)
            .map_err(|e| LiveError::Other(e.to_string()))?;
        let now = Instant::now();
        Ok(LiveSession {
            core: Some(core),
            request,
            perms,
            state: State::Opening,
            started: now,
            deadline: now + timeout,
            notified_waiting: false,
            timed_out: false,
            failing: None,
        })
    }

    pub fn core(&self) -> Option<&Core> {
        self.core.as_ref()
    }

    pub fn url(&self) -> &str {
        &self.request.url
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    pub fn is_failed(&self) -> bool {
        self.state == State::Failed
    }

    /// Time since the open began.
    pub fn age(&self) -> Duration {
        self.started.elapsed()
    }

    /// A live source has no timeline, so a seek command is refused.
    pub fn command(&self, args: &[&str]) -> Result<(), Error> {
        if args.first().is_some_and(|c| is_seek_command(c)) {
            return Err(Error::BadString(format!(
                "{} is not available in live mode",
                args[0]
            )));
        }
        match &self.core {
            Some(c) => c.command(args),
            None => Err(Error::Unavailable),
        }
    }

    /// Reads core events and the deadline. Call it on each UI update. It never blocks.
    pub fn poll(&mut self) -> Vec<LiveEvent> {
        let mut out = Vec::new();
        let Some(core) = self.core.as_ref() else {
            return out;
        };
        while let Some(ev) = core.next_event(Duration::ZERO) {
            match (self.state, ev) {
                (State::Opening, Event::FileLoaded) => {
                    self.state = State::Open;
                    out.push(LiveEvent::Opened);
                }
                (State::Opening, Event::LoadFailed { reason, .. }) => {
                    self.state = State::Failing;
                    self.failing = Some((Instant::now(), reason));
                }
                (State::Open, Event::PlaybackFailed { reason, .. }) => {
                    self.state = State::Failed;
                    let log = core.log_tail();
                    let e = classify_open_failure(&reason, &log, self.request.wanted, self.perms);
                    // A stream that was running and stops is a lost device, whatever the text.
                    out.push(LiveEvent::Failed(match e {
                        LiveError::Other(_) => LiveError::CameraDisconnected,
                        e => e,
                    }));
                }
                (State::Open, Event::EndFile(EndReason::Eof | EndReason::Stop)) => {
                    self.state = State::Failed;
                    out.push(LiveEvent::Failed(LiveError::CameraDisconnected));
                }
                _ => {}
            }
        }
        if self.state == State::Failing
            && let Some((at, reason)) = self.failing.as_ref()
            && at.elapsed() >= LOG_GRACE
        {
            // mpv delivers the log lines that explain a failure after the failure event.
            let log = core.log_tail();
            let e = classify_open_failure(reason, &log, self.request.wanted, self.perms);
            // On the UI thread, once, and only for an unclassified dshow failure; the bound
            // keeps the strip from freezing on a slow bus.
            let e = refine_dshow_failure(e, &self.request.url, || {
                anyplay_capture::list_devices_with_timeout(Duration::from_millis(500)).ok()
            });
            self.failing = None;
            self.state = State::Failed;
            out.push(LiveEvent::Failed(e));
        }
        if self.state == State::Opening {
            let age = self.started.elapsed();
            if !self.notified_waiting
                && age >= PERMISSION_NOTICE_AFTER
                && self.request.wanted.video
                && self.perms.camera == Permission::NotDetermined
            {
                self.notified_waiting = true;
                out.push(LiveEvent::WaitingForPermission);
            }
            if Instant::now() >= self.deadline {
                self.state = State::Failed;
                self.timed_out = true;
                out.push(LiveEvent::Failed(classify_timeout(
                    self.request.wanted,
                    self.perms,
                )));
            }
        }
        out
    }

    /// Ends the session. A core that is open or failed with an answer is destroyed here, and one
    /// that is still opening or timed out (it may never answer) goes to its own thread, as does a core that a render
    /// context still holds.
    pub fn close(mut self) -> Closed {
        let Some(core) = self.core.take() else {
            return Closed::Destroyed(Duration::ZERO);
        };
        if self.timed_out || self.state == State::Opening {
            return Closed::Detached(core.destroy_detached());
        }
        match core.destroy() {
            Ok(d) => Closed::Destroyed(d),
            Err(core) => Closed::Detached(core.destroy_detached()),
        }
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        // A session dropped without `close` must not block the caller on a stuck core.
        if let Some(core) = self.core.take() {
            let _ = core.destroy_detached();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::LogLevel;

    fn line(text: &str) -> LogLine {
        LogLine {
            level: LogLevel::Error,
            prefix: "ffmpeg/demuxer".into(),
            text: text.into(),
        }
    }

    fn perms(camera: Permission, audio: Permission) -> Permissions {
        Permissions { camera, audio }
    }

    const GRANTED: Permissions = Permissions {
        camera: Permission::Granted,
        audio: Permission::Granted,
    };
    const CAM: Wanted = Wanted {
        video: true,
        audio: false,
    };

    fn camera(name: &str, unique: &str) -> Camera {
        Camera {
            name: name.into(),
            unique_id: unique.into(),
            modes: vec![],
        }
    }

    #[test]
    fn live_options() {
        let r = LiveRequest {
            url: "av://avfoundation:0".into(),
            lavf_options: vec![("framerate".into(), "30".into())],
            wanted: CAM,
        };
        let pairs = r.options().pairs();
        let get = |k: &str| {
            pairs
                .iter()
                .rev()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("profile"), Some("low-latency"));
        assert_eq!(get("cache"), Some("no"));
        assert_eq!(get("pause"), Some("no"));
        assert_eq!(get("keep-open"), Some("no"));
        assert_eq!(get("demuxer-lavf-o"), Some("framerate=30"));
        // The profile comes before the options that must win over it.
        let pos = |k: &str| pairs.iter().position(|(n, _)| n == k).unwrap();
        assert!(pos("profile") < pos("cache"));
        // The fixed options stay: no config, no scripts.
        assert_eq!(get("config"), Some("no"));
        // No seek commands.
        for c in SEEK_COMMANDS {
            assert!(is_seek_command(c));
        }
        assert!(!is_seek_command("set"));
    }

    fn last<'a>(pairs: &'a [(String, String)], k: &str) -> Option<&'a str> {
        pairs
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }

    fn pos(pairs: &[(String, String)], k: &str) -> usize {
        pairs.iter().rposition(|(n, _)| n == k).unwrap()
    }

    #[test]
    fn a_camera_with_access_never_blames_the_audio_input() {
        // The operator refused the audio input before, and now opens the camera alone.
        let no_audio = perms(Permission::Granted, Permission::Denied);
        for text in [
            "Permission denied",
            "Failed to create AV capture input device",
        ] {
            assert_eq!(
                classify_open_failure("loading failed", &[line(text)], CAM, no_audio),
                LiveError::Other("loading failed".into()),
                "{text}"
            );
        }
    }

    #[test]
    fn live_options_for_low_latency() {
        for wanted in [
            CAM,
            Wanted {
                video: true,
                audio: true,
            },
        ] {
            let r = LiveRequest {
                url: "av://avfoundation:0".into(),
                lavf_options: vec![("framerate".into(), "30".into())],
                wanted,
            };
            let pairs = r.options().pairs();
            // The profile sets `video-sync=audio`: a frame waits for its time on the clock that
            // started at the first frame shown, and a slow start stays as delay.
            assert_eq!(last(&pairs, "video-sync"), Some("desync"));
            for (k, v) in LOW_LATENCY {
                assert_eq!(last(&pairs, k), Some(*v), "{k}");
                assert!(
                    pos(&pairs, "profile") < pos(&pairs, k),
                    "{k} must come after the profile"
                );
            }
        }
    }

    #[test]
    fn live_audio_pairing_keeps_video_clock() {
        let paired = LiveRequest {
            url: "av://avfoundation:0:1".into(),
            lavf_options: vec![],
            wanted: Wanted {
                video: true,
                audio: true,
            },
        };
        let pairs = paired.options().pairs();
        // Video follows its own clock, not the audio output and its buffers.
        assert_eq!(last(&pairs, "video-sync"), Some("desync"));
        // Audio still plays, so the meter tap gets every sample.
        assert_eq!(paired.options().audio_out, AudioOut::Default);
        assert_ne!(last(&pairs, "aid"), Some("no"));
        assert_ne!(last(&pairs, "audio"), Some("no"));
    }

    #[test]
    fn audio_only_has_no_video_output() {
        let r = LiveRequest {
            url: "av://avfoundation::2".into(),
            lavf_options: vec![],
            wanted: Wanted {
                video: false,
                audio: true,
            },
        };
        assert_eq!(r.options().video_out, VideoOut::Null);
        assert!(
            !r.options()
                .pairs()
                .iter()
                .any(|(k, _)| k == "demuxer-lavf-o")
        );
    }

    #[test]
    fn live_error_classification() {
        let none: &[LogLine] = &[];
        // Device missing: libavdevice's own texts.
        for text in [
            "Video device not found",
            "Invalid device index",
            "Audio device not found",
            "Invalid audio device index",
        ] {
            assert_eq!(
                classify_open_failure("could not open", &[line(text)], CAM, GRANTED),
                LiveError::CameraDisconnected,
                "{text}"
            );
        }
        // Spike text: a mode the camera does not offer is not a lost device.
        let spike = "Selected framerate (29.970030) is not supported by the device.";
        assert_eq!(
            classify_open_failure(
                "Failed to recognize file format.",
                &[line(spike)],
                CAM,
                GRANTED
            ),
            LiveError::Other("Failed to recognize file format.".into())
        );
        // Permission: the capture device could not be created while access is not granted.
        let denied = [line(
            "Failed to create AV capture input device: Cannot Open",
        )];
        assert_eq!(
            classify_open_failure(
                "x",
                &denied,
                CAM,
                perms(Permission::Denied, Permission::Granted)
            ),
            LiveError::NoCameraPermission
        );
        assert_eq!(
            classify_open_failure(
                "x",
                &denied,
                CAM,
                perms(Permission::NotDetermined, Permission::Granted)
            ),
            LiveError::NoCameraPermission
        );
        // The same text with access granted is something else.
        assert_eq!(
            classify_open_failure("x", &denied, CAM, GRANTED),
            LiveError::Other("x".into())
        );
        // Microphone only.
        let mic = Wanted {
            video: false,
            audio: true,
        };
        assert_eq!(
            classify_open_failure(
                "x",
                &[line("not authorized to capture audio")],
                mic,
                perms(Permission::Granted, Permission::Denied)
            ),
            LiveError::NoAudioInputPermission
        );
        // A timeout while access is undecided is a permission wait.
        assert_eq!(
            classify_open_failure(
                "open timed out",
                none,
                CAM,
                perms(Permission::NotDetermined, Permission::Granted)
            ),
            LiveError::Other("open timed out".into()),
        );
        assert_eq!(
            classify_open_failure("", none, CAM, GRANTED),
            LiveError::Other(String::new())
        );
    }

    fn devices(camera: Option<(&str, &str)>) -> Devices {
        Devices {
            cameras: camera
                .map(|(name, id)| Camera {
                    name: name.into(),
                    unique_id: id.into(),
                    modes: vec![],
                })
                .into_iter()
                .collect(),
            audio_inputs: vec![],
            camera_permission: Permission::Granted,
            audio_permission: Permission::Granted,
            busy: Vec::new(),
        }
    }

    #[test]
    fn dshow_texts_from_windows_classify_as_not_found() {
        // dshow.c: the system lists no video device, and the named one is not among those listed.
        for text in [
            "Could not enumerate video devices (or none found).",
            "Could not enumerate audio only devices (or none found).",
            "Could not find video device with name [anyplay no such camera] among source devices of type video.",
        ] {
            assert_eq!(
                classify_open_failure("unrecognized file format", &[line(text)], CAM, GRANTED),
                LiveError::CameraDisconnected,
                "{text}"
            );
        }
        // A COM failure is not a missing device.
        assert_eq!(
            classify_open_failure(
                "unrecognized file format",
                &[line("Could not enumerate system devices.")],
                CAM,
                GRANTED
            ),
            LiveError::Other("unrecognized file format".into())
        );
    }

    #[test]
    fn dshow_failure_with_the_device_absent_is_disconnected() {
        let url = "av://dshow:video=anyplay no such camera";
        let other = || LiveError::Other("unrecognized file format".into());
        let present = devices(Some(("Cam", "anyplay no such camera")));
        // Nothing listed: the device is absent.
        assert_eq!(
            refine_dshow_failure(other(), url, || Some(devices(None))),
            LiveError::CameraDisconnected
        );
        // Listed by its alternative name or its friendly name: the failure is something else.
        assert_eq!(
            refine_dshow_failure(other(), url, || Some(present)),
            other()
        );
        let by_name = devices(Some(("anyplay no such camera", "@device_pnp_x")));
        assert_eq!(
            refine_dshow_failure(other(), url, || Some(by_name)),
            other()
        );
        // A list that did not come back changes nothing.
        assert_eq!(refine_dshow_failure(other(), url, || None), other());
        // Not a dshow URL, or already classified: the list is not read.
        let never = || -> Option<Devices> { panic!("listed") };
        assert_eq!(
            refine_dshow_failure(other(), "av://avfoundation:99", never),
            other()
        );
        assert_eq!(
            refine_dshow_failure(LiveError::NoCameraPermission, url, never),
            LiveError::NoCameraPermission
        );
    }

    #[test]
    fn dshow_names_split_video_and_audio() {
        assert_eq!(
            dshow_names("av://dshow:video=@device_pnp_a:audio=Mic (USB)"),
            [(true, "@device_pnp_a"), (false, "Mic (USB)")]
        );
        assert!(dshow_names("av://avfoundation:0").is_empty());
    }

    #[test]
    fn request_uses_index_on_macos_and_unique_id_on_windows() {
        let cam = camera("FaceTime HD Camera", "@device_pnp_\\\\?\\usb#vid");
        let mode = Mode {
            width: 1280,
            height: 720,
            fps: 30.0,
            format: None,
        };
        let mac =
            LiveRequest::new(Platform::MacOs, Some((&cam, 0)), None, Some(&mode), None).unwrap();
        assert_eq!(mac.url, "av://avfoundation:0");
        assert_eq!(
            mac.lavf_options,
            vec![
                ("framerate".to_string(), "30".to_string()),
                ("video_size".to_string(), "1280x720".to_string())
            ]
        );
        let win =
            LiveRequest::new(Platform::Windows, Some((&cam, 0)), None, Some(&mode), None).unwrap();
        assert_eq!(win.url, "av://dshow:video=@device_pnp_\\\\?\\usb#vid");
        assert!(mac.wanted.video && !mac.wanted.audio);
    }

    #[test]
    fn request_with_audio_only() {
        let mic = AudioInput {
            name: "MacBook Pro Microphone".into(),
            unique_id: "BuiltInMic".into(),
        };
        let r = LiveRequest::new(Platform::MacOs, None, Some((&mic, 2)), None, None).unwrap();
        assert_eq!(r.url, "av://avfoundation::2");
        assert!(r.lavf_options.is_empty());
        assert_eq!(
            r.wanted,
            Wanted {
                video: false,
                audio: true
            }
        );
        assert!(LiveRequest::new(Platform::MacOs, None, None, None, None).is_err());
    }
}
