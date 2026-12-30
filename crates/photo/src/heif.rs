//! HEIC, HEIF and AVIF through libheif (LGPL-3.0, linked dynamically). Its HEVC decoder is the
//! FFmpeg plugin and its AV1 decoder dav1d; the camera facts come from the EXIF item.

use crate::{PhotoError, PhotoFacts, PhotoKind, Picture, PictureColor};
use std::path::Path;

pub const AVAILABLE: bool = cfg!(anyplay_libheif);

/// Code 2 of ITU-T H.273: the file does not say.
const UNSPECIFIED: i32 = 2;

/// Bytes. A matrix profile is a few KB; a larger one is a table profile, which is not mapped.
#[cfg_attr(not(anyplay_libheif), allow(dead_code))]
const MAX_ICC: usize = 4 << 20;

/// The color of a picture from its nclx codes (primaries, transfer) and its ICC profile. The
/// profile fills only what nclx leaves open, and sRGB, marked as assumed, fills the rest.
#[cfg_attr(not(anyplay_libheif), allow(dead_code))]
fn color_of(nclx: Option<(i32, i32)>, icc: Option<&[u8]>) -> PictureColor {
    let given = |code: i32| (code != UNSPECIFIED).then_some(code);
    let (p, t) = nclx.map_or((None, None), |(p, t)| (given(p), given(t)));
    let (icc_p, icc_t) = icc.and_then(icc_color).unwrap_or((None, None));
    let primaries = p.map(primaries_name).or(icc_p);
    let transfer = t.map(transfer_name).or(icc_t);
    PictureColor {
        primaries: primaries.unwrap_or(PictureColor::SRGB.primaries),
        transfer: transfer.unwrap_or(PictureColor::SRGB.transfer),
        assumed: primaries.is_none() || transfer.is_none(),
    }
}

/// The mpv names of the primaries and transfer of an RGB matrix profile, each `None` when it is
/// not one that AnyPlay knows. The bytes come from the file, so each read checks its range.
fn icc_color(icc: &[u8]) -> Option<(Option<&'static str>, Option<&'static str>)> {
    let icc = icc.get(..be32(icc, 0)? as usize)?;
    if icc.get(36..40)? != b"acsp" || icc.get(16..24)? != b"RGB XYZ " {
        return None;
    }
    let count = be32(icc, 128)? as usize;
    let table = icc.get(132..count.checked_mul(12)?.checked_add(132)?)?;
    let tags = table.as_chunks::<12>().0;
    // Tables and a cicp tag take the place of the matrix and the curves.
    if tags
        .iter()
        .any(|t| matches!(&t[..3], b"A2B" | b"D2B") || &t[..4] == b"cicp")
    {
        return None;
    }
    let tag = |name: &[u8; 4]| {
        let t = tags.iter().find(|t| t[..4] == name[..])?;
        let at = be32(t, 4)? as usize;
        icc.get(at..at.checked_add(be32(t, 8)? as usize)?)
    };
    let mut xyz = [[0.0; 3]; 3];
    for (c, name) in xyz.iter_mut().zip([b"rXYZ", b"gXYZ", b"bXYZ"]) {
        let d = tag(name)?;
        if d.get(..4)? != b"XYZ " {
            return None;
        }
        for (i, v) in c.iter_mut().enumerate() {
            *v = s15_fixed16(d, 8 + 4 * i)?;
        }
    }
    let primaries = ICC_PRIMARIES
        .iter()
        .find(|(_, known)| {
            let mut pairs = xyz.as_flattened().iter().zip(known.as_flattened());
            pairs.all(|(a, b)| (a - b).abs() <= 0.002)
        })
        .map(|(name, _)| *name);
    let srgb = [b"rTRC", b"gTRC", b"bTRC"]
        .into_iter()
        .all(|name| tag(name).and_then(is_srgb_curve) == Some(true));
    Some((primaries, srgb.then_some(PictureColor::SRGB.transfer)))
}

