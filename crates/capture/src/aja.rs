//! AJA card inputs in the device list (ticket 122). The cards come from `anyplay-aja`'s card
//! layer; this module only shapes them like cameras.

use crate::{AudioInput, Camera, Devices, Mode, normalize_modes};
use anyplay_aja::{CardInfo, CardLayer, Listing, ModeInfo};

/// Keeps a card input's id apart from camera ids. The pairing memory keys on it.
pub const ID_PREFIX: &str = "aja:";

pub fn is_aja(camera: &Camera) -> bool {
    camera.unique_id.starts_with(ID_PREFIX)
}

/// The card serial and the input (from 0) of an entry.
pub fn input_of(camera: &Camera) -> Option<(&str, u32)> {
    let rest = camera.unique_id.strip_prefix(ID_PREFIX)?;
    let (serial, input) = rest.rsplit_once('/')?;
    Some((serial, input.parse().ok()?))
}

fn to_mode(m: &ModeInfo) -> Mode {
    Mode {
        width: m.width,
        height: m.height,
        fps: m.fps(),
        format: None,
    }
}

/// The card's own modes, sorted like a camera's. Progressive comes before interlaced of the
/// same size and rate, so it is the one that stays.
fn modes(card: &CardInfo) -> Vec<Mode> {
    let mut sorted: Vec<&ModeInfo> = card.modes.iter().collect();
    sorted.sort_by_key(|m| m.interlaced);
    normalize_modes(sorted.into_iter().map(to_mode).collect())
}

/// The SDK's name of the format for a mode of the list, or `None` when the card has no such mode.
pub fn mode_id(card: &CardInfo, mode: Mode) -> Option<&str> {
    let millis = |fps: f64| (fps * 1000.0).round();
    card.modes
        .iter()
        .filter(|m| {
            m.width == mode.width && m.height == mode.height && millis(m.fps()) == millis(mode.fps)
        })
        .min_by_key(|m| m.interlaced)
        .map(|m| m.id.as_str())
}

/// Adds each card input after the cameras, with the embedded audio as an input of the same id.
/// Without the driver the list is unchanged. Permission stays as the system reported it.
pub fn merge(mut devices: Devices, listing: &Listing) -> Devices {
    for card in listing.cards() {
        let modes = modes(card);
        for input in 0..card.inputs {
            let name = if card.inputs > 1 {
                format!("{} \u{b7} IN {}", card.name, input + 1)
            } else {
                card.name.clone()
            };
            let id = format!("{ID_PREFIX}{}/{input}", card.serial);
            if card.audio_channels > 0 {
                devices.audio_inputs.push(AudioInput {
                    name: format!("{name} \u{b7} SDI AUDIO \u{b7} {} CH", card.audio_channels),
                    unique_id: id.clone(),
                });
            }
            devices.cameras.push(Camera {
                name,
                unique_id: id,
                modes: modes.clone(),
            });
        }
    }
    devices
}

/// The system list plus the inputs that `layer` sees.
pub fn list_devices_with_aja(layer: &dyn CardLayer) -> Result<Devices, crate::ListError> {
    Ok(merge(crate::list_devices()?, &layer.list()))
}

/// The system list plus the AJA inputs. Without the `anyplay_aja` library or the driver, this
/// is the system list.
pub fn list_devices_with_cards() -> Result<Devices, crate::ListError> {
    list_devices_with_aja(&*anyplay_aja::system_layer())
}
