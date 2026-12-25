//! Live mode (SPEC 5, 7.11): which camera opens, the memory of choices, the open watcher and the
//! mapping of a live error to the fault strip. The mpv side is in `mpv_player`, the session in
//! `session`.

use crate::sources::{audio_for, kind, mode_index, source_mode};
use anyplay_capture::ndi;
use anyplay_capture::pairing::{Remembered, default_audio_input};
use anyplay_capture::url::{PixelFormat, Platform};
use anyplay_capture::{
    AudioInput, Camera, Devices, ListError, Media, Mode, Pending, Permission, Requester,
};
use anyplay_player::live::{
    LiveError, LiveRequest, Permissions, Wanted, classify_open_failure, classify_timeout,
};
use anyplay_player::{EndReason, Event, LogLine};
use anyplay_ui::model::FaultKind;
use anyplay_ui::source::SourceKind;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// After a failed open, mpv's log lines that explain it still arrive. Matches the player crate.
const LOG_GRACE: Duration = Duration::from_millis(150);

/// The device lists. A trait so that tests need no camera. A slow bus can hold a call for
/// seconds, so the list before an open is read on its own thread.
pub trait Capture: Send + Sync {
    fn devices(&self) -> Result<Devices, ListError>;
}

pub struct SystemCapture;

impl Capture for SystemCapture {
    fn devices(&self) -> Result<Devices, ListError> {
        anyplay_capture::aja::list_devices_with_cards()
    }
}

/// The default requester: it never shows a prompt and answers `Denied`, so a session that was not
/// given the system requester cannot ask the operator for anything. The window installs
/// `anyplay_capture::SystemRequester` through `Session::with_access`.
pub struct NoAccess;

impl Requester for NoAccess {
    fn request(&self, _media: Media) -> Pending {
        Pending::ready(Permission::Denied)
    }
}

/// The accesses that the system has not decided on yet and that this open needs. Camera first.
pub fn undecided(wanted: Wanted, perms: Permissions) -> Vec<Media> {
    let mut need = Vec::new();
    if wanted.video && perms.camera == Permission::NotDetermined {
        need.push(Media::Camera);
    }
    if wanted.audio && perms.audio == Permission::NotDetermined {
        need.push(Media::Microphone);
    }
    need
}

/// What a refused request reads as in the fault strip.
pub fn refused(media: Media) -> LiveError {
    match media {
        Media::Camera => LiveError::NoCameraPermission,
        Media::Microphone => LiveError::NoAudioInputPermission,
    }
}

