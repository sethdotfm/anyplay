//! Which modes the operator sees. A mode that the device lists but that FFmpeg cannot open
//! (compressed frames, a format outside its raw capture table) fails at once with a confusing
//! error, so the list drops it before the operator can pick it.

use crate::Mode;
use crate::url::PixelFormat;

/// The list the operator sees: openable modes only, no repeats, grouped by aspect ratio. A mode
/// with no `format` is one that FFmpeg's raw capture cannot open.
///
/// If no mode is openable the whole list stays. A driver that reports a format we do not know
/// must still show something, and the failed open then names the mode (SPEC 7.11).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn listed(mut modes: Vec<Mode>) -> Vec<Mode> {
    if modes.iter().any(|m| m.format.is_some()) {
        modes.retain(|m| m.format.is_some());
    }
    normalize(modes)
}

/// Aspect ratio to two decimals, so 1366x768 groups with 16:9. Whole hundredths avoid float keys.
fn aspect_key(m: &Mode) -> i64 {
    if m.height == 0 {
        return 0;
    }
    (f64::from(m.width) / f64::from(m.height) * 100.0).round() as i64
}

fn rate_key(m: &Mode) -> i64 {
    (m.fps * 1000.0).round() as i64
}

fn pixels(m: &Mode) -> u64 {
    u64::from(m.width) * u64::from(m.height)
}

/// Groups by aspect ratio. The group with the largest picture comes first, and inside a group
/// the largest picture comes first, then the highest rate. Repeats go. 29.97 and 30 stay apart.
pub(crate) fn normalize(mut modes: Vec<Mode>) -> Vec<Mode> {
    use std::collections::HashMap;
    let mut biggest: HashMap<i64, u64> = HashMap::new();
    for m in &modes {
        let e = biggest.entry(aspect_key(m)).or_default();
        *e = (*e).max(pixels(m));
    }
    let group = |m: &Mode| biggest[&aspect_key(m)];
    modes.sort_by(|a, b| {
        group(b)
            .cmp(&group(a))
            .then(aspect_key(b).cmp(&aspect_key(a)))
            .then(pixels(b).cmp(&pixels(a)))
            .then(b.width.cmp(&a.width))
            .then(rate_key(b).cmp(&rate_key(a)))
            .then(a.format.cmp(&b.format))
    });
    modes.dedup_by(|a, b| {
        a.width == b.width
            && a.height == b.height
            && rate_key(a) == rate_key(b)
            && a.format == b.format
    });
    modes
}

/// The raw format of a DirectShow subtype, by the `Data1` of its GUID. The FOURCC subtypes carry
/// the code there, and the RGB ones have their own values. MJPG, H264 and the like give `None`.
/// The names follow `dshow_pixfmt`, which the `pixel_format` option is matched against.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn dshow_format(data1: u32) -> Option<PixelFormat> {
    const fn cc(s: &[u8; 4]) -> u32 {
        u32::from_le_bytes(*s)
    }
    const YUY2: u32 = cc(b"YUY2");
    const UYVY: u32 = cc(b"UYVY");
    const YVYU: u32 = cc(b"YVYU");
    const NV12: u32 = cc(b"NV12");
    const I420: u32 = cc(b"I420");
    const IYUV: u32 = cc(b"IYUV");
    const YV12: u32 = cc(b"YV12");
    Some(match data1 {
        YUY2 => PixelFormat::Yuyv422,
        UYVY => PixelFormat::Uyvy422,
        YVYU => PixelFormat::Yvyu422,
        NV12 => PixelFormat::Nv12,
        I420 | IYUV | YV12 => PixelFormat::Yuv420p,
        0xe436_eb7d => PixelFormat::Bgr24,
        // RGB32 and ARGB32.
        0xe436_eb7e | 0x773c_9ac0 => PixelFormat::Bgr0,
        0xe436_eb7c => PixelFormat::Rgb555,
        0xe436_eb7b => PixelFormat::Rgb565,
        _ => return None,
    })
}

