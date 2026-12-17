//! The one list of words that stand in place of a value, or that say the player supplied or doubts it.
//! Each shows in `theme::now().status_warn`. Moving the no-data words to `status-idle` is a change to `tone` only.

use crate::labels;
use crate::theme;
use egui::Color32;

const WORDS: [&str; 18] = [
    labels::NOT_SET,
    labels::NOT_IN_HEADER,
    labels::STATS_NOT_AVAILABLE,
    labels::TIMECODE_NOT_SET,
    labels::ASSUMED,
    labels::VFR_LIKELY,
    labels::VFR,
    labels::TONE_MAPPED_TO_SDR,
    labels::HDR_TONE_MAPPED,
    labels::DISPLAY_CORRECTION_ON,
    labels::CONFLICT,
    labels::ASPECT_CONFLICT,
    labels::FIELD_CONFLICT,
    labels::LOSS,
    labels::NO_CUES,
    labels::NOT_SUPPORTED,
    labels::UNDEFINED,
    labels::UNKNOWN_CODE,
];

/// NONE and NO AUDIO are facts about the file, so they are not here.
pub fn is_caution_value(word: &str) -> bool {
    WORDS.contains(&word)
}

/// The color of a value word, or `None` when it has no caution color.
pub fn color(word: &str) -> Option<Color32> {
    is_caution_value(word).then_some(theme::now().status_warn)
}