/// A list that could not be read is the same to the operator as no devices.
pub fn empty_devices() -> Devices {
    Devices {
        cameras: Vec::new(),
        audio_inputs: Vec::new(),
        camera_permission: Permission::NotDetermined,
        audio_permission: Permission::NotDetermined,
        busy: Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
struct Prefs {
    mode: Option<Mode>,
    audio: Option<Remembered>,
}

/// What the operator chose before. Keyed by `unique_id`, which survives a plug cycle. The
/// settings file (SPEC 7.12) saves and loads it through `last_camera`, `prefs` and `restore`.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    last: Option<String>,
    prefs: HashMap<String, Prefs>,
}

impl Memory {
    pub fn last_camera(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// The mode that the operator opened last on this camera.
    pub fn mode(&self, unique_id: &str) -> Option<Mode> {
        self.prefs.get(unique_id)?.mode
    }

    /// The camera that OPEN CAMERA opens next time.
    pub fn remember_camera(&mut self, camera: &Camera) {
        // OPEN CAMERA comes back to a camera: an NDI source is opened from the list.
        if !ndi::is_ndi(camera) {
            self.last = Some(camera.unique_id.clone());
        }
    }

    /// The name of the paired input while the list does not have it.
    pub fn missing_audio(&self, devices: &Devices, camera: &Camera) -> Option<&str> {
        match self.prefs.get(&camera.unique_id)?.audio.as_ref()? {
            Remembered::Input(name) if !devices.audio_inputs.iter().any(|a| a.name == *name) => {
                Some(name)
            }
            _ => None,
        }
    }

    /// The mode alone. The pairing stays for when its input is back.
    pub fn remember_mode(&mut self, camera: &Camera, mode: Option<Mode>) {
        self.remember_camera(camera);
        self.prefs.entry(camera.unique_id.clone()).or_default().mode = mode;
    }

    /// An explicit choice of the CAMERA panel. NO AUDIO is a choice too, so a pairing by name
    /// does not come back against it.
    pub fn remember_choice(
        &mut self,
        camera: &Camera,
        mode: Option<Mode>,
        audio: Option<&AudioInput>,
    ) {
        self.remember_camera(camera);
        self.prefs.insert(
            camera.unique_id.clone(),
            Prefs {
                mode,
                audio: Some(match audio {
                    Some(a) => Remembered::Input(a.name.clone()),
                    None => Remembered::NoAudio,
                }),
            },
        );
    }
}

impl Memory {
    /// For the settings file. Cameras and inputs are named by what the lists give.
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::{Value, json};
        let cameras: serde_json::Map<String, Value> = self
            .prefs
            .iter()
            .map(|(id, p)| {
                let mut o = serde_json::Map::new();
                if let Some(m) = p.mode {
                    o.insert("mode".into(), json!([m.width, m.height, m.fps]));
                    // Apart from "mode", so an older build still reads the file.
                    if let Some(f) = m.format {
                        o.insert("color".into(), json!(f.ffmpeg_name()));
                    }
                }
                match &p.audio {
                    Some(Remembered::NoAudio) => {
                        o.insert("no_audio".into(), json!(true));
                    }
                    Some(Remembered::Input(n)) => {
                        o.insert("audio".into(), json!(n));
                    }
                    None => {}
                }
                (id.clone(), Value::Object(o))
            })
            .collect();
        json!({ "last_camera": self.last, "cameras": cameras })
    }

    /// A part that is not what it should be is left out: a damaged file loses its memory, never
    /// the session.
    pub fn from_json(v: &serde_json::Value) -> Memory {
        let mut m = Memory {
            last: v
                .get("last_camera")
                .and_then(|x| x.as_str())
                .map(str::to_owned),
            prefs: HashMap::new(),
        };
        let Some(cameras) = v.get("cameras").and_then(|x| x.as_object()) else {
            return m;
        };
        for (id, o) in cameras {
            let mode = o.get("mode").and_then(|x| x.as_array()).and_then(|a| {
                Some(Mode {
                    width: u32::try_from(a.first()?.as_u64()?).ok()?,
                    height: u32::try_from(a.get(1)?.as_u64()?).ok()?,
                    fps: a.get(2)?.as_f64()?,
                    format: o
                        .get("color")
                        .and_then(|x| x.as_str())
                        .and_then(PixelFormat::from_name),
                })
            });
            let audio = if o.get("no_audio").and_then(|x| x.as_bool()) == Some(true) {
                Some(Remembered::NoAudio)
            } else {
                o.get("audio")
                    .and_then(|x| x.as_str())
                    .map(|n| Remembered::Input(n.to_owned()))
            };
            m.prefs.insert(id.clone(), Prefs { mode, audio });
        }
        m
    }
}

/// Indexes into the device lists that were read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub camera: usize,
    /// Into the camera's modes. Zero when the camera lists none.
    pub mode: usize,
    pub audio: Option<usize>,
}

/// A card input is in the lists but not in the system's, so its index names another device.
fn is_card(unique_id: &str) -> bool {
    unique_id.starts_with(anyplay_capture::aja::ID_PREFIX)
}

/// OPEN CAMERA: the remembered camera if it is still there, else the first one. `None` when
/// there is no camera. A card input cannot play yet, so only the operator picks one.
pub fn choose(devices: &Devices, memory: &Memory) -> Option<Selection> {
    let find = |want: &dyn Fn(&Camera) -> bool| {
        devices
            .cameras
            .iter()
            .position(|c| !is_card(&c.unique_id) && !ndi::is_ndi(c) && want(c))
    };
    let camera = memory
        .last
        .as_deref()
        .and_then(|id| find(&|c| c.unique_id == id))
        .or_else(|| find(&|_| true))?;
    Some(for_camera(devices, memory, camera))
}

