//! The operator's values over the color tags: mpv's `format` filter under the label `color`. It
//! has no pixel format and does not convert, so it only changes how the renderer and the LUT
//! filter read the samples. The file and the decoder do not change.

use crate::core::{Core, Error};
use anyplay_probe::ColorOverrides;

const LABEL: &str = "color";

/// The `vf` entry, or `None` when each value is AUTO.
pub fn filter(o: &ColorOverrides) -> Option<String> {
    let args: Vec<String> = [
        ("colormatrix", o.matrix),
        ("colorlevels", o.range),
        ("primaries", o.primaries),
        ("gamma", o.transfer),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some(format!("{k}={}", v?)))
    .collect();
    (!args.is_empty()).then(|| format!("@{LABEL}:format={}", args.join(":")))
}

/// Puts the values on a running core. mpv shows the frame again, so a stopped picture changes
/// too. `pre` puts the filter before the LUT, and changes it in place when it is there already.
pub fn apply(core: &Core, o: &ColorOverrides) -> Result<(), Error> {
    match filter(o) {
        Some(f) => core.command(&["vf", "pre", &f]),
        None => {
            let _ = core.command(&["vf", "remove", &format!("@{LABEL}")]);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_has_only_the_values_that_are_set() {
        let mut o = ColorOverrides::default();
        assert_eq!(filter(&o), None);
        o.matrix = Some("bt.2020-ncl");
        assert_eq!(
            filter(&o).as_deref(),
            Some("@color:format=colormatrix=bt.2020-ncl")
        );
        o.range = Some("full");
        o.primaries = Some("bt.2020");
        o.transfer = Some("pq");
        assert_eq!(
            filter(&o).as_deref(),
            Some(
                "@color:format=colormatrix=bt.2020-ncl:colorlevels=full:primaries=bt.2020:gamma=pq"
            )
        );
    }
}
