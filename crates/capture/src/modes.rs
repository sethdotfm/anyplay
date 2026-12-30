//! Which modes the operator sees. A mode that the device lists but that FFmpeg cannot open
//! (compressed frames, a format outside its raw capture table) fails at once with a confusing
//! error, so the list drops it before the operator can pick it.

use crate::Mode;

/// A mode as the platform lists it, and whether FFmpeg's raw capture opens its pixel format.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct Offer {
    pub mode: Mode,
    pub raw: bool,
}

/// The list the operator sees: openable modes only, no repeats, grouped by aspect ratio.
///
/// If no offer is openable the whole list stays. A driver that reports a format we do not know
/// must still show something, and the failed open then names the mode (SPEC 7.11).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn listed(offers: Vec<Offer>) -> Vec<Mode> {
    let any_raw = offers.iter().any(|o| o.raw);
    let modes = offers
        .into_iter()
        .filter(|o| o.raw || !any_raw)
        .map(|o| o.mode)
        .collect();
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
    });
    modes.dedup_by(|a, b| a.width == b.width && a.height == b.height && rate_key(a) == rate_key(b));
    modes
}

/// DirectShow subtype GUIDs that are raw frames, by `Data1`. The FOURCC subtypes carry the code
/// in `Data1`, and the RGB ones have their own values. MJPG, H264 and the like are not here.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn dshow_subtype_is_raw(data1: u32) -> bool {
    const fn cc(s: &[u8; 4]) -> u32 {
        u32::from_le_bytes(*s)
    }
    const RAW: &[u32] = &[
        cc(b"YUY2"),
        cc(b"UYVY"),
        cc(b"YVYU"),
        cc(b"NV12"),
        cc(b"I420"),
        cc(b"IYUV"),
        cc(b"YV12"),
        0xe436_eb7d, // RGB24
        0xe436_eb7e, // RGB32
        0x773c_9ac0, // ARGB32
        0xe436_eb7c, // RGB555
        0xe436_eb7b, // RGB565
    ];
    RAW.contains(&data1)
}

/// macOS pixel format codes that FFmpeg's avfoundation input opens as raw frames.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn avf_format_is_raw(code: u32) -> bool {
    const fn cc(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const RAW: &[u32] = &[
        cc(b"2vuy"),
        cc(b"yuvs"),
        cc(b"420v"),
        cc(b"420f"),
        cc(b"y420"),
        cc(b"BGRA"),
        cc(b"ARGB"),
        0x18, // 24RGB
    ];
    RAW.contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, fps: f64) -> Mode {
        Mode { width, height, fps }
    }

    fn raw(width: u32, height: u32, fps: f64) -> Offer {
        Offer {
            mode: mode(width, height, fps),
            raw: true,
        }
    }

    fn packed(width: u32, height: u32, fps: f64) -> Offer {
        Offer {
            mode: mode(width, height, fps),
            raw: false,
        }
    }

    #[test]
    fn mode_list_holds_only_modes_that_open() {
        // 4K is offered only as MJPG here, so FFmpeg's raw capture cannot open it.
        let list = listed(vec![
            packed(3840, 2160, 30.0),
            raw(1920, 1080, 30.0),
            packed(1920, 1080, 60.0),
            raw(640, 480, 30.0),
        ]);
        assert_eq!(list, vec![mode(1920, 1080, 30.0), mode(640, 480, 30.0)]);
    }

    #[test]
    fn mode_list_keeps_everything_when_no_format_is_known() {
        let list = listed(vec![packed(1280, 720, 30.0), packed(640, 480, 30.0)]);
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
                mode(1920, 1080, 30.0),
                mode(1280, 720, 30.0),
                mode(1280, 720, 29.97),
                mode(1280, 720, 15.0),
                mode(640, 360, 30.0),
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
                mode(1920, 1080, 30.0),
                mode(1366, 768, 30.0),
                mode(1280, 720, 30.0),
                mode(1600, 1200, 30.0),
                mode(640, 480, 30.0),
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
    fn dshow_raw_subtypes_are_told_from_compressed() {
        assert!(dshow_subtype_is_raw(u32::from_le_bytes(*b"YUY2")));
        assert!(dshow_subtype_is_raw(u32::from_le_bytes(*b"NV12")));
        assert!(dshow_subtype_is_raw(0xe436_eb7d));
        assert!(!dshow_subtype_is_raw(u32::from_le_bytes(*b"MJPG")));
        assert!(!dshow_subtype_is_raw(u32::from_le_bytes(*b"H264")));
    }

    #[test]
    fn avf_raw_formats_are_told_from_compressed() {
        assert!(avf_format_is_raw(u32::from_be_bytes(*b"2vuy")));
        assert!(avf_format_is_raw(u32::from_be_bytes(*b"420v")));
        assert!(avf_format_is_raw(u32::from_be_bytes(*b"420f")));
        assert!(!avf_format_is_raw(u32::from_be_bytes(*b"dmb1")));
        assert!(!avf_format_is_raw(u32::from_be_bytes(*b"avc1")));
    }
}
