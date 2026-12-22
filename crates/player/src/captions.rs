//! Caption tracks on a core: the track list, `sub-add`, `sid` and `sub-visibility`, and the style
//! options. The options themselves come from `app`, as data. `sub-create-cc-track=no` and
//! `sub-auto=no` are fixed options (`options.rs`): `app` finds the sidecars.

use crate::core::{Core, Error};
use anyplay_probe::{CaptionTrack, caption_tracks_from_mpv};
use std::path::Path;

/// The caption tracks mpv knows now. Embedded 608/708 joins after the first frames.
pub fn tracks(core: &Core) -> Vec<CaptionTrack> {
    core.property_string("track-list")
        .map(|json| caption_tracks_from_mpv(&json))
        .unwrap_or_default()
}

/// Adds a sidecar or a file from OPEN CAPTION FILE as a track named by its file, without selecting it.
pub fn add(core: &Core, path: &Path) -> Result<(), Error> {
    let p = path.to_string_lossy();
    core.command(&["sub-add", &p, "auto"])
}

/// The track to show, or none, and whether captions show at all. Applies at once, also paused.
pub fn select(core: &Core, sid: Option<u32>, visible: bool) -> Result<(), Error> {
    let sid = sid.map_or_else(|| "no".to_owned(), |s| s.to_string());
    core.set_property("sid", &sid)?;
    core.set_property("sub-visibility", if visible { "yes" } else { "no" })
}

/// The style and position options of the settings, applied to a running core.
pub fn apply_style(core: &Core, options: &[(String, String)]) -> Result<(), Error> {
    for (k, v) in options {
        core.set_property(k, v)?;
    }
    Ok(())
}
