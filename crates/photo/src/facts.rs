//! The camera facts of a photo and their text.

use crate::PhotoKind;

/// What the header of a photo says. `None` is a value that the file does not give.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoFacts {
    pub kind: PhotoKind,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<u32>,
    pub shutter_s: Option<f64>,
    pub aperture: Option<f64>,
    pub focal_mm: Option<f64>,
    /// "YYYY-MM-DD HH:MM:SS", camera time.
    pub capture_time: Option<String>,
    /// The sensor's picture area (RAW) or the coded picture (HEIF, AVIF).
    pub raw_size: Option<(u32, u32)>,
    pub bit_depth: Option<u32>,
    /// The picture that the develop gives, after the orientation.
    pub size: (u32, u32),
    pub color: PictureColor,
}

/// The color of a developed picture, as mpv names it (`vf=format`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureColor {
    pub primaries: &'static str,
    pub transfer: &'static str,
    /// The file does not give the primaries or the transfer, so AnyPlay chose sRGB for it.
    pub assumed: bool,
}

impl PictureColor {
    /// The develop of a RAW: sRGB primaries (the same as Rec.709) and the sRGB curve.
    pub const SRGB: PictureColor = PictureColor {
        primaries: "bt.709",
        transfer: "srgb",
        assumed: false,
    };

    /// The COLOR fact: "SRGB FULL SDR", or the tags of a HEIF picture.
    pub fn text(&self) -> String {
        let p = match self.primaries {
            "bt.709" => "SRGB",
            "display-p3" => "P3",
            "bt.2020" => "BT.2020",
            other => other,
        };
        let range = match self.transfer {
            "pq" => "PQ",
            "hlg" => "HLG",
            _ => "SDR",
        };
        format!("{} FULL {range}", p.to_uppercase())
    }

    pub fn is_hdr(&self) -> bool {
        matches!(self.transfer, "pq" | "hlg")
    }
}

/// A shutter time: "1/250 s" below 0.3 s, else seconds with at most one decimal.
pub fn shutter_text(s: f64) -> String {
    if s < 0.3 {
        format!("1/{} s", (1.0 / s).round() as u64)
    } else {
        format!("{} s", one_decimal(s))
    }
}

/// An f-number: "f/2.8", "f/8".
pub fn aperture_text(f: f64) -> String {
    format!("f/{}", one_decimal(f))
}

pub fn focal_text(mm: f64) -> String {
    format!("{} mm", one_decimal(mm))
}

pub fn size_text(w: u32, h: u32) -> String {
    format!("{w}\u{d7}{h}")
}

pub fn bit_depth_text(bits: u32) -> String {
    format!("{bits} bit")
}

/// "2026:12:16 10:30:05" (EXIF) to "2026-12-16 10:30:05". A blank or broken date is `None`.
pub fn capture_time_text(exif: &str) -> Option<String> {
    let b = exif.trim().as_bytes();
    if b.len() != 19 {
        return None;
    }
    let digits = [0..4, 5..7, 8..10, 11..13, 14..16, 17..19];
    if !digits
        .iter()
        .all(|r| b[r.clone()].iter().all(u8::is_ascii_digit))
    {
        return None;
    }
    let s = std::str::from_utf8(b).ok()?;
    Some(format!(
        "{}-{}-{} {}",
        &s[0..4],
        &s[5..7],
        &s[8..10],
        &s[11..19]
    ))
}

/// One decimal place, none for a whole number: 2.8, 8, 18.5.
fn one_decimal(v: f64) -> String {
    let t = format!("{v:.1}");
    t.strip_suffix(".0").map(str::to_owned).unwrap_or(t)
}
