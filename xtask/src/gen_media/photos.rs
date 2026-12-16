//! The photos set: a DNG written here, a HEIC wrapped here around an HEVC frame, and an AVIF
//! from the reference ffmpeg. See `media/photos.toml`.

use serde::Deserialize;
use std::path::Path;

pub const SET: &str = include_str!("../../media/photos.toml");

/// What the DNG says, for the tests that read it back.
pub const MAKE: &str = "AnyPlay";
pub const MODEL: &str = "Test DNG";
pub const LENS: &str = "Test Lens 35mm";
pub const ISO: u16 = 200;
pub const CAPTURE_TIME: &str = "2026:12:16 10:30:05";
pub const WHITE_LEVEL: u32 = 16383;
/// Red and blue against green in the mosaic, and the AsShotNeutral that says so.
pub const AS_SHOT: [f64; 3] = [0.5, 1.0, 0.8];

#[derive(Debug, Deserialize)]
struct Set {
    photo: Vec<Photo>,
}

#[derive(Debug, Deserialize)]
pub struct Photo {
    pub name: String,
    pub kind: String,
    pub video_size: String,
}

pub fn photos() -> Result<Vec<Photo>, String> {
    let s: Set = toml::from_str(SET).map_err(|e| format!("photos.toml: {e}"))?;
    Ok(s.photo)
}

fn size(p: &Photo) -> Result<(u32, u32), String> {
    super::parse_size(&p.video_size).ok_or_else(|| format!("{}: bad video_size", p.name))
}

/// Makes `p` at `out`. The DNG needs no tool; the others need `ffmpeg`.
pub fn make(p: &Photo, ffmpeg: &Path, out: &Path) -> Result<(), String> {
    let (w, h) = size(p)?;
    let bytes = match p.kind.as_str() {
        "dng" => dng(w, h),
        "heic" => heic(&hevc_frame(ffmpeg, w, h, out)?, w, h)?,
        "avif" => {
            let src = format!("testsrc2=size={w}x{h}:rate=1");
            let args = [
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &src,
                "-frames:v",
                "1",
                "-c:v",
                "libaom-av1",
                "-cpu-used",
                "8",
                "-still-picture",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "avif",
            ];
            let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            a.push(out.display().to_string());
            super::run_ffmpeg(ffmpeg, &a)?;
            return Ok(());
        }
        k => return Err(format!("{}: unknown kind {k}", p.name)),
    };
    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))
}

// ---- TIFF ----

const BYTE: u16 = 1;
const ASCII: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;
const SRATIONAL: u16 = 10;

struct Tag {
    tag: u16,
    ty: u16,
    count: u32,
    data: Vec<u8>,
}

fn ascii(tag: u16, s: &str) -> Tag {
    let mut data = s.as_bytes().to_vec();
    data.push(0);
    Tag {
        tag,
        ty: ASCII,
        count: data.len() as u32,
        data,
    }
}
fn short(tag: u16, v: &[u16]) -> Tag {
    Tag {
        tag,
        ty: SHORT,
        count: v.len() as u32,
        data: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}
fn long(tag: u16, v: u32) -> Tag {
    Tag {
        tag,
        ty: LONG,
        count: 1,
        data: v.to_le_bytes().to_vec(),
    }
}
fn bytes(tag: u16, v: &[u8]) -> Tag {
    Tag {
        tag,
        ty: BYTE,
        count: v.len() as u32,
        data: v.to_vec(),
    }
}
fn rational(tag: u16, v: &[(u32, u32)]) -> Tag {
    let data = v
        .iter()
        .flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat())
        .collect();
    Tag {
        tag,
        ty: RATIONAL,
        count: v.len() as u32,
        data,
    }
}
fn srational(tag: u16, v: &[(i32, i32)]) -> Tag {
    let data = v
        .iter()
        .flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat())
        .collect();
    Tag {
        tag,
        ty: SRATIONAL,
        count: v.len() as u32,
        data,
    }
}

/// One IFD at `at`, with its values after the table. Tags must be in ascending order.
fn ifd(at: u32, tags: &[Tag]) -> Vec<u8> {
    let mut head = (tags.len() as u16).to_le_bytes().to_vec();
    let mut data = Vec::new();
    let data_at = at + 2 + 12 * tags.len() as u32 + 4;
    for t in tags {
        head.extend_from_slice(&t.tag.to_le_bytes());
        head.extend_from_slice(&t.ty.to_le_bytes());
        head.extend_from_slice(&t.count.to_le_bytes());
        if t.data.len() <= 4 {
            let mut v = t.data.clone();
            v.resize(4, 0);
            head.extend_from_slice(&v);
        } else {
            head.extend_from_slice(&(data_at + data.len() as u32).to_le_bytes());
            data.extend_from_slice(&t.data);
            if data.len() % 2 == 1 {
                data.push(0);
            }
        }
    }
    head.extend_from_slice(&0u32.to_le_bytes());
    head.extend(data);
    head
}

