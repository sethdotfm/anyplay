//! Camera RAW through LibRaw (LGPL-2.1, linked dynamically) and `shim/libraw_shim.c`.

#[cfg(anyplay_libraw)]
use crate::PictureColor;
use crate::{PhotoError, PhotoFacts, PhotoKind, Picture};
use std::path::Path;

pub const AVAILABLE: bool = cfg!(anyplay_libraw);

#[cfg(anyplay_libraw)]
mod ffi {
    use std::ffi::{c_char, c_int, c_void};

    #[repr(C)]
    pub struct Facts {
        pub make: [c_char; 64],
        pub model: [c_char; 64],
        pub lens: [c_char; 128],
        pub iso: f32,
        pub shutter: f32,
        pub aperture: f32,
        pub focal: f32,
        pub time: [c_char; 20],
        pub width: c_int,
        pub height: c_int,
        pub out_width: c_int,
        pub out_height: c_int,
        pub maximum: u32,
    }

    unsafe extern "C" {
        pub fn ap_raw_header(
            path: *const c_char,
            buf: *const c_void,
            len: usize,
            out: *mut Facts,
            err: *mut c_char,
            errlen: usize,
        ) -> c_int;
        pub fn ap_raw_develop(
            path: *const c_char,
            buf: *const c_void,
            len: usize,
            rgb: *mut *mut u16,
            w: *mut c_int,
            h: *mut c_int,
            err: *mut c_char,
            errlen: usize,
        ) -> c_int;
        pub fn ap_raw_free(p: *mut c_void);
    }
}

/// The file for LibRaw: a path on Unix; on Windows the bytes, because the LibRaw build there
/// has no wide-character open and a path can hold any Unicode.
#[cfg(anyplay_libraw)]
struct Input {
    path: Option<std::ffi::CString>,
    bytes: Option<Vec<u8>>,
}

#[cfg(anyplay_libraw)]
impl Input {
    fn new(path: &Path) -> Result<Input, PhotoError> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let c = std::ffi::CString::new(path.as_os_str().as_bytes())
                .map_err(|_| PhotoError::Unreadable("path has a NUL byte".into()))?;
            Ok(Input {
                path: Some(c),
                bytes: None,
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Input {
                path: None,
                bytes: Some(std::fs::read(path)?),
            })
        }
    }

    fn args(&self) -> (*const std::ffi::c_char, *const std::ffi::c_void, usize) {
        match (&self.path, &self.bytes) {
            (_, Some(b)) => (std::ptr::null(), b.as_ptr().cast(), b.len()),
            (Some(p), None) => (p.as_ptr(), std::ptr::null(), 0),
            (None, None) => (std::ptr::null(), std::ptr::null(), 0),
        }
    }
}

#[cfg(anyplay_libraw)]
fn text(b: &[std::ffi::c_char]) -> Option<String> {
    let bytes: Vec<u8> = b
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    let s = String::from_utf8_lossy(&bytes).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

#[cfg(anyplay_libraw)]
fn err_text(b: &[std::ffi::c_char]) -> PhotoError {
    PhotoError::Unreadable(text(b).unwrap_or_else(|| "LibRaw failed".into()))
}

#[cfg(anyplay_libraw)]
pub fn header(path: &Path, kind: PhotoKind) -> Result<PhotoFacts, PhotoError> {
    let input = Input::new(path)?;
    let (p, b, n) = input.args();
    let mut f: ffi::Facts = unsafe { std::mem::zeroed() };
    let mut err = [0 as std::ffi::c_char; 256];
    // SAFETY: the shim writes only into `f` and `err`, within their sizes.
    let r = unsafe { ffi::ap_raw_header(p, b, n, &mut f, err.as_mut_ptr(), err.len()) };
    if r != 0 {
        return Err(err_text(&err));
    }
    let pos = |v: f32| (v.is_finite() && v > 0.0).then_some(v as f64);
    let size = |w: i32, h: i32| (w > 0 && h > 0).then_some((w as u32, h as u32));
    Ok(PhotoFacts {
        kind,
        make: text(&f.make),
        model: text(&f.model),
        lens: text(&f.lens),
        iso: pos(f.iso).map(|v| v.round() as u32),
        shutter_s: pos(f.shutter),
        aperture: pos(f.aperture),
        focal_mm: pos(f.focal),
        capture_time: text(&f.time),
        raw_size: size(f.width, f.height),
        bit_depth: crate::bits_for(f.maximum),
        size: size(f.out_width, f.out_height).unwrap_or((0, 0)),
        color: PictureColor::SRGB,
    })
}

#[cfg(anyplay_libraw)]
pub fn develop(path: &Path) -> Result<Picture, PhotoError> {
    let input = Input::new(path)?;
    let (p, b, n) = input.args();
    let mut rgb: *mut u16 = std::ptr::null_mut();
    let (mut w, mut h) = (0, 0);
    let mut err = [0 as std::ffi::c_char; 256];
    // SAFETY: on success the shim gives a malloc'd buffer of w * h * 3 values, freed below.
    let r = unsafe {
        ffi::ap_raw_develop(
            p,
            b,
            n,
            &mut rgb,
            &mut w,
            &mut h,
            err.as_mut_ptr(),
            err.len(),
        )
    };
    if r != 0 || rgb.is_null() {
        return Err(err_text(&err));
    }
    let len = w as usize * h as usize * 3;
    let data = unsafe { std::slice::from_raw_parts(rgb, len) }.to_vec();
    unsafe { ffi::ap_raw_free(rgb.cast()) };
    Ok(Picture {
        width: w as u32,
        height: h as u32,
        rgb: data,
        color: PictureColor::SRGB,
    })
}

#[cfg(not(anyplay_libraw))]
pub fn header(_: &Path, kind: PhotoKind) -> Result<PhotoFacts, PhotoError> {
    Err(PhotoError::NotAvailable(kind))
}

#[cfg(not(anyplay_libraw))]
pub fn develop(path: &Path) -> Result<Picture, PhotoError> {
    let k = crate::kind(path)?.ok_or(PhotoError::NotAPhoto)?;
    Err(PhotoError::NotAvailable(k))
}