/// Red, green and blue colorants of an ICC profile: XYZ, adapted to D50.
const ICC_PRIMARIES: [(&str, [[f64; 3]; 3]); 2] = [
    (
        "bt.709",
        [
            [0.4361, 0.2225, 0.0139],
            [0.3851, 0.7169, 0.0971],
            [0.1431, 0.0606, 0.7141],
        ],
    ),
    (
        "display-p3",
        [
            [0.5151, 0.2412, -0.0011],
            [0.2920, 0.6922, 0.0419],
            [0.1571, 0.0666, 0.7841],
        ],
    ),
];

/// True when a `para` or `curv` tag is the sRGB curve. A gamma of 2.2 is up to 0.008 from it.
fn is_srgb_curve(d: &[u8]) -> Option<bool> {
    const STEPS: u32 = 32;
    for i in 0..=STEPS {
        let x = f64::from(i) / f64::from(STEPS);
        let want = if x <= 0.040_45 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        };
        // Written so that a NaN from bad parameters is a mismatch.
        let near = (curve_at(d, x)? - want).abs() <= 0.003;
        if !near {
            return Some(false);
        }
    }
    Some(true)
}

/// The light that an ICC curve gives for the code value `x`, 0 to 1. `None` for a parametric
/// type that no sRGB curve uses.
fn curve_at(d: &[u8], x: f64) -> Option<f64> {
    match d.get(..4)? {
        b"para" if d.get(8..10)? == [0, 3] => {
            let p = |i: usize| s15_fixed16(d, 12 + 4 * i);
            let (g, a, b, c, cut) = (p(0)?, p(1)?, p(2)?, p(3)?, p(4)?);
            Some(if x >= cut { (a * x + b).powf(g) } else { c * x })
        }
        b"curv" => {
            let n = be32(d, 8)? as usize;
            let table = d.get(12..n.checked_mul(2)?.checked_add(12)?)?;
            let table = table.as_chunks::<2>().0;
            match table {
                [] => Some(x),
                [g] => Some(x.powf(f64::from(u16::from_be_bytes(*g)) / 256.0)),
                _ => {
                    let pos = x * (n - 1) as f64;
                    let i = (pos as usize).min(n - 2);
                    let v = |i: usize| f64::from(u16::from_be_bytes(table[i])) / 65535.0;
                    Some(v(i) + (v(i + 1) - v(i)) * (pos - i as f64))
                }
            }
        }
        _ => None,
    }
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_be_bytes(b.get(at..end)?.try_into().ok()?))
}

fn s15_fixed16(b: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(be32(b, at)? as i32) / 65536.0)
}

/// The mpv name (`vf=format`) of an H.273 primaries code.
fn primaries_name(code: i32) -> &'static str {
    match code {
        9 => "bt.2020",
        12 => "display-p3",
        11 => "dci-p3",
        5 => "bt.601-625",
        6 | 7 => "bt.601-525",
        _ => "bt.709",
    }
}

/// The mpv name (`vf=format`) of an H.273 transfer code.
fn transfer_name(code: i32) -> &'static str {
    match code {
        16 => "pq",
        18 => "hlg",
        8 => "linear",
        1 | 6 | 14 | 15 => "bt.1886",
        _ => "srgb",
    }
}

#[cfg(anyplay_libheif)]
mod ffi {
    #![allow(non_camel_case_types)]
    use std::ffi::{c_char, c_int, c_void};

    #[repr(C)]
    pub struct heif_error {
        pub code: c_int,
        pub subcode: c_int,
        pub message: *const c_char,
    }

    #[repr(C)]
    pub struct heif_color_profile_nclx {
        pub version: u8,
        pub color_primaries: c_int,
        pub transfer_characteristics: c_int,
        pub matrix_coefficients: c_int,
        pub full_range_flag: u8,
    }

    pub enum Ctx {}
    pub enum Handle {}
    pub enum Image {}

    pub const COLORSPACE_RGB: c_int = 1;
    pub const CHROMA_RGB: c_int = 10;
    pub const CHROMA_RRGGBB_LE: c_int = 14;
    pub const CHANNEL_INTERLEAVED: c_int = 10;