fn exif_tags() -> Vec<Tag> {
    vec![
        rational(0x829a, &[(1, 125)]),
        rational(0x829d, &[(4, 1)]),
        short(0x8827, &[ISO]),
        ascii(0x9003, CAPTURE_TIME),
        rational(0x920a, &[(35, 1)]),
        ascii(0xa434, LENS),
    ]
}

/// A TIFF block with `ifd0` tags, an Exif IFD, and `tail` after both; `ifd0` gets the Exif
/// pointer (0x8769) and, given `strip_tag`, the offset of `tail` in that tag.
fn tiff(ifd0: impl Fn(u32, u32) -> Vec<Tag>, tail: &[u8]) -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    // Sizes do not depend on the offsets, so a first pass finds them.
    let first = ifd(8, &ifd0(0, 0));
    let exif_at = 8 + first.len() as u32;
    let exif = ifd(exif_at, &exif_tags());
    let tail_at = exif_at + exif.len() as u32;
    out.extend(ifd(8, &ifd0(exif_at, tail_at)));
    out.extend(exif);
    out.extend_from_slice(tail);
    out
}

/// The mosaic value at x, y: a grey ramp, with red and blue scaled by `AS_SHOT`.
pub fn mosaic(x: u32, y: u32, w: u32) -> u16 {
    let g = 1000.0 + 9000.0 * x as f64 / w as f64;
    let k = match (y % 2, x % 2) {
        (0, 0) => AS_SHOT[0],
        (1, 1) => AS_SHOT[2],
        _ => AS_SHOT[1],
    };
    (g * k).round() as u16
}

pub fn dng(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((w * h * 2) as usize);
    for y in 0..h {
        for x in 0..w {
            pixels.extend_from_slice(&mosaic(x, y, w).to_le_bytes());
        }
    }
    let n = pixels.len() as u32;
    let neutral: Vec<(u32, u32)> = AS_SHOT
        .iter()
        .map(|v| ((v * 10000.0) as u32, 10000))
        .collect();
    tiff(
        |exif_at, strip_at| {
            vec![
                long(254, 0),
                long(256, w),
                long(257, h),
                short(258, &[16]),
                short(259, &[1]),
                short(262, &[32803]),
                ascii(271, MAKE),
                ascii(272, MODEL),
                long(273, strip_at),
                short(274, &[1]),
                short(277, &[1]),
                long(278, h),
                long(279, n),
                short(284, &[1]),
                ascii(306, CAPTURE_TIME),
                short(33421, &[2, 2]),
                bytes(33422, &[0, 1, 1, 2]),
                long(34665, exif_at),
                bytes(50706, &[1, 4, 0, 0]),
                bytes(50707, &[1, 1, 0, 0]),
                ascii(50708, MODEL),
                long(50714, 0),
                long(50717, WHITE_LEVEL),
                // XYZ to camera: the sRGB matrix, so the camera is close to sRGB.
                srational(
                    50721,
                    &[
                        (32404542, 10000000),
                        (-15371385, 10000000),
                        (-4985314, 10000000),
                        (-9692660, 10000000),
                        (18760108, 10000000),
                        (415560, 10000000),
                        (556434, 10000000),
                        (-2040259, 10000000),
                        (10572252, 10000000),
                    ],
                ),
                rational(50728, &neutral),
                short(50778, &[21]),
            ]
        },
        &pixels,
    )
}

// ---- HEIC ----

/// One HEVC frame (Annex B) from the reference ffmpeg.
fn hevc_frame(ffmpeg: &Path, w: u32, h: u32, out: &Path) -> Result<Vec<u8>, String> {
    let tmp = out.with_extension("hevc");
    let src = format!("testsrc2=size={w}x{h}:rate=1");
    let args = [
        "-y",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        &src,
        "-frames:v",
        "1",
        "-c:v",
        "libx265",
        "-x265-params",
        "log-level=error",
        "-pix_fmt",
        "yuv420p",
        "-f",
        "hevc",
    ];
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    a.push(tmp.display().to_string());
    super::run_ffmpeg(ffmpeg, &a)?;
    let b = std::fs::read(&tmp).map_err(|e| format!("{}: {e}", tmp.display()));
    let _ = std::fs::remove_file(&tmp);
    b
}

/// The NAL units of an Annex B stream, without start codes.
fn nals(b: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= b.len() {
        if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (k, s) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map_or(b.len(), |n| n - 3);
        while end > *s && b[end - 1] == 0 {
            end -= 1;
        }
        out.push(&b[*s..end]);
    }
    out
}

