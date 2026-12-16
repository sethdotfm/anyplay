//! The LUT of the picture: mpv's own `lut` option (ADR 0012). The OpenGL renderer applies it on
//! the GPU as the last step of the picture, so the decoded frames, the audio tap and the scans
//! never see it. `lut-type=native` hands the LUT the video's own encoded values, which is what a
//! log to Rec.709 table expects.

use crate::core::{Core, Error};
use std::path::Path;

/// The options that set (`Some`) or remove (`None`) the LUT. An empty `lut` is no LUT.
pub fn options(path: Option<&Path>) -> [(&'static str, String); 2] {
    [
        ("lut-type", "native".to_owned()),
        (
            "lut",
            path.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
    ]
}

/// Sets the LUT on a running core. mpv reloads it at the next frame it draws.
pub fn apply(core: &Core, path: Option<&Path>) -> Result<(), Error> {
    for (name, value) in options(path) {
        core.set_property(name, &value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_sets_lut_and_a_native_type() {
        let o = options(Some(Path::new("/tmp/a b.cube")));
        assert_eq!(o[0], ("lut-type", "native".to_owned()));
        assert_eq!(o[1], ("lut", "/tmp/a b.cube".to_owned()));
    }

    #[test]
    fn no_path_empties_lut() {
        let o = options(None);
        assert_eq!(o[1], ("lut", String::new()));
    }
}