/// The remembered mode and pairing of a camera, else its best mode and the pairing by name.
pub fn for_camera(devices: &Devices, memory: &Memory, camera: usize) -> Selection {
    let cam = &devices.cameras[camera];
    let prefs = memory.prefs.get(&cam.unique_id);
    let mode = mode_index(cam, prefs.and_then(|p| p.mode).map(|m| source_mode(&m)));
    let allowed = audio_for(devices, cam);
    let inputs: Vec<AudioInput> = allowed
        .iter()
        .map(|i| devices.audio_inputs[*i].clone())
        .collect();
    let remembered = prefs.and_then(|p| p.audio.as_ref());
    // A card or an NDI source has its own sound, whatever its name.
    let audio = if kind(&cam.unique_id) != SourceKind::Camera && remembered.is_none() {
        allowed.first().copied()
    } else {
        default_audio_input(&cam.name, &inputs, remembered).map(|i| allowed[i])
    };
    Selection {
        camera,
        mode,
        audio,
    }
}

/// The devices of an open in a newer list, by `unique_id`: on macOS the open names a device by
/// its place, and that moves when another device comes or goes. `None` when one is gone. A mode
/// that the camera no longer lists gives the nearest one that it has.
pub fn find_again(
    devices: &Devices,
    camera: &Camera,
    mode: Option<Mode>,
    audio: Option<&AudioInput>,
) -> Option<Selection> {
    let index = devices
        .cameras
        .iter()
        .position(|c| c.unique_id == camera.unique_id)?;
    let audio = match audio {
        Some(a) => Some(audio_index(devices, a)?),
        None => None,
    };
    let mode = mode_index(&devices.cameras[index], mode.map(|m| source_mode(&m)));
    Some(Selection {
        camera: index,
        mode,
        audio,
    })
}

fn audio_index(devices: &Devices, audio: &AudioInput) -> Option<usize> {
    devices
        .audio_inputs
        .iter()
        .position(|a| a.unique_id == audio.unique_id)
}

/// An NDI source plays with its own audio or with none, and its audio plays with nothing else.
pub fn pair_ok(camera: &Camera, audio: Option<&AudioInput>) -> bool {
    audio.is_none_or(|a| {
        a.unique_id == camera.unique_id
            || !(ndi::is_ndi(camera) || a.unique_id.starts_with(ndi::ID_PREFIX))
    })
}

pub fn request(devices: &Devices, s: Selection) -> Result<LiveRequest, LiveError> {
    let camera = &devices.cameras[s.camera];
    let audio = s
        .audio
        .and_then(|i| devices.audio_inputs.get(i).map(|a| (a, i)));
    if is_card(&camera.unique_id) || audio.is_some_and(|(a, _)| is_card(&a.unique_id)) {
        return Err(LiveError::Other("a card input cannot play yet".into()));
    }
    if !pair_ok(camera, audio.map(|(a, _)| a)) {
        return Err(LiveError::Other("an NDI source takes its own audio".into()));
    }
    if ndi::is_ndi(camera) {
        // The player opens its own stream for it: the URL names the source only.
        return Ok(LiveRequest {
            url: camera.unique_id.clone(),
            lavf_options: Vec::new(),
            wanted: Wanted {
                video: true,
                audio: audio.is_some(),
            },
        });
    }
    LiveRequest::new(
        Platform::current(),
        Some((camera, s.camera)),
        audio,
        camera.modes.get(s.mode),
        camera.modes.get(s.mode).and_then(|m| m.format),
    )
    .map_err(|e| LiveError::Other(e.to_string()))
}

pub fn permissions(d: &Devices) -> Permissions {
    Permissions {
        camera: d.camera_permission,
        audio: d.audio_permission,
    }
}

/// A denied permission fails at once, with no core made.
pub fn denied(wanted: Wanted, perms: Permissions) -> Option<LiveError> {
    if wanted.video && perms.camera == Permission::Denied {
        Some(LiveError::NoCameraPermission)
    } else if wanted.audio && perms.audio == Permission::Denied {
        Some(LiveError::NoAudioInputPermission)
    } else {
        None
    }
}

