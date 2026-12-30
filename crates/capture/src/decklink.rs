//! DeckLink cards in the device list. The cards come from the helper program (ADR 0013), and
//! this module only shapes them like cameras. It never starts a process.

use crate::{AudioInput, Camera, Devices, Mode, normalize_modes};
use anyplay_decklink_client::protocol::{DeviceInfo, ModeInfo};

/// Keeps a card's id apart from the ids of cameras. The pairing memory keys on it.
pub const ID_PREFIX: &str = "decklink:";

pub fn is_decklink(camera: &Camera) -> bool {
    camera.unique_id.starts_with(ID_PREFIX)
}

/// The helper's id of the card, for `open_input`.
pub fn device_id(camera: &Camera) -> Option<&str> {
    camera.unique_id.strip_prefix(ID_PREFIX)
}

fn to_mode(m: &ModeInfo) -> Mode {
    Mode {
        width: m.width,
        height: m.height,
        fps: m.fps(),
        format: None,
    }
}

/// The modes that the card reports, sorted like the modes of a camera. A progressive mode
/// comes before an interlaced one of the same size and rate, so it is the one that shows.
fn modes(card: &DeviceInfo) -> Vec<Mode> {
    let mut sorted: Vec<&ModeInfo> = card.modes.iter().collect();
    sorted.sort_by_key(|m| m.interlaced);
    normalize_modes(sorted.into_iter().map(to_mode).collect())
}

/// The card's own id for a mode of its list, or `None` when the card has no such mode.
pub fn mode_id(card: &DeviceInfo, mode: Mode) -> Option<&str> {
    let same = |m: &&ModeInfo| {
        let m = to_mode(m);
        m.width == mode.width
            && m.height == mode.height
            && (m.fps * 1000.0).round() == (mode.fps * 1000.0).round()
    };
    let mut found: Vec<&ModeInfo> = card.modes.iter().filter(same).collect();
    found.sort_by_key(|m| m.interlaced);
    found.first().map(|m| m.id.as_str())
}

/// Adds each card that can capture, after the cameras, with its embedded audio as an input.
/// Permission stays as the system reported it: DeckLink needs none.
pub fn merge(mut devices: Devices, cards: &[DeviceInfo]) -> Devices {
    for card in cards.iter().filter(|c| c.input) {
        let id = format!("{ID_PREFIX}{}", card.id);
        devices.cameras.push(Camera {
            name: card.name.clone(),
            unique_id: id.clone(),
            modes: modes(card),
        });
        if card.audio_channels > 0 {
            devices.audio_inputs.push(AudioInput {
                name: format!(
                    "{}  \u{2009}  SDI AUDIO  \u{2009}  {} CH",
                    card.name, card.audio_channels
                ),
                unique_id: id,
            });
        }
    }
    devices
}

