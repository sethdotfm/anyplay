//! The fixed mpv options. Kept as data so a fast test can check them without libmpv.

use std::path::PathBuf;

/// 64 MiB forward and 16 MiB back (SPEC section 11), so a 200 GB file costs the RAM of a small one.
pub const DEMUXER_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const DEMUXER_MAX_BACK_BYTES: u64 = 16 * 1024 * 1024;

/// Back cache cap during a backward play: two GOPs of a UHD long-GOP file, still inside the
/// 700 MB playing budget of SPEC 11.
pub const BACKWARD_MAX_BACK_BYTES: u64 = 256 * 1024 * 1024;

/// Seconds of packets the back cache holds during a backward play when the GOP is not known:
/// one 250-frame GOP at 25 fps.
const BACKWARD_UNKNOWN_GOP_S: f64 = 10.0;

/// Cap of the decoded frames that mpv's reverse play may hold.
pub const REVERSAL_BUFFER_CAP: u64 = 1024 * 1024 * 1024;

/// The most video memory of the pictures that a backward play keeps (`gop_ring`), with the one
/// that mpv draws into. On Apple silicon it adds to the process footprint but not to the RSS that
/// SPEC 11 budgets.
pub const RING_PICTURE_BYTES: u64 = 384 * 1024 * 1024;

/// How many RGBA pictures of this size a ring keeps next to the one that mpv draws into. 0 when
/// too few for it to work, as at 8K.
pub fn ring_slots(width: i32, height: i32) -> usize {
    let bytes = 4 * width.max(0) as u64 * height.max(0) as u64;
    let pictures = RING_PICTURE_BYTES.checked_div(bytes).unwrap_or(0).min(64) as usize;
    let slots = pictures.saturating_sub(1);
    if slots < crate::gop_ring::MIN_SLOTS {
        0
    } else {
        slots
    }
}

/// The back cache for a backward play: two GOPs of packets at the video bitrate (bits/s), so a
/// seek back to the keyframe reads from memory. Never below the normal size or above the cap.
pub fn backward_back_bytes(video_bitrate: Option<f64>, gop_s: Option<f64>) -> u64 {
    let Some(bytes_per_s) = video_bitrate
        .filter(|r| r.is_finite() && *r > 0.0)
        .map(|r| r / 8.0)
    else {
        return BACKWARD_MAX_BACK_BYTES;
    };
    let gop = gop_s
        .filter(|g| g.is_finite() && *g > 0.0)
        .unwrap_or(BACKWARD_UNKNOWN_GOP_S);
    let want = bytes_per_s * gop * 2.0;
    (want.min(BACKWARD_MAX_BACK_BYTES as f64) as u64).max(DEMUXER_MAX_BACK_BYTES)
}

/// Bytes of one decoded GOP plus a frame, at 2 bytes a sample of 4:2:0 (10-bit is the worst
/// case). `None` when it does not fit `REVERSAL_BUFFER_CAP` or a value is not usable.
pub fn reversal_buffer_bytes(width: f64, height: f64, gop_frames: f64) -> Option<u64> {
    if !(width > 0.0 && height > 0.0 && gop_frames >= 1.0) || !(width * height).is_finite() {
        return None;
    }
    let frame = width * height * 1.5 * 2.0;
    let bytes = frame * (gop_frames + 1.0);
    (bytes <= REVERSAL_BUFFER_CAP as f64).then_some(bytes.ceil() as u64)
}

/// What the picture goes to. Tests and the loudness-only paths use `Null`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoOut {
    /// `vo=libmpv`: frames are taken through a render context.
    Render,
    Null,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioOut {
    /// The system default device.
    Default,
    Null,
}

/// A caller choice for one core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub video_out: VideoOut,
    pub audio_out: AudioOut,
    /// Setting: hardware decode (`hwdec=auto-copy`). Software decode is the default (ADR 0002).
    pub hwdec: bool,
    /// The app may keep a log of this core for a crash report. Off where the log would hold the
    /// address of a stream.
    pub keep_log: bool,
    /// The `.cube` file of the LUT, so that a new core starts with it.
    pub lut: Option<PathBuf>,
    /// Extra `name=value` pairs applied last, for live mode and tests. Never from a config file.
    pub extra: Vec<(String, String)>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            video_out: VideoOut::Render,
            audio_out: AudioOut::Default,
            hwdec: false,
            keep_log: true,
            lut: None,
            extra: Vec::new(),
        }
    }
}

