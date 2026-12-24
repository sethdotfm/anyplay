//! Still images: a PNG, JPEG, TIFF or APNG file is one picture with no time line.

use crate::{MediaInfo, TrackKind};

/// What the header probe says about a still.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StillImage {
    pub width: u32,
    pub height: u32,
    /// ffprobe `codec_name`: png, mjpeg, tiff or apng.
    pub codec: String,
    /// Always 1. An APNG shows its first frame.
    pub frames: u32,
}

/// ffprobe `codec_name` of the still formats. The format table of this crate lists them as the
/// still image family.
const STILL_CODECS: &[&str] = &["png", "apng", "mjpeg", "tiff", "dpx", "exr"];

/// The image demuxers. The pinned build has `image2` and `apng`; a full FFmpeg names a PNG
/// `png_pipe` and a JPEG `jpeg_pipe`. MJPEG in a movie has a container of its own, so it is
/// not a still.
fn is_image_demuxer(format_name: &str) -> bool {
    let first = format_name.split(',').next().unwrap_or("");
    first == "image2" || first == "apng" || first == "jpeg_mpf" || first.ends_with("_pipe")
}

impl MediaInfo {
    /// The picture of a still, or `None` for any other file.
    pub fn still_image(&self) -> Option<StillImage> {
        let format = self.container.format_name.as_deref()?;
        if !is_image_demuxer(format) || self.tracks.iter().any(|t| t.kind == TrackKind::Audio) {
            return None;
        }
        let mut video = self.video_tracks();
        let track = video.next()?;
        if video.next().is_some() && !format.starts_with("jpeg_mpf") {
            return None;
        }
        let codec = track.codec_name.as_deref()?;
        if !STILL_CODECS.contains(&codec) {
            return None;
        }
        let v = track.video()?;
        Some(StillImage {
            width: v.width?,
            height: v.height?,
            codec: codec.to_owned(),
            frames: 1,
        })
    }

    pub fn is_still(&self) -> bool {
        self.still_image().is_some()
    }

    /// A still has no length. The image demuxer's one-frame duration is not one.
    pub fn still_duration(&self) -> Option<f64> {
        None
    }
}