/// The format that FFmpeg's avfoundation input delivers a macOS pixel format code as. `None`
/// for a code that it does not open as raw frames.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn avf_format(code: u32) -> Option<PixelFormat> {
    const fn cc(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const UYVY: u32 = cc(b"2vuy");
    const YUYV: u32 = cc(b"yuvs");
    const VIDEO_420: u32 = cc(b"420v");
    const FULL_420: u32 = cc(b"420f");
    const PLANAR_420: u32 = cc(b"y420");
    const BGRA: u32 = cc(b"BGRA");
    const ARGB: u32 = cc(b"ARGB");
    Some(match code {
        UYVY => PixelFormat::Uyvy422,
        YUYV => PixelFormat::Yuyv422,
        VIDEO_420 | FULL_420 => PixelFormat::Nv12,
        PLANAR_420 => PixelFormat::Yuv420p,
        BGRA => PixelFormat::Bgr0,
        ARGB => PixelFormat::Zrgb,
        // 24RGB
        0x18 => PixelFormat::Rgb24,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, fps: f64) -> Mode {
        Mode {
            width,
            height,
            fps,
            format: None,
        }
    }

    fn raw(width: u32, height: u32, fps: f64) -> Mode {
        Mode {
            format: Some(PixelFormat::Uyvy422),
            ..mode(width, height, fps)
        }
    }

    #[test]
    fn mode_list_holds_only_modes_that_open() {
        // 4K is offered only as MJPG here, so FFmpeg's raw capture cannot open it.
        let list = listed(vec![
            mode(3840, 2160, 30.0),
            raw(1920, 1080, 30.0),
            mode(1920, 1080, 60.0),
            raw(640, 480, 30.0),
        ]);
        assert_eq!(list, vec![raw(1920, 1080, 30.0), raw(640, 480, 30.0)]);
    }

    #[test]
    fn mode_list_keeps_everything_when_no_format_is_known() {
        let list = listed(vec![mode(1280, 720, 30.0), mode(640, 480, 30.0)]);
        assert_eq!(list, vec![mode(1280, 720, 30.0), mode(640, 480, 30.0)]);
        assert!(listed(vec![]).is_empty());
    }

    #[test]
    fn mode_list_is_deduplicated_and_sorted() {
        let list = listed(vec![
            raw(640, 360, 30.0),
            raw(1280, 720, 15.0),
            raw(1280, 720, 30.0),
            raw(1280, 720, 30.0),
            raw(1280, 720, 29.97),
            raw(1280, 720, 29.97),
            raw(1920, 1080, 30.0),
        ]);
        assert_eq!(
            list,
            vec![
                raw(1920, 1080, 30.0),
                raw(1280, 720, 30.0),
                raw(1280, 720, 29.97),
                raw(1280, 720, 15.0),
                raw(640, 360, 30.0),
            ]
        );
    }

    #[test]
    fn mode_list_groups_by_aspect() {
        // The 4:3 group holds the second-largest picture, but its modes stay together.
        let list = listed(vec![
            raw(1920, 1080, 30.0),
            raw(1600, 1200, 30.0),
            raw(1280, 720, 30.0),
            raw(640, 480, 30.0),
            raw(1366, 768, 30.0),
        ]);
        assert_eq!(
            list,
            vec![
                raw(1920, 1080, 30.0),
                raw(1366, 768, 30.0),
                raw(1280, 720, 30.0),
                raw(1600, 1200, 30.0),
                raw(640, 480, 30.0),
            ]
        );
    }

    #[test]
    fn aspect_16_10_is_not_grouped_with_16_9() {
        let list = normalize(vec![
            mode(1920, 1200, 30.0),
            mode(1920, 1080, 30.0),
            mode(1280, 800, 30.0),
        ]);
        assert_eq!(
            list,
            vec![
                mode(1920, 1200, 30.0),
                mode(1280, 800, 30.0),
                mode(1920, 1080, 30.0),
            ]
        );
    }

    #[test]
    fn a_group_with_the_largest_picture_comes_first() {
        let list = normalize(vec![
            mode(640, 480, 30.0),
            mode(1280, 720, 30.0),
            mode(2048, 1536, 30.0),
        ]);
        assert_eq!(list[0], mode(2048, 1536, 30.0));
        assert_eq!(list[1], mode(640, 480, 30.0));
        assert_eq!(list[2], mode(1280, 720, 30.0));
    }

    #[test]
    fn formats_of_one_mode_stay_apart_best_first() {
        let yuyv = Mode {
            format: Some(PixelFormat::Yuyv422),
            ..mode(1280, 720, 30.0)
        };
        let nv12 = Mode {
            format: Some(PixelFormat::Nv12),
            ..mode(1280, 720, 30.0)
        };
        assert_eq!(listed(vec![nv12, yuyv, nv12]), vec![yuyv, nv12]);
    }

    #[test]
    fn dshow_raw_subtypes_are_told_from_compressed() {
        let of = |s: &[u8; 4]| dshow_format(u32::from_le_bytes(*s));
        assert_eq!(of(b"YUY2"), Some(PixelFormat::Yuyv422));
        assert_eq!(of(b"NV12"), Some(PixelFormat::Nv12));
        assert_eq!(dshow_format(0xe436_eb7d), Some(PixelFormat::Bgr24));
        assert_eq!(of(b"MJPG"), None);
        assert_eq!(of(b"H264"), None);
    }

    #[test]
    fn avf_raw_formats_are_told_from_compressed() {
        let of = |s: &[u8; 4]| avf_format(u32::from_be_bytes(*s));
        assert_eq!(of(b"2vuy"), Some(PixelFormat::Uyvy422));
        assert_eq!(of(b"420v"), Some(PixelFormat::Nv12));
        assert_eq!(of(b"420f"), Some(PixelFormat::Nv12));
        assert_eq!(of(b"dmb1"), None);
        assert_eq!(of(b"avc1"), None);
    }
}
