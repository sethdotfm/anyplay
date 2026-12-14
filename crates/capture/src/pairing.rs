//! Which audio input goes with a camera by default.

use crate::AudioInput;

/// A pairing that the operator chose earlier, keyed by camera name in the settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remembered {
    NoAudio,
    Input(String),
}

/// Index into `inputs`, or `None` for NO AUDIO.
///
/// A remembered choice wins when its input is still present. Otherwise the input whose name
/// contains the camera name is chosen, and an exact match beats a longer name.
pub fn default_audio_input(
    camera_name: &str,
    inputs: &[AudioInput],
    remembered: Option<&Remembered>,
) -> Option<usize> {
    match remembered {
        Some(Remembered::NoAudio) => return None,
        Some(Remembered::Input(name)) => {
            if let Some(i) = inputs.iter().position(|a| a.name == *name) {
                return Some(i);
            }
        }
        None => {}
    }
    let camera = camera_name.trim().to_lowercase();
    if camera.is_empty() {
        return None;
    }
    let lower: Vec<String> = inputs.iter().map(|a| a.name.to_lowercase()).collect();
    lower
        .iter()
        .position(|n| *n == camera)
        .or_else(|| lower.iter().position(|n| n.contains(&camera)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(names: &[&str]) -> Vec<AudioInput> {
        names
            .iter()
            .map(|n| AudioInput {
                name: n.to_string(),
                unique_id: format!("id-{n}"),
            })
            .collect()
    }

    #[test]
    fn pairing_by_name() {
        let list = inputs(&["MacBook Pro Microphone", "Cam Link 4K"]);
        assert_eq!(default_audio_input("Cam Link 4K", &list, None), Some(1));
    }

    #[test]
    fn pairing_none() {
        let list = inputs(&["MacBook Pro Microphone", "NDI Audio"]);
        assert_eq!(default_audio_input("Cam Link 4K", &list, None), None);
        assert_eq!(default_audio_input("Cam Link 4K", &[], None), None);
    }

    #[test]
    fn pairing_remembered_wins() {
        let list = inputs(&["MacBook Pro Microphone", "Cam Link 4K"]);
        let r = Remembered::Input("MacBook Pro Microphone".into());
        assert_eq!(default_audio_input("Cam Link 4K", &list, Some(&r)), Some(0));
    }

    #[test]
    fn pairing_remembered_missing_falls_back_to_name_rule() {
        let list = inputs(&["MacBook Pro Microphone", "Cam Link 4K"]);
        let r = Remembered::Input("Unplugged Mic".into());
        assert_eq!(default_audio_input("Cam Link 4K", &list, Some(&r)), Some(1));
    }

    #[test]
    fn pairing_remembered_no_audio_wins() {
        let list = inputs(&["Cam Link 4K"]);
        assert_eq!(
            default_audio_input("Cam Link 4K", &list, Some(&Remembered::NoAudio)),
            None
        );
    }

    #[test]
    fn pairing_ignores_case_and_matches_a_longer_input_name() {
        let list = inputs(&["Built-in", "cam link 4k (USB audio)"]);
        assert_eq!(default_audio_input("Cam Link 4K", &list, None), Some(1));
    }

    #[test]
    fn pairing_prefers_exact_name_over_earlier_longer_name() {
        let list = inputs(&["Cam Link 4K Pro", "Cam Link 4K"]);
        assert_eq!(default_audio_input("Cam Link 4K", &list, None), Some(1));
    }

    #[test]
    fn pairing_empty_camera_name_selects_nothing() {
        let list = inputs(&["Mic"]);
        assert_eq!(default_audio_input("", &list, None), None);
        assert_eq!(default_audio_input("  ", &list, None), None);
    }
}