impl Options {
    /// Headless: no window, no sound device. Used by tests and by the sw render path.
    pub fn headless() -> Self {
        Options {
            video_out: VideoOut::Render,
            audio_out: AudioOut::Null,
            ..Options::default()
        }
    }

    /// `vo=null` and `ao=null`: nothing is shown or played.
    pub fn null() -> Self {
        Options {
            video_out: VideoOut::Null,
            audio_out: AudioOut::Null,
            ..Options::default()
        }
    }

    /// The caller asked for `ao=null`, so a null output is not a lost device.
    pub fn null_audio(&self) -> bool {
        let last = self.pairs().into_iter().rev().find(|(k, _)| k == "ao");
        last.is_some_and(|(_, v)| v == "null")
    }

    /// Every option in the order that it is set, before `mpv_initialize`.
    pub fn pairs(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = FIXED
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut set = |k: &str, val: &str| v.push((k.to_string(), val.to_string()));
        set("demuxer-max-bytes", &DEMUXER_MAX_BYTES.to_string());
        set(
            "demuxer-max-back-bytes",
            &DEMUXER_MAX_BACK_BYTES.to_string(),
        );
        set(
            "vo",
            match self.video_out {
                VideoOut::Render => "libmpv",
                VideoOut::Null => "null",
            },
        );
        set(
            "ao",
            match self.audio_out {
                AudioOut::Default => "",
                AudioOut::Null => "null",
            },
        );
        set("hwdec", if self.hwdec { "auto-copy" } else { "no" });
        // AnyPlay gives mpv no display profile (ADR 0008).
        set("icc-profile-auto", "no");
        v.retain(|(k, val)| !(k == "ao" && val.is_empty()));
        v.extend(
            crate::lut::options(self.lut.as_deref())
                .into_iter()
                .map(|(k, val)| (k.to_owned(), val)),
        );
        v.extend(self.extra.iter().cloned());
        v
    }
}

