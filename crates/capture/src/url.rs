//! mpv device URLs and demuxer options. Pure logic, so the fast group tests both platforms.
//!
//! FFmpeg's parsers set the rules (libavdevice/avfoundation.m and dshow.c):
//! - avfoundation splits the URL on `:` and matches a name by prefix, and a name that starts
//!   with digits reads as an index. So macOS uses the list index, the form the spike proved.
//! - dshow splits on `:` with `strtok` and has no escape syntax. A name with `:` cannot be
//!   written, so it is refused. Spaces, quotes, `=` and non-ASCII pass through unchanged.

use crate::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::MacOs
        }
    }
}

/// A device as the platform list reports it. macOS uses `index`. Windows uses `name`, and the
/// caller passes `unique_id` there because the friendly name may hold a colon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device<'a> {
    pub name: &'a str,
    /// Position in the list that FFmpeg shows for the same media type.
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UrlError {
    /// Neither a camera nor an audio input was given.
    NoDevice,
    /// The name cannot be written in a dshow URL.
    UnsafeName { kind: Kind, reason: &'static str },
}

impl std::fmt::Display for UrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UrlError::NoDevice => f.write_str("no camera or audio input to open"),
            UrlError::UnsafeName { kind, reason } => {
                let kind = if *kind == Kind::Video {
                    "camera"
                } else {
                    "audio input"
                };
                write!(f, "{kind} name cannot be used in a device URL: {reason}")
            }
        }
    }
}

impl std::error::Error for UrlError {}

/// The mpv `av://` URL for a camera, an audio input, or both.
pub fn device_url(
    platform: Platform,
    video: Option<Device<'_>>,
    audio: Option<Device<'_>>,
) -> Result<String, UrlError> {
    if video.is_none() && audio.is_none() {
        return Err(UrlError::NoDevice);
    }
    match platform {
        Platform::MacOs => {
            let v = video.map(|d| d.index.to_string()).unwrap_or_default();
            Ok(match audio {
                Some(a) => format!("av://avfoundation:{v}:{}", a.index),
                None => format!("av://avfoundation:{v}"),
            })
        }
        Platform::Windows => {
            let mut parts = Vec::new();
            if let Some(d) = video {
                check_dshow_name(Kind::Video, d.name)?;
                parts.push(format!("video={}", d.name));
            }
            if let Some(d) = audio {
                check_dshow_name(Kind::Audio, d.name)?;
                parts.push(format!("audio={}", d.name));
            }
            Ok(format!("av://dshow:{}", parts.join(":")))
        }
    }
}

fn check_dshow_name(kind: Kind, name: &str) -> Result<(), UrlError> {
    let reason = if name.is_empty() {
        "empty"
    } else if name.contains(':') {
        "contains ':', which dshow reads as the separator"
    } else if name.chars().any(char::is_control) {
        "contains a control character"
    } else {
        return Ok(());
    };
    Err(UrlError::UnsafeName { kind, reason })
}

/// Pixel format request. The camera must offer it, or FFmpeg picks another and logs a warning.
/// Declared best first: the order that COLOR lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PixelFormat {
    Uyvy422,
    Yuyv422,
    Yvyu422,
    Nv12,
    Yuv420p,
    Bgr0,
    Zrgb,
    Bgr24,
    Rgb24,
    Rgb565,
    Rgb555,
}

/// Whether the samples are luma and chroma, which need a matrix, or red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Yuv,
    Rgb,
}

impl PixelFormat {
    pub const ALL: [PixelFormat; 11] = [
        PixelFormat::Uyvy422,
        PixelFormat::Yuyv422,
        PixelFormat::Yvyu422,
        PixelFormat::Nv12,
        PixelFormat::Yuv420p,
        PixelFormat::Bgr0,
        PixelFormat::Zrgb,
        PixelFormat::Bgr24,
        PixelFormat::Rgb24,
        PixelFormat::Rgb565,
        PixelFormat::Rgb555,
    ];

    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            PixelFormat::Uyvy422 => "uyvy422",
            PixelFormat::Yuyv422 => "yuyv422",
            PixelFormat::Yvyu422 => "yvyu422",
            PixelFormat::Nv12 => "nv12",
            PixelFormat::Yuv420p => "yuv420p",
            PixelFormat::Bgr0 => "bgr0",
            PixelFormat::Zrgb => "0rgb",
            PixelFormat::Bgr24 => "bgr24",
            PixelFormat::Rgb24 => "rgb24",
            PixelFormat::Rgb565 => "rgb565le",
            PixelFormat::Rgb555 => "rgb555le",
        }
    }

    pub fn from_name(name: &str) -> Option<PixelFormat> {
        Self::ALL.into_iter().find(|p| p.ffmpeg_name() == name)
    }

    pub fn family(self) -> Family {
        match self {
            PixelFormat::Uyvy422
            | PixelFormat::Yuyv422
            | PixelFormat::Yvyu422
            | PixelFormat::Nv12
            | PixelFormat::Yuv420p => Family::Yuv,
            _ => Family::Rgb,
        }
    }
}

