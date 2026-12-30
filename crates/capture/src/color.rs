//! The color tags that a camera picture is read with when the camera sets none. Cameras rarely
//! tag their frames, so the reader must pick the matrix, and a wrong pick shows as a color cast.
//! The names are mpv's, and `anyplay-probe` turns them into display names.

/// Pictures this tall or taller are HD.
pub const HD_MIN_HEIGHT: u32 = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tags {
    pub primaries: &'static str,
    pub transfer: &'static str,
    pub matrix: &'static str,
    pub range: &'static str,
}

/// What an untagged camera is read as: BT.709 from 720 lines up, BT.601 below. An RGB frame has
/// no matrix to pick: its channels are red, green and blue as they come, and its range is full.
pub fn assumed_tags(height: u32, rgb: bool) -> Tags {
    let hd = height >= HD_MIN_HEIGHT;
    Tags {
        primaries: if hd { "bt.709" } else { "bt.601-525" },
        transfer: "bt.1886",
        matrix: match (rgb, hd) {
            (true, _) => "rgb",
            (false, true) => "bt.709",
            (false, false) => "bt.601",
        },
        range: if rgb { "full" } else { "limited" },
    }
}

/// True for an FFmpeg pixel format name whose samples are red, green and blue (or alpha).
pub fn is_rgb_format(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["rgb", "bgr", "gbr", "argb", "abgr", "rgba", "bgra"]
        .iter()
        .any(|p| n.starts_with(p) || n.starts_with(&format!("0{p}")))
        || n.ends_with("rgb0")
        || n.ends_with("bgr0")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url::{PixelFormat, mode_options};
    use crate::{Mode, url::Family};

    #[test]
    fn untagged_hd_camera_assumes_bt709() {
        for height in [720, 1080, 2160] {
            let t = assumed_tags(height, false);
            assert_eq!((t.matrix, t.primaries), ("bt.709", "bt.709"), "{height}");
            assert_eq!((t.transfer, t.range), ("bt.1886", "limited"));
        }
    }

    #[test]
    fn untagged_sd_camera_assumes_bt601() {
        for height in [240, 480, 576, 719] {
            let t = assumed_tags(height, false);
            assert_eq!(t.matrix, "bt.601", "{height}");
            assert_eq!(t.primaries, "bt.601-525", "{height}");
            assert_eq!((t.transfer, t.range), ("bt.1886", "limited"));
        }
    }

    /// The reference conversion: limited range YCbCr to full range RGB, as a decoder does it.
    fn rgb(matrix: &str, y: u8, u: u8, v: u8) -> [u8; 3] {
        let (kr, kb) = match matrix {
            "bt.709" => (0.2126, 0.0722),
            "bt.601" => (0.299, 0.114),
            other => panic!("no matrix {other}"),
        };
        let kg = 1.0 - kr - kb;
        let y = (f64::from(y) - 16.0) / 219.0;
        let cb = (f64::from(u) - 128.0) / 224.0;
        let cr = (f64::from(v) - 128.0) / 224.0;
        let r = y + 2.0 * (1.0 - kr) * cr;
        let b = y + 2.0 * (1.0 - kb) * cb;
        let g = (y - kr * r - kb * b) / kg;
        [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// One YUYV macropixel (Y0 U Y1 V) gives two pixels with one chroma pair.
    fn yuyv_pixel(frame: [u8; 4], matrix: &str) -> [u8; 3] {
        rgb(matrix, frame[0], frame[1], frame[3])
    }

    #[test]
    fn yuyv_frame_converts_with_the_right_matrix() {
        // Saturated red as a BT.709 camera makes it: Y 63, Cb 102, Cr 240.
        let red_709 = [63, 102, 63, 240];
        let assumed = assumed_tags(1080, false).matrix;
        let [r, g, b] = yuyv_pixel(red_709, assumed);
        assert!(r > 250 && g < 5 && b < 5, "{r} {g} {b}");
        // The other matrix does not give red, which is the cast that a wrong pick makes.
        let [r, _, b] = yuyv_pixel(red_709, "bt.601");
        assert!(
            r < 240 || b > 10,
            "601 reads the 709 frame too well: {r} {b}"
        );

        // Saturated blue as a BT.601 camera makes it: Y 41, Cb 240, Cr 110.
        let blue_601 = [41, 240, 41, 110];
        let assumed = assumed_tags(480, false).matrix;
        let [r, g, b] = yuyv_pixel(blue_601, assumed);
        assert!(b > 250 && r < 5 && g < 5, "{r} {g} {b}");
        // A swap of the two chroma samples, which is the other way to a blue cast, is not red.
        let [r, _, b] = yuyv_pixel([63, 240, 63, 102], "bt.709");
        assert!(b > r, "swapped chroma turns red to blue: {r} {b}");
    }

    #[test]
    fn bgr_frame_keeps_its_channel_order() {
        // `bgr0` stores blue first. Reading it as `rgb0` would swap red and blue.
        let pixel = [10u8, 20, 200, 0];
        let [b, g, r] = [pixel[0], pixel[1], pixel[2]];
        assert_eq!((r, g, b), (200, 20, 10));
        let mode = Mode {
            width: 1280,
            height: 720,
            fps: 30.0,
            format: None,
        };
        let options = mode_options(&mode, Some(PixelFormat::Bgr0));
        let asked = options
            .iter()
            .find(|(k, _)| k == "pixel_format")
            .map(|(_, v)| v.as_str());
        assert_eq!(asked, Some("bgr0"));
        assert_eq!(PixelFormat::Bgr0.family(), Family::Rgb);
        assert_eq!(PixelFormat::Uyvy422.family(), Family::Yuv);
        // An RGB frame is never run through a YUV matrix, in HD or below.
        for height in [480, 720] {
            let t = assumed_tags(height, is_rgb_format("bgr0"));
            assert_eq!((t.matrix, t.range), ("rgb", "full"), "{height}");
        }
    }

    #[test]
    fn rgb_formats_are_told_from_yuv() {
        for name in ["bgr0", "0rgb", "rgb24", "bgra", "argb", "rgb0", "gbrp"] {
            assert!(is_rgb_format(name), "{name}");
        }
        for name in ["uyvy422", "yuyv422", "nv12", "yuv420p", "yuvj422p"] {
            assert!(!is_rgb_format(name), "{name}");
        }
    }
}
