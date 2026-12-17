//! Zoom and pan of the picture, as mpv's own video properties. mpv applies them in the render
//! pass, so the plain picture and the alpha views zoom the same way.

use crate::core::{Core, Error};

/// `zoom` is 1 at fit. `center` is the video point in the middle of the view, 0 to 1 on each axis.
/// `video-zoom` is a power of two. `video-pan` is in fractions of the scaled video, and a
/// positive value moves the picture right or down, which shows the left or top part.
pub fn properties(zoom: f64, center: (f64, f64)) -> [(&'static str, String); 3] {
    [
        ("video-zoom", format!("{}", zoom.max(1.0).log2())),
        ("video-pan-x", format!("{}", 0.5 - center.0)),
        ("video-pan-y", format!("{}", 0.5 - center.1)),
    ]
}

/// Sets the framing on a running core.
pub fn apply(core: &Core, zoom: f64, center: (f64, f64)) -> Result<(), Error> {
    for (name, value) in properties(zoom, center) {
        core.set_property(name, &value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(p: &[(&str, String); 3], name: &str) -> f64 {
        p.iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
            .parse()
            .unwrap()
    }

    #[test]
    fn fit_is_zero_zoom_and_no_pan() {
        let p = properties(1.0, (0.5, 0.5));
        assert_eq!(value(&p, "video-zoom"), 0.0);
        assert_eq!(value(&p, "video-pan-x"), 0.0);
        assert_eq!(value(&p, "video-pan-y"), 0.0);
    }

    #[test]
    fn zoom_is_log2_and_a_left_view_pans_right() {
        let p = properties(16.0, (0.25, 0.75));
        assert_eq!(value(&p, "video-zoom"), 4.0);
        assert_eq!(value(&p, "video-pan-x"), 0.25);
        assert_eq!(value(&p, "video-pan-y"), -0.25);
    }

    #[test]
    fn a_zoom_below_fit_is_fit() {
        assert_eq!(value(&properties(0.2, (0.5, 0.5)), "video-zoom"), 0.0);
    }
}