/// Demuxer options (`--demuxer-lavf-o`) for a mode. The camera needs an explicit rate and size,
/// and 29.97 is not 30, so the rate keeps its exact value. Both platforms use the same names.
pub fn mode_options(mode: &Mode, pixel_format: Option<PixelFormat>) -> Vec<(String, String)> {
    let mut options = vec![
        ("framerate".to_string(), frame_rate(mode.fps)),
        (
            "video_size".to_string(),
            format!("{}x{}", mode.width, mode.height),
        ),
    ];
    if let Some(p) = pixel_format {
        options.push(("pixel_format".to_string(), p.ffmpeg_name().to_string()));
    }
    options
}

/// An integer, an NTSC fraction (`30000/1001`), or a short decimal.
fn frame_rate(fps: f64) -> String {
    if (fps - fps.round()).abs() < 0.002 {
        return format!("{}", fps.round() as i64);
    }
    // Devices report 29.97 or 29.970030 for 30000/1001.
    let ntsc = (fps * 1.001).round();
    if (fps * 1.001 - ntsc).abs() < 0.002 {
        return format!("{}/1001", ntsc as i64 * 1000);
    }
    let text = format!("{fps:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Joins options into mpv's `key=value,key=value` list. A value with a list separator, a
/// percent sign or a space uses mpv's `%length%value` form.
pub fn lavf_option_string(options: &[(String, String)]) -> String {
    options
        .iter()
        .map(|(k, v)| {
            if v.chars().any(|c| matches!(c, ',' | '=' | '%' | ' ' | ':')) {
                format!("{k}=%{}%{v}", v.len())
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, index: usize) -> Device<'_> {
        Device { name, index }
    }

    fn mode(width: u32, height: u32, fps: f64) -> Mode {
        Mode {
            width,
            height,
            fps,
            format: None,
        }
    }

    #[test]
    fn url_macos_video_and_audio() {
        let url = device_url(
            Platform::MacOs,
            Some(dev("FaceTime HD Camera", 0)),
            Some(dev("MacBook Pro Microphone", 2)),
        );
        assert_eq!(url.unwrap(), "av://avfoundation:0:2");
    }

    #[test]
    fn url_macos_no_audio() {
        let url = device_url(Platform::MacOs, Some(dev("FaceTime HD Camera", 0)), None);
        assert_eq!(url.unwrap(), "av://avfoundation:0");
    }

    #[test]
    fn url_macos_audio_only() {
        let url = device_url(
            Platform::MacOs,
            None,
            Some(dev("MacBook Pro Microphone", 2)),
        );
        assert_eq!(url.unwrap(), "av://avfoundation::2");
    }

    #[test]
    fn url_macos_ignores_names_that_would_misparse() {
        // A name like "1080p Cam" reads as index 1080 and "A:B" splits, so the index is used.
        let url = device_url(
            Platform::MacOs,
            Some(dev("1080p: Cam", 3)),
            Some(dev("Mic: A", 11)),
        );
        assert_eq!(url.unwrap(), "av://avfoundation:3:11");
    }

    #[test]
    fn url_windows_dshow() {
        let url = device_url(
            Platform::Windows,
            Some(dev("Integrated Camera", 0)),
            Some(dev("Microphone (Realtek Audio)", 0)),
        );
        assert_eq!(
            url.unwrap(),
            "av://dshow:video=Integrated Camera:audio=Microphone (Realtek Audio)"
        );
    }

    #[test]
    fn url_windows_video_only_and_audio_only() {
        assert_eq!(
            device_url(Platform::Windows, Some(dev("Cam Link 4K", 0)), None).unwrap(),
            "av://dshow:video=Cam Link 4K"
        );
        assert_eq!(
            device_url(Platform::Windows, None, Some(dev("Mic", 0))).unwrap(),
            "av://dshow:audio=Mic"
        );
    }

    #[test]
    fn url_requires_a_device() {
        for p in [Platform::MacOs, Platform::Windows] {
            assert_eq!(device_url(p, None, None), Err(UrlError::NoDevice));
        }
    }

    #[test]
    fn url_escapes_reserved_characters() {
        // dshow has no escape syntax, so a colon is refused, never written.
        for bad in ["Cam: 4K", ":Cam", "Cam:"] {
            let err = device_url(Platform::Windows, Some(dev(bad, 0)), None).unwrap_err();
            assert!(
                matches!(
                    err,
                    UrlError::UnsafeName {
                        kind: Kind::Video,
                        ..
                    }
                ),
                "{bad}"
            );
            let err = device_url(Platform::Windows, None, Some(dev(bad, 0))).unwrap_err();
            assert!(
                matches!(
                    err,
                    UrlError::UnsafeName {
                        kind: Kind::Audio,
                        ..
                    }
                ),
                "{bad}"
            );
        }
        for bad in ["", "Cam\nLink", "Cam\0", "Cam\t"] {
            assert!(
                device_url(Platform::Windows, Some(dev(bad, 0)), None).is_err(),
                "{bad:?}"
            );
        }
        // The audio name is checked even when the camera is fine.
        assert!(
            device_url(
                Platform::Windows,
                Some(dev("Cam", 0)),
                Some(dev("Mic: x", 0))
            )
            .is_err()
        );
    }

    #[test]
    fn url_keeps_quotes_equals_spaces_and_non_ascii() {
        // dshow reads to the next colon, so these need no escape and escaping would corrupt them.
        let url = device_url(
            Platform::Windows,
            Some(dev("Bob's \"Cam\" a=b", 0)),
            Some(dev("Mikrofon (Webcam für Büro) 日本語", 0)),
        )
        .unwrap();
        assert_eq!(
            url,
            "av://dshow:video=Bob's \"Cam\" a=b:audio=Mikrofon (Webcam für Büro) 日本語"
        );
    }

    #[test]
    fn url_error_names_the_input() {
        let err = device_url(Platform::Windows, None, Some(dev("a:b", 0))).unwrap_err();
        assert!(err.to_string().starts_with("audio input name"));
    }

    #[test]
    fn mode_options() {
        let opts = super::mode_options(&mode(1280, 720, 30.0), Some(PixelFormat::Uyvy422));
        assert_eq!(
            opts,
            vec![
                ("framerate".to_string(), "30".to_string()),
                ("video_size".to_string(), "1280x720".to_string()),
                ("pixel_format".to_string(), "uyvy422".to_string()),
            ]
        );
        assert_eq!(super::mode_options(&mode(640, 480, 15.0), None).len(), 2);
    }

    #[test]
    fn mode_options_pixel_format_names() {
        let name = |p| super::mode_options(&mode(1, 1, 30.0), Some(p))[2].1.clone();
        assert_eq!(name(PixelFormat::Bgr0), "bgr0");
        assert_eq!(name(PixelFormat::Yuyv422), "yuyv422");
        assert_eq!(name(PixelFormat::Nv12), "nv12");
    }

    #[test]
    fn frame_rate_keeps_ntsc_apart_from_30() {
        assert_eq!(frame_rate(30.0), "30");
        assert_eq!(frame_rate(29.97), "30000/1001");
        assert_eq!(frame_rate(29.970030), "30000/1001");
        assert_eq!(frame_rate(29.97002997), "30000/1001");
        assert_eq!(frame_rate(23.976), "24000/1001");
        assert_eq!(frame_rate(59.94), "60000/1001");
        assert_eq!(frame_rate(60.0), "60");
        assert_eq!(frame_rate(25.0), "25");
        assert_eq!(frame_rate(7.5), "7.5");
        assert_eq!(frame_rate(14.985), "15000/1001");
    }

    #[test]
    fn option_string_joins_with_commas() {
        let opts = super::mode_options(&mode(1280, 720, 29.97), None);
        assert_eq!(
            lavf_option_string(&opts),
            "framerate=30000/1001,video_size=1280x720"
        );
    }

    #[test]
    fn option_string_plain_values_stay_plain() {
        let opts = super::mode_options(&mode(1920, 1080, 30.0), Some(PixelFormat::Nv12));
        assert_eq!(
            lavf_option_string(&opts),
            "framerate=30,video_size=1920x1080,pixel_format=nv12"
        );
        assert_eq!(lavf_option_string(&[]), "");
    }

    #[test]
    fn option_string_protects_separators_in_values() {
        let opts = vec![("k".to_string(), "a,b=c d%".to_string())];
        assert_eq!(lavf_option_string(&opts), "k=%8%a,b=c d%");
    }
}
