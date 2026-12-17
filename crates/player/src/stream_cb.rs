//! mpv read-only stream callbacks (client API `stream_cb.h`): mpv reads a byte source that
//! AnyPlay holds, by a URL `anyplay-<kind>://<id>`. The sources sit in a registry, so mpv never
//! holds a pointer to them: `open_fn` looks the id up and gives mpv its own `Arc`, which
//! `close_fn` drops. A source removed from the registry stays alive until mpv closes it.
#![allow(non_camel_case_types)]

use crate::core::{Core, Error};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Bytes for mpv. `read` blocks until it has data, the end, or a cancel.
pub trait ByteSource: Send + Sync {
    /// 0 is the end of the stream.
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize>;
    /// mpv closes the stream: a blocked `read` must return soon.
    fn cancel(&self);
}

type Registry = Mutex<HashMap<u64, Arc<dyn ByteSource>>>;

fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// A source that mpv can open while this lives. Dropping it removes the id; an open read goes on
/// until mpv closes it.
pub struct Registration {
    id: u64,
    protocol: &'static str,
}

impl Registration {
    pub fn new(protocol: &'static str, source: Arc<dyn ByteSource>) -> Registration {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, source);
        Registration { id, protocol }
    }

    pub fn url(&self) -> String {
        format!("{}://{}", self.protocol, self.id)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let removed = registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
        if let Some(s) = removed {
            s.cancel();
        }
    }
}

fn lookup(uri: &str) -> Option<Arc<dyn ByteSource>> {
    let id: u64 = uri.split_once("://")?.1.parse().ok()?;
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .cloned()
}

#[repr(C)]
struct mpv_stream_cb_info {
    cookie: *mut c_void,
    read_fn: Option<extern "C" fn(*mut c_void, *mut c_char, u64) -> i64>,
    seek_fn: Option<extern "C" fn(*mut c_void, i64) -> i64>,
    size_fn: Option<extern "C" fn(*mut c_void) -> i64>,
    close_fn: Option<extern "C" fn(*mut c_void)>,
    cancel_fn: Option<extern "C" fn(*mut c_void)>,
}

type OpenFn = extern "C" fn(*mut c_void, *mut c_char, *mut mpv_stream_cb_info) -> c_int;

#[cfg(anyplay_mpv)]
unsafe extern "C" {
    fn mpv_stream_cb_add_ro(
        h: *mut c_void,
        protocol: *const c_char,
        user_data: *mut c_void,
        open_fn: OpenFn,
    ) -> c_int;
}

#[cfg(not(anyplay_mpv))]
unsafe fn mpv_stream_cb_add_ro(
    _: *mut c_void,
    _: *const c_char,
    _: *mut c_void,
    _: OpenFn,
) -> c_int {
    -1
}

/// `MPV_ERROR_LOADING_FAILED`.
const LOADING_FAILED: c_int = -13;

/// The cookie is a leaked `Box<Arc<dyn ByteSource>>`, freed by `close_fn`.
type Cookie = Arc<dyn ByteSource>;

extern "C" fn open_fn(_: *mut c_void, uri: *mut c_char, info: *mut mpv_stream_cb_info) -> c_int {
    // SAFETY: mpv passes a NUL-terminated URI and a writable info struct for this call.
    let uri = unsafe { std::ffi::CStr::from_ptr(uri) }.to_string_lossy();
    let Some(source) = lookup(&uri) else {
        return LOADING_FAILED;
    };
    let cookie: *mut Cookie = Box::into_raw(Box::new(source));
    unsafe {
        (*info).cookie = cookie.cast();
        (*info).read_fn = Some(read_fn);
        (*info).seek_fn = None;
        (*info).size_fn = None;
        (*info).close_fn = Some(close_fn);
        (*info).cancel_fn = Some(cancel_fn);
    }
    0
}

extern "C" fn read_fn(cookie: *mut c_void, buf: *mut c_char, n: u64) -> i64 {
    // SAFETY: the cookie lives until close_fn; mpv gives a buffer of n bytes.
    let source = unsafe { &*(cookie as *const Cookie) };
    let buf = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), n as usize) };
    match source.read(buf) {
        Ok(k) => k as i64,
        Err(_) => -1,
    }
}

extern "C" fn cancel_fn(cookie: *mut c_void) {
    // SAFETY: mpv calls cancel before close, while the cookie lives.
    unsafe { &*(cookie as *const Cookie) }.cancel();
}

extern "C" fn close_fn(cookie: *mut c_void) {
    // SAFETY: the pointer came from Box::into_raw in open_fn, and mpv closes once.
    drop(unsafe { Box::from_raw(cookie as *mut Cookie) });
}

/// Lets `core` open `<protocol>://<id>` URLs from the registry. Call before `load_url`.
pub fn install(core: &Core, protocol: &str) -> Result<(), Error> {
    let p = std::ffi::CString::new(protocol).map_err(|_| Error::BadString(protocol.into()))?;
    let r = unsafe {
        mpv_stream_cb_add_ro(core.raw().cast(), p.as_ptr(), std::ptr::null_mut(), open_fn)
    };
    if r < 0 {
        return Err(Error::Unavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct Fixed(Mutex<Vec<u8>>, AtomicBool);

    impl ByteSource for Fixed {
        fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
            let mut v = self.0.lock().unwrap();
            let n = buf.len().min(v.len());
            buf[..n].copy_from_slice(&v[..n]);
            v.drain(..n);
            Ok(n)
        }
        fn cancel(&self) {
            self.1.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn registry_serves_by_id_and_cancels_on_drop() {
        let src = Arc::new(Fixed(Mutex::new(b"abc".to_vec()), AtomicBool::new(false)));
        let reg = Registration::new("anyplay-test", src.clone());
        let url = reg.url();
        assert!(url.starts_with("anyplay-test://"));
        let found = lookup(&url).expect("registered");
        let mut buf = [0u8; 8];
        assert_eq!(found.read(&mut buf).unwrap(), 3);
        drop(reg);
        assert!(lookup(&url).is_none());
        assert!(src.1.load(Ordering::SeqCst), "drop cancels a blocked read");
        // The C callbacks round-trip through a cookie.
        let reg = Registration::new("anyplay-test", src.clone());
        let uri = std::ffi::CString::new(reg.url()).unwrap();
        let mut info = mpv_stream_cb_info {
            cookie: std::ptr::null_mut(),
            read_fn: None,
            seek_fn: None,
            size_fn: None,
            close_fn: None,
            cancel_fn: None,
        };
        assert_eq!(
            open_fn(std::ptr::null_mut(), uri.as_ptr() as *mut _, &mut info),
            0
        );
        src.0.lock().unwrap().extend_from_slice(b"xy");
        let mut b = [0 as c_char; 4];
        assert_eq!(read_fn(info.cookie, b.as_mut_ptr(), 4), 2);
        close_fn(info.cookie);
        let bad = c"anyplay-test://999999".as_ptr() as *mut c_char;
        assert_eq!(
            open_fn(std::ptr::null_mut(), bad, &mut info),
            LOADING_FAILED
        );
    }
}
