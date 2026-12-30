//! The device lists of `anyplay-capture` as the sources of the CAMERA panel (SPEC 7.11). A new
//! kind of source joins here.

use crate::live::Memory;
use anyplay_capture::url::PixelFormat;
use anyplay_capture::{AudioInput, Camera, Devices, Mode, Permission};
use anyplay_ui::source::{AudioChoice, Color, Formats, Source, SourceKind, SourceMode, Sources};

pub fn kind(unique_id: &str) -> SourceKind {
    if unique_id.starts_with(anyplay_capture::aja::ID_PREFIX) {
        SourceKind::Card
    } else if unique_id.starts_with(anyplay_capture::ndi::ID_PREFIX) {
        SourceKind::Ndi
    } else {
        SourceKind::Camera
    }
}

fn color(format: PixelFormat) -> Color {
    match format {
        PixelFormat::Uyvy422 => Color::Uyvy,
        PixelFormat::Yuyv422 => Color::Yuyv,
        PixelFormat::Yvyu422 => Color::Yvyu,
        PixelFormat::Nv12 => Color::Nv12,
        PixelFormat::Yuv420p => Color::Planar420,
        PixelFormat::Bgr0 => Color::Bgra,
        PixelFormat::Zrgb => Color::Argb,
        PixelFormat::Bgr24 => Color::Bgr24,
        PixelFormat::Rgb24 => Color::Rgb24,
        PixelFormat::Rgb565 => Color::Rgb565,
        PixelFormat::Rgb555 => Color::Rgb555,
    }
}

pub fn source_mode(m: &Mode) -> SourceMode {
    SourceMode {
        width: m.width,
        height: m.height,
        fps: m.fps,
        color: m.format.map(color),
    }
}

fn source_modes(camera: &Camera) -> Vec<SourceMode> {
    camera.modes.iter().map(source_mode).collect()
}

/// The place of the mode to open: `want`, the nearest the camera has to it, or with no wish the
/// best one. Zero when the camera lists none.
pub fn mode_index(camera: &Camera, want: Option<SourceMode>) -> usize {
    let modes = source_modes(camera);
    anyplay_ui::source::default_mode(&modes, want)
        .and_then(|m| modes.iter().position(|x| *x == m))
        .unwrap_or(0)
}

/// The audio inputs that can go with `camera`, as places in the list. A card or an NDI source
/// has its own sound only, under its own id.
pub fn audio_for(devices: &Devices, camera: &Camera) -> Vec<usize> {
    let own = kind(&camera.unique_id) != SourceKind::Camera;
    devices
        .audio_inputs
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            if own {
                a.unique_id == camera.unique_id
            } else {
                kind(&a.unique_id) == SourceKind::Camera
            }
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn audio_choice(a: &AudioInput) -> AudioChoice {
    AudioChoice {
        id: a.unique_id.clone(),
        name: a.name.clone(),
    }
}

/// The name in the DEVICE list. NDI names a source by computer and source already.
pub fn name(camera: &Camera) -> String {
    camera
        .unique_id
        .strip_prefix(anyplay_capture::ndi::ID_PREFIX)
        .unwrap_or(&camera.name)
        .to_owned()
}

/// Every source of the lists. `in_use` and `list_failed` are for the session to add.
pub fn view(devices: &Devices, memory: &Memory) -> Sources {
    let list = devices
        .cameras
        .iter()
        .enumerate()
        .map(|(i, camera)| {
            let kind = kind(&camera.unique_id);
            let paired = crate::live::for_camera(devices, memory, i).audio;
            Source {
                id: camera.unique_id.clone(),
                kind,
                name: name(camera),
                formats: if kind == SourceKind::Ndi {
                    Formats::FromSource
                } else {
                    Formats::Modes(source_modes(camera))
                },
                audio: audio_for(devices, camera)
                    .into_iter()
                    .map(|a| audio_choice(&devices.audio_inputs[a]))
                    .collect(),
                last_mode: memory.mode(&camera.unique_id).map(|m| source_mode(&m)),
                missing_audio: memory.missing_audio(devices, camera).map(str::to_owned),
                default_audio: paired.map(|a| devices.audio_inputs[a].unique_id.clone()),
                busy: devices.busy.contains(&camera.unique_id),
                playable: kind != SourceKind::Card,
            }
        })
        .collect();
    Sources {
        list,
        last: memory.last_camera().map(str::to_owned),
        camera_denied: devices.camera_permission == Permission::Denied,
        audio_denied: devices.audio_permission == Permission::Denied,
        ..Sources::default()
    }
}
