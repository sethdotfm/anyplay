//! NDI sources in the device list (ticket 123). The sources come from the helper program
//! (ADR 0013); this module only shapes them like cameras.

use crate::{AudioInput, Camera, Devices};
use anyplay_ndi_client::protocol::SourceInfo;

/// Keeps a source's id apart from camera ids. The pairing memory keys on it.
pub const ID_PREFIX: &str = "ndi:";

pub fn is_ndi(camera: &Camera) -> bool {
    camera.unique_id.starts_with(ID_PREFIX)
}

/// The NDI name of the source, for `open_source`.
pub fn source_name(camera: &Camera) -> Option<&str> {
    camera.unique_id.strip_prefix(ID_PREFIX)
}

/// Adds the sources after the other entries, grouped by computer and sorted by name. A source
/// has no mode list: the sender sets the format. Its audio is an input with the same id.
pub fn merge(mut devices: Devices, sources: &[SourceInfo]) -> Devices {
    let mut sorted: Vec<&SourceInfo> = sources.iter().collect();
    sorted.sort_by(|a, b| (a.host(), a.source()).cmp(&(b.host(), b.source())));
    for s in sorted {
        let id = format!("{ID_PREFIX}{}", s.name);
        let name = format!("NDI  \u{2009}  {}  \u{2009}  {}", s.host(), s.source());
        devices.audio_inputs.push(AudioInput {
            name: format!("{name}  \u{2009}  AUDIO"),
            unique_id: id.clone(),
        });
        devices.cameras.push(Camera {
            name,
            unique_id: id,
            modes: Vec::new(),
        });
    }
    devices
}

/// The system list plus the sources that the helper at `helper` finds. A helper that does not
/// start or answer in time adds nothing: the operator sees the cameras and nothing breaks.
pub fn list_devices_with_ndi(
    helper: Option<&std::path::Path>,
) -> Result<Devices, crate::ListError> {
    let devices = crate::list_devices()?;
    let Some(program) = helper else {
        return Ok(devices);
    };
    // NDI discovery needs a moment on the network; 3 s finds the sources of a normal LAN.
    let timeout = std::time::Duration::from_secs(3);
    let sources = anyplay_ndi_client::helper::Helper::start(program, &[], timeout)
        .and_then(|mut h| h.list_sources(timeout))
        .unwrap_or_default();
    Ok(merge(devices, &sources))
}