    unsafe extern "C" {
        pub fn heif_init(params: *mut c_void) -> heif_error;
        pub fn heif_context_alloc() -> *mut Ctx;
        pub fn heif_context_free(c: *mut Ctx);
        pub fn heif_context_read_from_file(
            c: *mut Ctx,
            f: *const c_char,
            o: *const c_void,
        ) -> heif_error;
        #[cfg(not(unix))]
        pub fn heif_context_read_from_memory_without_copy(
            c: *mut Ctx,
            mem: *const c_void,
            size: usize,
            o: *const c_void,
        ) -> heif_error;
        pub fn heif_context_get_primary_image_handle(
            c: *mut Ctx,
            h: *mut *mut Handle,
        ) -> heif_error;
        pub fn heif_image_handle_release(h: *const Handle);
        pub fn heif_image_handle_get_width(h: *const Handle) -> c_int;
        pub fn heif_image_handle_get_height(h: *const Handle) -> c_int;
        pub fn heif_image_handle_get_luma_bits_per_pixel(h: *const Handle) -> c_int;
        pub fn heif_image_handle_get_number_of_metadata_blocks(
            h: *const Handle,
            t: *const c_char,
        ) -> c_int;
        pub fn heif_image_handle_get_list_of_metadata_block_IDs(
            h: *const Handle,
            t: *const c_char,
            ids: *mut u32,
            n: c_int,
        ) -> c_int;
        pub fn heif_image_handle_get_metadata_size(h: *const Handle, id: u32) -> usize;
        pub fn heif_image_handle_get_metadata(
            h: *const Handle,
            id: u32,
            out: *mut c_void,
        ) -> heif_error;
        pub fn heif_image_handle_get_nclx_color_profile(
            h: *const Handle,
            out: *mut *mut heif_color_profile_nclx,
        ) -> heif_error;
        pub fn heif_image_handle_get_raw_color_profile_size(h: *const Handle) -> usize;
        pub fn heif_image_handle_get_raw_color_profile(
            h: *const Handle,
            out: *mut c_void,
        ) -> heif_error;
        pub fn heif_nclx_color_profile_free(p: *mut heif_color_profile_nclx);
        pub fn heif_decode_image(
            h: *const Handle,
            out: *mut *mut Image,
            colorspace: c_int,
            chroma: c_int,
            o: *const c_void,
        ) -> heif_error;
        pub fn heif_image_release(i: *const Image);
        pub fn heif_image_get_width(i: *const Image, ch: c_int) -> c_int;
        pub fn heif_image_get_height(i: *const Image, ch: c_int) -> c_int;
        pub fn heif_image_get_plane_readonly(
            i: *const Image,
            ch: c_int,
            stride: *mut c_int,
        ) -> *const u8;
    }
}

#[cfg(anyplay_libheif)]
mod imp {
    use super::ffi::*;
    use super::*;
    use std::ffi::CStr;

    fn check(e: heif_error) -> Result<(), PhotoError> {
        if e.code == 0 {
            return Ok(());
        }
        let msg = if e.message.is_null() {
            "libheif failed".to_owned()
        } else {
            // SAFETY: libheif's messages are static NUL-terminated strings.
            unsafe { CStr::from_ptr(e.message) }
                .to_string_lossy()
                .into_owned()
        };
        Err(PhotoError::Unreadable(format!("libheif: {msg}")))
    }