/// "1920x1080 30 fps", with the exact rate of a fractional mode.
pub fn mode_text(m: &Mode) -> String {
    format!(
        "{}x{} {}",
        m.width,
        m.height,
        anyplay_ui::source::rate_label(m.fps)
    )
}

/// The fault for the strip and the picture area, and the line of reason that goes with it.
/// An open that fails for no known reason names the camera and the mode. It never shows the
/// player's own text, which speaks of files and formats.
pub fn fault(e: &LiveError, camera: &str, mode: Option<&str>) -> (FaultKind, String) {
    match e {
        LiveError::CameraDisconnected => (FaultKind::CameraDisconnected, String::new()),
        LiveError::NoCameraPermission => (FaultKind::NoCameraPermission, String::new()),
        LiveError::NoAudioInputPermission => (FaultKind::NoAudioInputPermission, String::new()),
        LiveError::Other(_) => (
            FaultKind::CannotOpenMode(mode.unwrap_or("THIS MODE").to_uppercase()),
            camera.to_owned(),
        ),
    }
}

/// The request for the audio input alone, which runs when the video input fails to open. `None`
/// when the input is gone.
pub fn audio_only_request(devices: &Devices, audio: &AudioInput) -> Option<LiveRequest> {
    let index = audio_index(devices, audio)?;
    LiveRequest::new(Platform::current(), None, Some((audio, index)), None, None).ok()
}

#[derive(Debug)]
enum Phase {
    Opening,
    /// The open failed and the log lines are still coming in.
    Failing {
        at: Instant,
        reason: String,
    },
    Open,
    Done,
}

/// Reads the core events of one live open and says when it failed, and why. The same rules as
/// the player crate's `LiveSession`, which owns its core and so cannot hold the render context.
#[derive(Debug)]
pub struct Watch {
    wanted: Wanted,
    perms: Permissions,
    deadline: Instant,
    phase: Phase,
}

impl Watch {
    pub fn new(wanted: Wanted, perms: Permissions, now: Instant, timeout: Duration) -> Self {
        Self {
            wanted,
            perms,
            deadline: now + timeout,
            phase: Phase::Opening,
        }
    }

    /// A core event. `log` gives mpv's recent lines, read only when a failure needs them.
    pub fn event(
        &mut self,
        ev: &Event,
        now: Instant,
        log: &dyn Fn() -> Vec<LogLine>,
    ) -> Option<LiveError> {
        match (&self.phase, ev) {
            (Phase::Opening, Event::FileLoaded) => self.phase = Phase::Open,
            (Phase::Opening, Event::LoadFailed { reason, .. }) => {
                self.phase = Phase::Failing {
                    at: now,
                    reason: reason.clone(),
                }
            }
            (Phase::Open, Event::PlaybackFailed { reason, .. }) => {
                self.phase = Phase::Done;
                let e = classify_open_failure(reason, &log(), self.wanted, self.perms);
                // A stream that was running and stops is a lost device, whatever the text.
                return Some(match e {
                    LiveError::Other(_) => LiveError::CameraDisconnected,
                    e => e,
                });
            }
            (Phase::Open, Event::EndFile(EndReason::Eof | EndReason::Stop)) => {
                self.phase = Phase::Done;
                return Some(LiveError::CameraDisconnected);
            }
            _ => {}
        }
        None
    }

    /// The clock: the grace after a failed open, and the open deadline.
    pub fn poll(&mut self, now: Instant, log: &dyn Fn() -> Vec<LogLine>) -> Option<LiveError> {
        match &self.phase {
            Phase::Failing { at, reason } if now.duration_since(*at) >= LOG_GRACE => {
                let e = classify_open_failure(reason, &log(), self.wanted, self.perms);
                self.phase = Phase::Done;
                Some(e)
            }
            Phase::Opening if now >= self.deadline => {
                self.phase = Phase::Done;
                Some(classify_timeout(self.wanted, self.perms))
            }
            _ => None,
        }
    }

    /// True while the open can still fail on a timer, so the window must wake for it.
    pub fn pending(&self) -> bool {
        matches!(self.phase, Phase::Opening | Phase::Failing { .. })
    }
}