/// The options that never change. No config file, no key bindings, no OSD, no scripts, no ytdl.
/// `pause` and `keep-open` make a load stop on its first frame and stay on the last one.
const FIXED: &[(&str, &str)] = &[
    ("config", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-media-keys", "no"),
    ("input-builtin-bindings", "no"),
    ("osc", "no"),
    ("osd-level", "0"),
    ("load-stats-overlay", "no"),
    ("terminal", "no"),
    ("idle", "yes"),
    ("pause", "yes"),
    ("keep-open", "yes"),
    // A still image has one frame and holds it; mpv's default shows it for 1 s.
    ("image-display-duration", "inf"),
    ("sub-auto", "no"),
    // mpv adds the 608/708 track when the decoder finds A/53 data in a frame. `yes` would add an
    // empty one to every video stream at open.
    ("sub-create-cc-track", "no"),
    ("sid", "no"),
    ("audio-display", "no"),
    // The tap needs an output that runs: with no device the meters go on (SPEC 6.4).
    ("audio-fallback-to-null", "yes"),
    ("resume-playback", "no"),
    ("save-position-on-quit", "no"),
    ("write-filename-in-watch-later-config", "no"),
    ("hr-seek", "yes"),
    // HDR is mapped to SDR from the file's metadata, not from a peak that changes by scene, so
    // the picture is the same on every run (ADR 0008).
    ("tone-mapping", "bt.2390"),
    ("hdr-compute-peak", "no"),
    // A track with alpha keeps it, premultiplied: the alpha pass draws the backdrop or the key.
    ("background", "none"),
    ("cursor-autohide", "no"),
    ("stop-screensaver", "no"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn get(o: &Options, k: &str) -> Option<String> {
        o.pairs()
            .into_iter()
            .rev()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v)
    }

    #[test]
    fn a_null_output_that_the_caller_asked_for_is_no_lost_device() {
        assert!(Options::null().null_audio());
        assert!(!Options::default().null_audio());
        let mut o = Options::null();
        o.extra = vec![("ao".into(), "pcm".into())];
        assert!(!o.null_audio());
    }

    #[test]
    fn core_cache_limits_set() {
        let o = Options::default();
        assert_eq!(get(&o, "demuxer-max-bytes").unwrap(), "67108864");
        assert_eq!(get(&o, "demuxer-max-back-bytes").unwrap(), "16777216");
        for (k, v) in [
            ("config", "no"),
            ("input-default-bindings", "no"),
            ("input-builtin-bindings", "no"),
            ("osd-level", "0"),
            ("osc", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("pause", "yes"),
            ("keep-open", "yes"),
            ("image-display-duration", "inf"),
        ] {
            assert_eq!(get(&o, k).as_deref(), Some(v), "{k}");
        }
    }

    #[test]
    fn backward_back_cache_is_sized_from_the_bitrate() {
        // 50 Mbit/s with a 1 s GOP is 12.5 MB of packets: the normal size is the floor.
        assert_eq!(
            backward_back_bytes(Some(50e6), Some(1.0)),
            DEMUXER_MAX_BACK_BYTES
        );
        // 100 Mbit/s with a 10 s GOP: 250 MB.
        assert_eq!(backward_back_bytes(Some(100e6), Some(10.0)), 250_000_000);
        // Unknown GOP: 10 s.
        assert_eq!(backward_back_bytes(Some(80e6), None), 200_000_000);
    }

    #[test]
    fn reversal_buffer_holds_one_gop_or_nothing() {
        // HD, 30 frames: 31 frames of 6.2 MB.
        assert_eq!(
            reversal_buffer_bytes(1920.0, 1080.0, 30.0),
            Some(1920 * 1080 * 3 * 31)
        );
        // UHD, 250 frames is about 3.1 GB: not held.
        assert_eq!(reversal_buffer_bytes(3840.0, 2160.0, 250.0), None);
        for (w, h, g) in [
            (0.0, 1080.0, 30.0),
            (1920.0, f64::NAN, 30.0),
            (1920.0, 1080.0, 0.0),
        ] {
            assert_eq!(reversal_buffer_bytes(w, h, g), None, "{w} {h} {g}");
        }
    }

    #[test]
    fn alpha_is_kept_for_the_alpha_pass() {
        assert_eq!(get(&Options::default(), "background").unwrap(), "none");
        assert_eq!(get(&Options::headless(), "background").unwrap(), "none");
    }

    #[test]
    fn icc_is_off() {
        assert_eq!(get(&Options::default(), "icc-profile-auto").unwrap(), "no");
    }

    #[test]
    fn the_ring_has_a_firm_memory_limit_at_each_size() {
        for (w, h, slots) in [
            (1920, 1080, 47),
            (2880, 1620, 20),
            (3840, 2160, 11),
            (5120, 2880, 0),
            (7680, 4320, 0),
            (0, 0, 0),
            (i32::MAX, i32::MAX, 0),
        ] {
            let got = ring_slots(w, h);
            assert_eq!(got, slots, "{w}x{h}");
            if got > 0 {
                // The one that mpv draws into counts too.
                let bytes = 4 * w as u64 * h as u64 * (got as u64 + 1);
                assert!(bytes <= RING_PICTURE_BYTES, "{w}x{h}: {bytes}");
            }
        }
    }

    #[test]
    fn hwdec_is_off_unless_the_setting_is_on() {
        assert_eq!(get(&Options::default(), "hwdec").unwrap(), "no");
        let on = Options {
            hwdec: true,
            ..Options::default()
        };
        assert_eq!(get(&on, "hwdec").unwrap(), "auto-copy");
    }

    #[test]
    fn outputs_and_extras() {
        let o = Options::null();
        assert_eq!(get(&o, "vo").unwrap(), "null");
        assert_eq!(get(&o, "ao").unwrap(), "null");
        assert_eq!(get(&Options::default(), "vo").unwrap(), "libmpv");
        assert_eq!(get(&Options::default(), "ao"), None);
        let mut o = Options::default();
        o.extra.push(("cache".into(), "no".into()));
        assert_eq!(o.pairs().last().unwrap().0, "cache");
    }
}
