//! HEIC, HEIF and AVIF through libheif (LGPL-3.0, linked dynamically). Its HEVC decoder is the
//! FFmpeg plugin and its AV1 decoder dav1d; the camera facts come from the EXIF item.

use crate::{PhotoError, PhotoFacts, PhotoKind, Picture, PictureColor};
use std::path::Path;

pub const AVAILABLE: bool = cfg!(anyplay_libheif);

/// mpv names (`vf=format`) for the nclx codes of ITU-T H.273.
#[cfg_attr(not(anyplay_libheif), allow(dead_code))]
pub(crate) fn color_from_nclx(primaries: i32, transfer: i32) -> PictureColor {
    PictureColor {
        primaries: match primaries {
            9 => "bt.2020",
            12 => "display-p3",
            11 => "dci-p3",
            5 => "bt.601-625",
            6 | 7 => "bt.601-525",
            _ => "bt.709",
        },
        transfer: match transfer {
            16 => "pq",
            18 => "hlg",
            8 => "linear",
            1 | 6 | 14 | 15 => "bt.1886",
            _ => "srgb",
        },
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
            let mut p: *mut heif_color_profile_nclx = std::ptr::null_mut();
            let e = unsafe { heif_image_handle_get_nclx_color_profile(self.handle, &mut p) };
            if e.code != 0 || p.is_null() {
                // No nclx box: an ICC profile or nothing. sRGB is the HEIF default.
                return PictureColor::SRGB;
            }
            let c = unsafe { color_from_nclx((*p).color_primaries, (*p).transfer_characteristics) };
            unsafe { heif_nclx_color_profile_free(p) };
            c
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

    #[test]
    fn nclx_codes_give_the_color_of_the_photo() {
        // Codes of ITU-T H.273. A phone photo is P3 with the sRGB curve, an HDR one BT.2020 PQ.
        for (codes, primaries, transfer, text) in [
            ((1, 13), "bt.709", "srgb", "SRGB FULL SDR"),
            ((12, 13), "display-p3", "srgb", "P3 FULL SDR"),
            ((9, 16), "bt.2020", "pq", "BT.2020 FULL PQ"),
            ((9, 18), "bt.2020", "hlg", "BT.2020 FULL HLG"),
        ] {
            let c = color_from_nclx(codes.0, codes.1);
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