fn nal_type(n: &[u8]) -> u8 {
    (n[0] >> 1) & 0x3f
}

/// The profile, tier and level bytes of an SPS (12 bytes after the first), unescaped.
fn sps_ptl(sps: &[u8]) -> Result<[u8; 12], String> {
    let mut raw = Vec::new();
    let mut zeros = 0;
    for &b in &sps[2..] {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        raw.push(b);
    }
    // Byte 0: vps id, max sub layers, nesting. Then 12 bytes of general profile_tier_level.
    raw.get(1..13)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| "SPS too short".to_string())
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((8 + body.len()) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

fn full(kind: &[u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
    let mut b = vec![version, 0, 0, 0];
    b.extend_from_slice(body);
    boxed(kind, &b)
}

fn hvcc(vps: &[u8], sps: &[u8], pps: &[u8]) -> Result<Vec<u8>, String> {
    let ptl = sps_ptl(sps)?;
    let mut b = vec![1];
    b.extend_from_slice(&ptl);
    b.extend_from_slice(&[0xf0, 0x00, 0xfc, 0xfd, 0xf8, 0xf8, 0, 0, 0x0f, 3]);
    for n in [vps, sps, pps] {
        b.push(0x80 | nal_type(n));
        b.extend_from_slice(&1u16.to_be_bytes());
        b.extend_from_slice(&(n.len() as u16).to_be_bytes());
        b.extend_from_slice(n);
    }
    Ok(boxed(b"hvcC", &b))
}

/// A HEIF file: item 1 is the HEVC picture, item 2 its EXIF.
pub fn heic(annex_b: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let all = nals(annex_b);
    let find = |t: u8| {
        all.iter()
            .find(|n| nal_type(n) == t)
            .copied()
            .ok_or(format!("no NAL {t}"))
    };
    let (vps, sps, pps) = (find(32)?, find(33)?, find(34)?);
    let mut picture = Vec::new();
    for n in all.iter().filter(|n| nal_type(n) < 32) {
        picture.extend_from_slice(&(n.len() as u32).to_be_bytes());
        picture.extend_from_slice(n);
    }
    let mut exif = 0u32.to_be_bytes().to_vec();
    exif.extend(tiff(
        |exif_at, _| {
            vec![
                ascii(271, MAKE),
                ascii(272, "Test HEIC"),
                long(34665, exif_at),
            ]
        },
        &[],
    ));

    let ftyp = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
    let meta_for = |data_at: u32| -> Result<Vec<u8>, String> {
        let hdlr = full(b"hdlr", 0, b"\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0");
        let pitm = full(b"pitm", 0, &1u16.to_be_bytes());
        let mut iloc = vec![0x44, 0x00];
        iloc.extend_from_slice(&2u16.to_be_bytes());
        for (id, off, len) in [
            (1u16, data_at, picture.len() as u32),
            (2, data_at + picture.len() as u32, exif.len() as u32),
        ] {
            iloc.extend_from_slice(&id.to_be_bytes());
            iloc.extend_from_slice(&0u16.to_be_bytes());
            iloc.extend_from_slice(&1u16.to_be_bytes());
            iloc.extend_from_slice(&off.to_be_bytes());
            iloc.extend_from_slice(&len.to_be_bytes());
        }
        let iloc = full(b"iloc", 0, &iloc);
        let mut iinf = 2u16.to_be_bytes().to_vec();
        iinf.extend(full(b"infe", 2, b"\0\x01\0\0hvc1\0"));
        iinf.extend(full(b"infe", 2, b"\0\x02\0\0Exif\0"));
        let iinf = full(b"iinf", 0, &iinf);
        let iref = full(b"iref", 0, &boxed(b"cdsc", &[0, 2, 0, 1, 0, 1]));
        let mut ispe = w.to_be_bytes().to_vec();
        ispe.extend_from_slice(&h.to_be_bytes());
        let ipco = boxed(
            b"ipco",
            &[hvcc(vps, sps, pps)?, full(b"ispe", 0, &ispe)].concat(),
        );
        let ipma = full(b"ipma", 0, &[0, 0, 0, 1, 0, 1, 2, 0x81, 0x02]);
        let iprp = boxed(b"iprp", &[ipco, ipma].concat());
        Ok(full(
            b"meta",
            0,
            &[hdlr, pitm, iloc, iinf, iref, iprp].concat(),
        ))
    };
    // The meta size does not depend on the offsets in it.
    let meta_len = meta_for(0)?.len() as u32;
    let data_at = ftyp.len() as u32 + meta_len + 8;
    let mut out = ftyp;
    out.extend(meta_for(data_at)?);
    out.extend(boxed(b"mdat", &[picture, exif].concat()));
    Ok(out)
}