    fn init() {
        // Loads the decoder plugins once for the process.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            let _ = heif_init(std::ptr::null_mut());
        });
    }

    /// A file context and its primary picture, freed on drop. On Windows the bytes stay here,
    /// because libheif opens a path with the ANSI code page.
    struct File {
        ctx: *mut Ctx,
        handle: *mut Handle,
        _bytes: Option<Vec<u8>>,
    }

    impl Drop for File {
        fn drop(&mut self) {
            unsafe {
                if !self.handle.is_null() {
                    heif_image_handle_release(self.handle);
                }
                heif_context_free(self.ctx);
            }
        }
    }

    impl File {
        fn open(path: &Path) -> Result<File, PhotoError> {
            init();
            let ctx = unsafe { heif_context_alloc() };
            if ctx.is_null() {
                return Err(PhotoError::Unreadable("libheif: out of memory".into()));
            }
            let mut f = File {
                ctx,
                handle: std::ptr::null_mut(),
                _bytes: None,
            };
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                let c = std::ffi::CString::new(path.as_os_str().as_bytes())
                    .map_err(|_| PhotoError::Unreadable("path has a NUL byte".into()))?;
                check(unsafe { heif_context_read_from_file(ctx, c.as_ptr(), std::ptr::null()) })?;
            }
            #[cfg(not(unix))]
            {
                let b = std::fs::read(path)?;
                check(unsafe {
                    heif_context_read_from_memory_without_copy(
                        ctx,
                        b.as_ptr().cast(),
                        b.len(),
                        std::ptr::null(),
                    )
                })?;
                f._bytes = Some(b);
            }
            check(unsafe { heif_context_get_primary_image_handle(ctx, &mut f.handle) })?;
            Ok(f)
        }

        fn color(&self) -> PictureColor {
            let nclx = self.nclx();
            let open = nclx.is_none_or(|(p, t)| p == UNSPECIFIED || t == UNSPECIFIED);
            let icc = if open { self.icc() } else { None };
            color_of(nclx, icc.as_deref())
        }

        /// The primaries and transfer codes of the nclx box.
        fn nclx(&self) -> Option<(i32, i32)> {
            let mut p: *mut heif_color_profile_nclx = std::ptr::null_mut();
            let e = unsafe { heif_image_handle_get_nclx_color_profile(self.handle, &mut p) };
            if e.code != 0 || p.is_null() {
                return None;
            }
            let c = unsafe { ((*p).color_primaries, (*p).transfer_characteristics) };
            unsafe { heif_nclx_color_profile_free(p) };
            Some(c)
        }

        fn icc(&self) -> Option<Vec<u8>> {
            let size = unsafe { heif_image_handle_get_raw_color_profile_size(self.handle) };
            if size == 0 || size > MAX_ICC {
                return None;
            }
            let mut buf = vec![0u8; size];
            check(unsafe {
                heif_image_handle_get_raw_color_profile(self.handle, buf.as_mut_ptr().cast())
            })
            .ok()?;
            Some(buf)
        }

        fn exif(&self) -> Option<crate::exif::Exif> {
            let ty = c"Exif".as_ptr();
            let n = unsafe { heif_image_handle_get_number_of_metadata_blocks(self.handle, ty) };
            if n <= 0 {
                return None;
            }
            let mut ids = vec![0u32; n as usize];
            unsafe {
                heif_image_handle_get_list_of_metadata_block_IDs(
                    self.handle,
                    ty,
                    ids.as_mut_ptr(),
                    n,
                )
            };
            let size = unsafe { heif_image_handle_get_metadata_size(self.handle, ids[0]) };
            let mut buf = vec![0u8; size];
            check(unsafe {
                heif_image_handle_get_metadata(self.handle, ids[0], buf.as_mut_ptr().cast())
            })
            .ok()?;
            crate::exif::parse_heif_block(&buf).ok()
        }
    }

    pub fn header(path: &Path, kind: PhotoKind) -> Result<PhotoFacts, PhotoError> {
        let f = File::open(path)?;
        let (w, h) = unsafe {
            (
                heif_image_handle_get_width(f.handle),
                heif_image_handle_get_height(f.handle),
            )
        };
        let bits = unsafe { heif_image_handle_get_luma_bits_per_pixel(f.handle) };
        let e = f.exif().unwrap_or_default();
        let size = (w.max(0) as u32, h.max(0) as u32);
        Ok(PhotoFacts {
            kind,
            make: e.make,
            model: e.model,
            lens: e.lens,
            iso: e.iso,
            shutter_s: e.exposure_s,
            aperture: e.f_number,
            focal_mm: e.focal_mm,
            capture_time: e.capture_time.as_deref().and_then(crate::capture_time_text),
            raw_size: (w > 0 && h > 0).then_some(size),
            bit_depth: (bits > 0).then_some(bits as u32),
            size,
            color: f.color(),
        })
    }

    pub fn develop(path: &Path) -> Result<Picture, PhotoError> {
        let f = File::open(path)?;
        let bits =
            unsafe { heif_image_handle_get_luma_bits_per_pixel(f.handle) }.clamp(8, 16) as u32;
        let chroma = if bits > 8 {
            CHROMA_RRGGBB_LE
        } else {
            CHROMA_RGB
        };
        let mut img: *mut Image = std::ptr::null_mut();
        check(unsafe {
            heif_decode_image(f.handle, &mut img, COLORSPACE_RGB, chroma, std::ptr::null())
        })?;
        struct Release(*mut Image);
        impl Drop for Release {
            fn drop(&mut self) {
                unsafe { heif_image_release(self.0) }
            }
        }
        let _r = Release(img);
        let ch = CHANNEL_INTERLEAVED;
        let (w, h) = unsafe {
            (
                heif_image_get_width(img, ch),
                heif_image_get_height(img, ch),
            )
        };
        let mut stride = 0;
        let plane = unsafe { heif_image_get_plane_readonly(img, ch, &mut stride) };
        if plane.is_null() || w <= 0 || h <= 0 || stride <= 0 {
            return Err(PhotoError::Unreadable("libheif gave no picture".into()));
        }
        let (w, h, stride) = (w as usize, h as usize, stride as usize);
        let max = ((1u32 << bits) - 1) as u64;
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            // SAFETY: libheif gives `h` rows of `stride` bytes.
            let row = unsafe { std::slice::from_raw_parts(plane.add(y * stride), stride) };
            if bits > 8 {
                for px in row[..w * 6].as_chunks::<2>().0 {
                    let v = u16::from_le_bytes(*px) as u64;
                    rgb.push(((v * 65535 + max / 2) / max) as u16);
                }
            } else {
                rgb.extend(row[..w * 3].iter().map(|v| *v as u16 * 257));
            }
        }
        Ok(Picture {
            width: w as u32,
            height: h as u32,
            rgb,
            color: f.color(),
        })
    }
}

