//! The fixed mpv options. Kept as data so a fast test can check them without libmpv.

/// 64 MiB forward and 16 MiB back (SPEC section 11), so a 200 GB file costs the RAM of a small one.
pub const DEMUXER_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const DEMUXER_MAX_BACK_BYTES: u64 = 16 * 1024 * 1024;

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
    /// Setting: use the display's ICC profile. Off by default (ADR 0008).
    pub icc_profile: bool,
    /// Extra `name=value` pairs applied last, for live mode and tests. Never from a config file.
    pub extra: Vec<(String, String)>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            video_out: VideoOut::Render,
            audio_out: AudioOut::Default,
            hwdec: false,
            icc_profile: false,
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
        set(
            "icc-profile-auto",
            if self.icc_profile { "yes" } else { "no" },
        );
        v.retain(|(k, val)| !(k == "ao" && val.is_empty()));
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
    fn alpha_is_kept_for_the_alpha_pass() {
        assert_eq!(get(&Options::default(), "background").unwrap(), "none");
        assert_eq!(get(&Options::headless(), "background").unwrap(), "none");
    }

    #[test]
    fn icc_off_by_default() {
        assert_eq!(get(&Options::default(), "icc-profile-auto").unwrap(), "no");
        let on = Options {
            icc_profile: true,
            ..Options::default()
        };
        assert_eq!(get(&on, "icc-profile-auto").unwrap(), "yes");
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
