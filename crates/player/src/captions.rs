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

/// The track to show, or none, and whether captions show at all. A new track needs `refill` when
/// the player is paused.
pub fn select(core: &Core, sid: Option<u32>, visible: bool) -> Result<(), Error> {
    let sid = sid.map_or_else(|| "no".to_owned(), |s| s.to_string());
    core.set_property("sid", &sid)?;
    core.set_property("sub-visibility", if visible { "yes" } else { "no" })
}

/// While paused mpv does not always read the cue under the playhead of a track selected just now,
/// and then shows nothing. A seek to the same frame reads it, but not from the demuxer cache,
/// which can lack the new track while mpv still fills it: so the cache goes first.
pub fn refill(core: &Core) -> Result<(), Error> {
    // Absolute: without its buffers mpv counts a relative seek from the last seek.
    let Some(pos) = core.property_f64("time-pos") else {
        return Ok(());
    };
    core.command(&["drop-buffers"])?;
    let pos = format!("{:.6}", pos.max(0.0));
    core.command(&["seek", &pos, "absolute+exact"])
}

/// The text of the cue on screen now, for the checks of the tests. Empty between cues.
pub fn text(core: &Core) -> Option<String> {
    core.property_string("sub-text")
}

/// The style and position options of the settings, applied to a running core.
pub fn apply_style(core: &Core, options: &[(String, String)]) -> Result<(), Error> {
    for (k, v) in options {
        core.set_property(k, v)?;
    }
    Ok(())
}
