//! Camera RAW photos (LibRaw) and phone photos (HEIF, AVIF through libheif): the kind of a file,
//! its camera facts, and the default develop to a 16-bit RGB picture.
//!
//! Without LibRaw or libheif at build time the crate still builds, and those kinds say that they
//! are not available, as `anyplay-player` does without libmpv.

pub mod exif;
mod facts;
mod heif;
mod kind;
mod libraw;

pub use facts::{
    PhotoFacts, PictureColor, aperture_text, bit_depth_text, capture_time_text, focal_text,
    shutter_text, size_text,
};
pub use kind::{MAGIC_LEN, PhotoKind, RAW_FORMATS, RawFormat, extensions, kind, kind_of};

use std::path::Path;

#[derive(Debug)]
pub enum PhotoError {
    /// The file is not a photo of a kind that this crate knows.
    NotAPhoto,
    /// This build has no library for the kind.
    NotAvailable(PhotoKind),
    /// The library cannot read the file. One line from the library.
    Unreadable(String),
    Io(std::io::Error),
}

impl std::fmt::Display for PhotoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PhotoError::NotAPhoto => f.write_str("not a photo"),
            PhotoError::NotAvailable(k) => write!(f, "{} is not available in this build", k.name()),
            PhotoError::Unreadable(r) => f.write_str(r),
            PhotoError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PhotoError {}

impl From<std::io::Error> for PhotoError {
    fn from(e: std::io::Error) -> Self {
        PhotoError::Io(e)
    }
}

/// A developed picture: RGB, 16 bits for each channel, rows top to bottom, no padding.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u16>,
    pub color: PictureColor,
}

impl Picture {
    /// The picture as a binary PPM (P6, maxval 65535, big-endian), which FFmpeg's ppm_pipe
    /// demuxer reads as one still.
    pub fn to_ppm(&self) -> Vec<u8> {
        let head = format!("P6\n{} {}\n65535\n", self.width, self.height);
        let mut out = Vec::with_capacity(head.len() + self.rgb.len() * 2);
        out.extend_from_slice(head.as_bytes());
        for v in &self.rgb {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out
    }

    /// The pixel at x, y.
    pub fn pixel(&self, x: u32, y: u32) -> [u16; 3] {
        let i = 3 * (y as usize * self.width as usize + x as usize);
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
}

/// Which libraries a call may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backends {
    pub libraw: bool,
    pub libheif: bool,
}

impl Backends {
    /// What this build links.
    pub const BUILT: Backends = Backends {
        libraw: libraw::AVAILABLE,
        libheif: heif::AVAILABLE,
    };
    pub const NONE: Backends = Backends {
        libraw: false,
        libheif: false,
    };

    fn check(self, k: PhotoKind) -> Result<(), PhotoError> {
        let ok = if k.is_raw() {
            self.libraw
        } else {
            self.libheif
        };
        if ok {
            Ok(())
        } else {
            Err(PhotoError::NotAvailable(k))
        }
    }
}

fn kind_or_err(path: &Path) -> Result<PhotoKind, PhotoError> {
    kind(path)?.ok_or(PhotoError::NotAPhoto)
}

/// The camera facts. Reads the header only: no decode.
pub fn header(path: &Path) -> Result<PhotoFacts, PhotoError> {
    header_with(Backends::BUILT, path)
}

pub fn header_with(b: Backends, path: &Path) -> Result<PhotoFacts, PhotoError> {
    let k = kind_or_err(path)?;
    b.check(k)?;
    match k {
        PhotoKind::Raw(_) => libraw::header(path, k),
        PhotoKind::Heif | PhotoKind::Avif => heif::header(path, k),
    }
}

/// The default develop: as-shot white balance, camera matrix to sRGB, sRGB curve, no
/// automatic brightness, highlights clipped. HEIF and AVIF keep their own color.
pub fn develop(path: &Path) -> Result<Picture, PhotoError> {
    develop_with(Backends::BUILT, path)
}

pub fn develop_with(b: Backends, path: &Path) -> Result<Picture, PhotoError> {
    let k = kind_or_err(path)?;
    b.check(k)?;
    match k {
        PhotoKind::Raw(_) => libraw::develop(path),
        PhotoKind::Heif | PhotoKind::Avif => heif::develop(path),
    }
}

/// Bits needed for `max`: 16383 is 14 bit.
#[cfg_attr(not(anyplay_libraw), allow(dead_code))]
pub(crate) fn bits_for(max: u32) -> Option<u32> {
    (max > 0).then(|| 32 - max.leading_zeros())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_depth_of_a_raw_comes_from_its_white_level() {
        assert_eq!(bits_for(4095), Some(12));
        assert_eq!(bits_for(16383), Some(14));
        assert_eq!(bits_for(65535), Some(16));
        assert_eq!(bits_for(0), None);
    }

    #[test]
    fn ppm_is_big_endian_rgb() {
        let p = Picture {
            width: 1,
            height: 1,
            rgb: vec![0x0102, 0x0304, 0x0506],
            color: PictureColor::SRGB,
        };
        assert_eq!(p.to_ppm(), b"P6\n1 1\n65535\n\x01\x02\x03\x04\x05\x06");
        assert_eq!(p.pixel(0, 0), [0x0102, 0x0304, 0x0506]);
    }
}