#[cfg(anyplay_libheif)]
pub use imp::{develop, header};

#[cfg(not(anyplay_libheif))]
pub fn header(_: &Path, kind: PhotoKind) -> Result<PhotoFacts, PhotoError> {
    Err(PhotoError::NotAvailable(kind))
}

#[cfg(not(anyplay_libheif))]
pub fn develop(path: &Path) -> Result<Picture, PhotoError> {
    let k = crate::kind(path)?.ok_or(PhotoError::NotAPhoto)?;
    Err(PhotoError::NotAvailable(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red, green and blue colorants (XYZ, D50) as the published profiles give them: Apple's
    /// Display P3 and the sRGB profile of the ICC.
    const P3: [[f64; 3]; 3] = [
        [0.515_12, 0.241_20, -0.001_05],
        [0.291_98, 0.692_25, 0.041_89],
        [0.157_10, 0.066_57, 0.784_07],
    ];
    const SRGB: [[f64; 3]; 3] = [
        [0.436_07, 0.222_49, 0.013_92],
        [0.385_15, 0.716_87, 0.097_08],
        [0.143_07, 0.060_61, 0.714_10],
    ];
    const ADOBE_RGB: [[f64; 3]; 3] = [
        [0.609_74, 0.311_11, 0.019_47],
        [0.205_28, 0.625_67, 0.060_87],
        [0.149_19, 0.063_22, 0.744_57],
    ];

    fn s15(v: f64) -> [u8; 4] {
        ((v * 65536.0).round() as i32).to_be_bytes()
    }

    /// The sRGB curve as Apple writes it: a parametric curve of type 3.
    fn srgb_para() -> Vec<u8> {
        let mut c = b"para\0\0\0\0\0\x03\0\0".to_vec();
        for v in [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45] {
            c.extend(s15(v));
        }
        c
    }

    /// The sRGB curve as a table of 1024 points, as in the ICC v2 profile.
    fn srgb_table() -> Vec<u8> {
        let mut c = b"curv\0\0\0\0\0\0\x04\0".to_vec();
        for i in 0..1024 {
            let x = i as f64 / 1023.0;
            let y = if x <= 0.040_45 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
            c.extend(((y * 65535.0).round() as u16).to_be_bytes());
        }
        c
    }

    fn gamma(g: f64) -> Vec<u8> {
        let mut c = b"curv\0\0\0\0\0\0\0\x01".to_vec();
        c.extend(((g * 256.0).round() as u16).to_be_bytes());
        c
    }

    fn with_tags(tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut head = vec![0u8; 128];
        head[12..16].copy_from_slice(b"mntr");
        head[16..20].copy_from_slice(b"RGB ");
        head[20..24].copy_from_slice(b"XYZ ");
        head[36..40].copy_from_slice(b"acsp");
        head.extend((tags.len() as u32).to_be_bytes());
        let mut data = Vec::new();
        for (name, d) in tags {
            head.extend(*name);
            head.extend(((132 + 12 * tags.len() + data.len()) as u32).to_be_bytes());
            head.extend((d.len() as u32).to_be_bytes());
            data.extend(d);
            data.resize(data.len().next_multiple_of(4), 0);
        }
        head.extend(data);
        let size = (head.len() as u32).to_be_bytes();
        head[..4].copy_from_slice(&size);
        head
    }

    fn matrix_tags(xyz: [[f64; 3]; 3], curve: &[u8]) -> Vec<(&'static [u8; 4], Vec<u8>)> {
        let mut tags = Vec::new();
        for (name, c) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(xyz) {
            let mut d = b"XYZ \0\0\0\0".to_vec();
            c.iter().for_each(|v| d.extend(s15(*v)));
            tags.push((name, d));
        }
        for name in [b"rTRC", b"gTRC", b"bTRC"] {
            tags.push((name, curve.to_vec()));
        }
        tags
    }

    fn profile(xyz: [[f64; 3]; 3], curve: &[u8]) -> Vec<u8> {
        with_tags(&matrix_tags(xyz, curve))
    }

    fn named(primaries: &'static str, transfer: &'static str, assumed: bool) -> PictureColor {
        PictureColor {
            primaries,
            transfer,
            assumed,
        }
    }

    #[test]
    fn icc_display_p3_and_srgb_are_used_when_nclx_gives_nothing() {
        for curve in [srgb_para(), srgb_table()] {
            for nclx in [None, Some((2, 2))] {
                let p3 = color_of(nclx, Some(&profile(P3, &curve)));
                assert_eq!(p3, named("display-p3", "srgb", false), "{nclx:?}");
                assert_eq!(p3.text(), "P3 FULL SDR");
                assert_eq!(
                    color_of(nclx, Some(&profile(SRGB, &curve))),
                    PictureColor::SRGB,
                    "{nclx:?}"
                );
            }
        }
    }

    #[test]
    fn nclx_wins_over_the_icc_profile() {
        let p3 = profile(P3, &srgb_para());
        assert_eq!(
            color_of(Some((9, 16)), Some(&p3)),
            named("bt.2020", "pq", false)
        );
        assert_eq!(color_of(Some((1, 13)), Some(&p3)), PictureColor::SRGB);
        // The profile fills only the part that nclx leaves open.
        assert_eq!(
            color_of(Some((2, 16)), Some(&p3)),
            named("display-p3", "pq", false)
        );
    }

    #[test]
    fn unknown_icc_profile_is_marked_assumed() {
        let srgb = named("bt.709", "srgb", true);
        let adobe = profile(ADOBE_RGB, &gamma(2.199));
        assert_eq!(color_of(None, Some(&adobe)), srgb);
        // Known primaries stay; only the curve is a guess.
        let p3_gamma = profile(P3, &gamma(2.2));
        assert_eq!(
            color_of(None, Some(&p3_gamma)),
            named("display-p3", "srgb", true)
        );
        // Tables and a cicp tag override the matrix, so the matrix proves nothing.
        for name in [b"A2B0", b"A2B1", b"D2B0", b"cicp"] {
            let mut tags = matrix_tags(P3, &srgb_para());
            tags.push((name, vec![0; 16]));
            assert_eq!(color_of(None, Some(&with_tags(&tags))), srgb);
        }
        // One channel with another curve.
        let mut tags = matrix_tags(SRGB, &srgb_para());
        tags[5].1 = gamma(1.0);
        assert_eq!(color_of(None, Some(&with_tags(&tags))), srgb);
        // No color in the file at all.
        assert_eq!(color_of(None, None), srgb);
        assert_eq!(color_of(Some((2, 2)), None), srgb);
    }

    #[test]
    fn damaged_icc_profile_is_unknown_and_does_not_panic() {
        let srgb = named("bt.709", "srgb", true);
        for good in [profile(P3, &srgb_para()), profile(P3, &srgb_table())] {
            for n in 0..good.len() {
                assert_eq!(color_of(None, Some(&good[..n])), srgb, "cut at {n}");
            }
            // Each 32-bit field of the header, the tag table and the first data at its extremes.
            for at in (0..good.len().min(400) - 3).step_by(4) {
                for v in [0u32, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fff0, u32::MAX] {
                    let mut bad = good.clone();
                    bad[at..at + 4].copy_from_slice(&v.to_be_bytes());
                    let _ = color_of(None, Some(&bad));
                }
            }
        }
        // A tag count, an offset, a length and a curve count past the end.
        let good = profile(P3, &srgb_table());
        let curve = u32::from_be_bytes(good[172..176].try_into().unwrap()) as usize;
        for at in [136, 140, curve + 8] {
            let mut bad = good.clone();
            bad[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(color_of(None, Some(&bad)).assumed, "field at {at}");
        }
    }

    #[cfg(anyplay_libheif)]
    fn media(name: &str) -> Vec<u8> {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-media")
            .join(name);
        std::fs::read(&p).unwrap_or_else(|e| {
            panic!("{name}: {e}: run `cargo xtask gen-media --set photos`");
        })
    }

    /// `avif` (one item, an nclx box with no values) with `icc` in place of its nclx box.
    #[cfg(anyplay_libheif)]
    fn with_icc(mut avif: Vec<u8>, icc: &[u8]) -> Vec<u8> {
        const NCLX_BOX: usize = 19;
        let find = |d: &[u8], name: &[u8]| d.windows(name.len()).position(|w| w == name).unwrap();
        let colr = find(&avif, b"colrnclx") - 4;
        let mut boxed = ((12 + icc.len()) as u32).to_be_bytes().to_vec();
        boxed.extend(b"colrprof");
        boxed.extend(icc);
        let grown = (boxed.len() - NCLX_BOX) as u32;
        // The sizes of the boxes around it, and the file offset of the picture in iloc.
        let sizes = [b"meta", b"iprp", b"ipco"].map(|n| find(&avif, n) - 4);
        let offset = find(&avif, b"iloc") + 18;
        for at in sizes.into_iter().chain([offset]) {
            let v = be32(&avif, at).unwrap() + grown;
            avif[at..at + 4].copy_from_slice(&v.to_be_bytes());
        }
        avif.splice(colr..colr + NCLX_BOX, boxed);
        avif
    }

    #[cfg(anyplay_libheif)]
    #[test]
    #[ignore = "long"]
    fn avif_with_only_an_icc_profile_opens_with_its_color() {
        let dir = std::env::temp_dir().join(format!("anyplay-icc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let avif = media("photo.avif");
        for (name, bytes, want) in [
            (
                "p3.avif",
                with_icc(avif.clone(), &profile(P3, &srgb_para())),
                named("display-p3", "srgb", false),
            ),
            (
                "adobe.avif",
                with_icc(avif.clone(), &profile(ADOBE_RGB, &gamma(2.199))),
                named("bt.709", "srgb", true),
            ),
            ("no-color.avif", avif, named("bt.709", "srgb", true)),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(crate::header(&path).expect(name).color, want, "{name}");
            let p = crate::develop(&path).expect(name);
            assert_eq!((p.width, p.color), (320, want), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nclx_codes_give_the_color_of_the_photo() {
        // Codes of ITU-T H.273. A phone photo is P3 with the sRGB curve, an HDR one BT.2020 PQ.
        for (codes, primaries, transfer, text) in [
            ((1, 13), "bt.709", "srgb", "SRGB FULL SDR"),
            ((12, 13), "display-p3", "srgb", "P3 FULL SDR"),
            ((9, 16), "bt.2020", "pq", "BT.2020 FULL PQ"),
            ((9, 18), "bt.2020", "hlg", "BT.2020 FULL HLG"),
        ] {
            let c = color_of(Some(codes), None);
            assert_eq!(
                (c.primaries, c.transfer),
                (primaries, transfer),
                "{codes:?}"
            );
            assert_eq!(c.text(), text);
            assert_eq!(c.is_hdr(), codes.1 != 13, "{codes:?}");
        }
    }
}