/// The system list plus the cards of the helper at `helper`. A helper that does not start, or
/// does not answer in time, adds no cards: the operator sees the cameras and nothing breaks.
pub fn list_devices_with_decklink(
    helper: Option<&std::path::Path>,
) -> Result<Devices, crate::ListError> {
    let devices = crate::list_devices()?;
    let Some(program) = helper else {
        return Ok(devices);
    };
    let timeout = std::time::Duration::from_secs(2);
    let cards = anyplay_decklink_client::helper::Helper::start(program, &[], timeout)
        .and_then(|mut h| h.list_devices(timeout))
        .unwrap_or_default();
    Ok(merge(devices, &cards))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Permission;
    use anyplay_decklink_client::protocol::{DeviceInfo, ModeInfo};

    fn mode(id: &str, w: u32, h: u32, num: u32, den: u32, interlaced: bool) -> ModeInfo {
        ModeInfo {
            id: id.into(),
            width: w,
            height: h,
            fps_num: num,
            fps_den: den,
            interlaced,
        }
    }

    /// What the fake helper reports: unsorted, with a repeat.
    fn card() -> DeviceInfo {
        DeviceInfo {
            id: "fake0".into(),
            name: "Fake DeckLink".into(),
            input: true,
            output: true,
            key_fill: true,
            modes: vec![
                mode("HD720p50", 1280, 720, 50, 1, false),
                mode("HD1080i5994", 1920, 1080, 30000, 1001, true),
                mode("HD1080p25", 1920, 1080, 25, 1, false),
                mode("HD1080p2997", 1920, 1080, 30000, 1001, false),
            ],
            audio_channels: 16,
        }
    }

    fn native() -> Devices {
        Devices {
            cameras: vec![Camera {
                name: "FaceTime HD Camera".into(),
                unique_id: "builtin".into(),
                modes: vec![Mode {
                    width: 1280,
                    height: 720,
                    fps: 30.0,
                    format: None,
                }],
            }],
            audio_inputs: vec![AudioInput {
                name: "Built-in Microphone".into(),
                unique_id: "mic".into(),
            }],
            camera_permission: Permission::Granted,
            audio_permission: Permission::Denied,
            busy: Vec::new(),
        }
    }

    #[test]
    fn decklink_inputs_show_in_the_device_list() {
        let merged = merge(native(), &[card()]);
        // Cameras first, then the cards. Nothing native is lost or changed.
        assert_eq!(merged.cameras.len(), 2);
        assert_eq!(merged.cameras[0], native().cameras[0]);
        let dl = &merged.cameras[1];
        assert_eq!(dl.name, "Fake DeckLink");
        assert_eq!(dl.unique_id, "decklink:fake0");
        assert!(is_decklink(dl));
        assert!(!is_decklink(&merged.cameras[0]));
        assert_eq!(device_id(dl), Some("fake0"));
        assert_eq!(merged.camera_permission, Permission::Granted);
        assert_eq!(merged.audio_permission, Permission::Denied);
        // The embedded audio is an input of its own, with its channel count.
        assert_eq!(merged.audio_inputs.len(), 2);
        assert!(
            merged.audio_inputs[1].name.contains("16 CH"),
            "{:?}",
            merged.audio_inputs[1]
        );
        assert_eq!(merged.audio_inputs[1].unique_id, "decklink:fake0");
    }

    #[test]
    fn a_card_without_input_is_not_a_camera() {
        let mut out_only = card();
        out_only.input = false;
        let merged = merge(native(), &[out_only]);
        assert_eq!(merged.cameras, native().cameras);
        assert_eq!(merged.audio_inputs, native().audio_inputs);
    }

    #[test]
    fn a_card_without_audio_adds_no_audio_input() {
        let mut silent = card();
        silent.audio_channels = 0;
        let merged = merge(native(), &[silent]);
        assert_eq!(merged.cameras.len(), 2);
        assert_eq!(merged.audio_inputs, native().audio_inputs);
    }

    #[test]
    fn decklink_30_and_29_97_open_their_own_mode() {
        let mut card = card();
        card.modes = vec![
            mode("HD1080p30", 1920, 1080, 30, 1, false),
            mode("HD1080p2997", 1920, 1080, 30000, 1001, false),
        ];
        let modes = merge(native(), &[card.clone()]).cameras[1].modes.clone();
        let ids: Vec<_> = modes.iter().map(|m| mode_id(&card, *m)).collect();
        assert_eq!(ids, [Some("HD1080p30"), Some("HD1080p2997")]);
    }

    #[test]
    fn no_cards_leave_the_list_as_it_was() {
        assert_eq!(merge(native(), &[]), native());
    }

    #[test]
    fn decklink_modes_are_the_cards_modes_sorted_like_cameras() {
        let merged = merge(native(), &[card()]);
        let modes = &merged.cameras[1].modes;
        let fps = 30000.0 / 1001.0;
        assert_eq!(
            modes,
            &[
                Mode {
                    width: 1920,
                    height: 1080,
                    fps,
                    format: None
                },
                Mode {
                    width: 1920,
                    height: 1080,
                    fps: 25.0,
                    format: None
                },
                Mode {
                    width: 1280,
                    height: 720,
                    fps: 50.0,
                    format: None
                },
            ]
        );
        // Only the card's modes: nothing invented, and 1080i and 1080p at 29.97 show once.
        assert_eq!(modes.len(), 3);
        // The chosen mode maps back to the card's own id, the progressive one first.
        assert_eq!(mode_id(&card(), modes[0]), Some("HD1080p2997"));
        assert_eq!(mode_id(&card(), modes[2]), Some("HD720p50"));
        assert_eq!(
            mode_id(
                &card(),
                Mode {
                    width: 640,
                    height: 480,
                    fps: 30.0,
                    format: None
                }
            ),
            None
        );
    }
}
