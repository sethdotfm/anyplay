//! The LUT of the picture: the FFmpeg `lut3d` filter in mpv's video chain, under the label `lut`.
//! mpv's own `lut` option belongs to `vo=gpu-next` only. The libmpv render API draws with the
//! `gpu` renderer, which has no such option, so the option is accepted and does nothing (ADR 0012).
//! The filter works on the encoded RGB values, which is what a log to Rec.709 table expects. The
//! audio tap and the scans read the file, not this chain.

use crate::core::{Core, Error};
use crate::options::Options;
use std::path::Path;

const LABEL: &str = "lut";

/// FFmpeg unescapes the graph twice: the graph parser takes off the quotes, then the filter's
/// option parser splits on `:`. So `:` and `'` are escaped for the option parser, and the quotes
/// are for the graph parser. A backslash becomes `/`; Windows accepts both.
fn graph(path: &Path) -> String {
    let p = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', r"\'")
        .replace(':', r"\:")
        .replace('\'', r"'\''");
    format!("lut3d=file='{p}':interp=tetrahedral")
}

/// The `vf` entry that applies the LUT. mpv's `%n%` form takes the graph without more quoting.
pub fn filter(path: &Path) -> String {
    let g = graph(path);
    format!("@{LABEL}:lavfi=graph=%{}%{g}", g.len())
}

/// Options for a core that starts with the LUT already set. No path gives none. Before the start
/// mpv takes only the plain option name; `vf-append` is for its command line.
pub fn options(path: Option<&Path>) -> Vec<(&'static str, String)> {
    path.map(|p| ("vf", filter(p))).into_iter().collect()
}

/// The LUT option in `base`, for a live source that takes nothing else from `base.extra`.
pub fn from_base(base: &Options) -> Option<(String, String)> {
    let label = format!("@{LABEL}:");
    base.extra
        .iter()
        .find(|(k, v)| k == "vf" && v.starts_with(&label))
        .cloned()
}

/// Sets or removes the LUT on a running core, and leaves the other filters alone. The old filter
/// goes first, so a failed new one still gives the plain picture.
pub fn apply(core: &Core, path: Option<&Path>) -> Result<(), Error> {
    let _ = core.command(&["vf", "remove", &format!("@{LABEL}")]);
    if let Some(p) = path {
        core.command(&["vf", "add", &filter(p)])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_makes_a_labelled_lut3d_filter() {
        let f = filter(Path::new("/tmp/a b.cube"));
        let g = "lut3d=file='/tmp/a b.cube':interp=tetrahedral";
        assert_eq!(f, format!("@lut:lavfi=graph=%{}%{g}", g.len()));
    }

    #[test]
    fn a_windows_path_escapes_its_colon_and_uses_slashes() {
        let g = graph(Path::new(r"C:\luts\it's.cube"));
        assert_eq!(g, r"lut3d=file='C\:/luts/it\'\''s.cube':interp=tetrahedral");
    }

    #[test]
    fn no_path_gives_no_option() {
        assert!(options(None).is_empty());
    }
}
