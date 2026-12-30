//! The mpv core: create, load, properties, events, destroy.
//!
//! Release order is fixed (ADR 0009): a render context is freed first, then the core. `Handle`
//! is shared by `Core` and every `RenderContext`, so the last owner destroys mpv, and a render
//! context always frees itself before it lets go of the handle.

use crate::events::{self, Event, LogLine, PropValue};
use crate::options::Options;
use crate::sys;
use std::collections::{HashMap, VecDeque};
use std::ffi::{CString, c_char, c_int, c_void};
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// This build has no libmpv (see `build.rs`).
    Unavailable,
    Mpv {
        what: String,
        code: i32,
        message: String,
    },
    /// A string with a NUL byte or invalid Unicode.
    BadString(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable => f.write_str("libmpv is not available in this build"),
            Error::Mpv {
                what,
                code,
                message,
            } => write!(f, "{what}: {message} ({code})"),
            Error::BadString(s) => write!(f, "string cannot be passed to mpv: {s:?}"),
        }
    }
}

impl std::error::Error for Error {}

pub(crate) fn check(code: i32, what: impl FnOnce() -> String) -> Result<(), Error> {
    if code >= 0 {
        Ok(())
    } else {
        Err(Error::Mpv {
            what: what(),
            code,
            message: events::error_text(code),
        })
    }
}

pub(crate) fn cstring(s: &str) -> Result<CString, Error> {
    CString::new(s).map_err(|_| Error::BadString(s.to_string()))
}

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Options that only exist when mpv was built with the feature that they turn off.
const OPTIONAL: &[&str] = &["load-scripts", "ytdl", "osc", "load-stats-overlay"];

/// Log lines kept for error classification (live mode, decode faults).
const LOG_TAIL: usize = 64;

pub(crate) struct Handle {
    pub(crate) raw: *mut sys::mpv_handle,
    /// Boxed so that mpv holds a stable pointer. Freed after `mpv_terminate_destroy`.
    wake: Mutex<Option<*mut Waker>>,
}

// mpv's client API is thread-safe. The render API has its own rules (see `render.rs`).
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            sys::mpv_set_wakeup_callback(self.raw, None, std::ptr::null_mut());
            sys::mpv_terminate_destroy(self.raw);
            if let Some(w) = self.wake.lock().unwrap_or_else(|e| e.into_inner()).take() {
                drop(Box::from_raw(w));
            }
        }
    }
}

extern "C" fn wake_trampoline(data: *mut c_void) {
    // Called on an mpv thread: no mpv API calls and no locks here.
    let w = unsafe { &*(data as *const Waker) };
    w();
}

pub struct Core {
    pub(crate) handle: Arc<Handle>,
    loaded: AtomicBool,
    log_tail: Mutex<VecDeque<LogLine>>,
    /// Last value of each property from `watch`, kept up to date by `next_event`.
    watched: Box<Mutex<HashMap<String, PropValue>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Sub,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// mpv's id for the track, from 1 within its kind.
    pub id: u32,
    pub kind: TrackKind,
    pub codec: String,
    /// Audio: channels in the stream. 0 for other kinds.
    pub channels: u32,
    /// Audio: mpv's name for the layout (`stereo`, `5.1`), or text such as `unknown16`.
    pub layout: String,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub selected: bool,
    /// Video: a cover picture, not moving video.
    pub image: bool,
}

impl Core {
    /// Creates and initializes a core. It starts stopped (`pause=yes`) and loads nothing.
    pub fn create(options: &Options) -> Result<Core, Error> {
        if !sys::LINKED {
            return Err(Error::Unavailable);
        }
        // mpv needs the C numeric locale before `mpv_create`.
        unsafe { sys::setlocale(sys::LC_NUMERIC, c"C".as_ptr()) };
        let raw = unsafe { sys::mpv_create() };
        if raw.is_null() {
            return Err(Error::Unavailable);
        }
        let core = Core {
            handle: Arc::new(Handle {
                raw,
                wake: Mutex::new(None),
            }),
            loaded: AtomicBool::new(false),
            log_tail: Mutex::new(VecDeque::new()),
            watched: Box::default(),
        };
        // From here a failure drops `core`, which destroys the handle.
        for (k, v) in options.pairs() {
            let (ck, cv) = (cstring(&k)?, cstring(&v)?);
            let r = unsafe { sys::mpv_set_option_string(raw, ck.as_ptr(), cv.as_ptr()) };
            // A build without that feature (no Lua, no ytdl hook) has no such option, and the
            // feature is off already.
            if r == sys::ERR_OPTION_NOT_FOUND && OPTIONAL.contains(&k.as_str()) {
                continue;
            }
            check(r, || format!("option {k}={v}"))?;
        }
        check(unsafe { sys::mpv_initialize(raw) }, || "initialize".into())?;
        check(
            unsafe { sys::mpv_request_log_messages(raw, c"warn".as_ptr()) },
            || "log messages".into(),
        )?;
        Ok(core)
    }

    pub(crate) fn raw(&self) -> *mut sys::mpv_handle {
        self.handle.raw
    }

    /// Runs `args` as one mpv command. Arguments are passed as an array, so no quoting applies.
    pub fn command(&self, args: &[&str]) -> Result<(), Error> {
        self.send(args, |h, a| unsafe { sys::mpv_command(h, a) })
    }

    /// As `command`, but returns once mpv has queued it. Only a malformed command fails here; the
    /// outcome arrives as a reply event, which `next_event` drops.
    pub fn command_async(&self, args: &[&str]) -> Result<(), Error> {
        self.send(args, |h, a| unsafe { sys::mpv_command_async(h, 0, a) })
    }

    fn send(
        &self,
        args: &[&str],
        call: impl FnOnce(*mut sys::mpv_handle, *const *const c_char) -> c_int,
    ) -> Result<(), Error> {
        let owned: Vec<CString> = args.iter().map(|a| cstring(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        check(call(self.raw(), ptrs.as_ptr()), || {
            format!("command {}", args.first().copied().unwrap_or(""))
        })
    }

    /// Starts loading `path`. The result arrives as events (`FileLoaded` or `LoadFailed`).
    pub fn load(&self, path: &Path) -> Result<(), Error> {
        let s = path
            .to_str()
            .ok_or_else(|| Error::BadString(path.to_string_lossy().into_owned()))?;
        self.load_url(s)
    }

    pub fn load_url(&self, url: &str) -> Result<(), Error> {
        self.loaded.store(false, Ordering::Release);
        self.command(&["loadfile", url, "replace"])
    }

    /// Closes the file and keeps the core.
    pub fn unload(&self) -> Result<(), Error> {
        self.loaded.store(false, Ordering::Release);
        self.command(&["stop"])
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded.load(Ordering::Acquire)
    }

    pub fn property_string(&self, name: &str) -> Option<String> {
        let n = CString::new(name).ok()?;
        unsafe {
            let p = sys::mpv_get_property_string(self.raw(), n.as_ptr());
            if p.is_null() {
                return None;
            }
            let s = events::cstr(p);
            sys::mpv_free(p as *mut c_void);
            Some(s)
        }
    }

    pub fn property_f64(&self, name: &str) -> Option<f64> {
        let n = CString::new(name).ok()?;
        let mut v: f64 = 0.0;
        let r = unsafe {
            sys::mpv_get_property(
                self.raw(),
                n.as_ptr(),
                sys::FORMAT_DOUBLE,
                &mut v as *mut f64 as *mut c_void,
            )
        };
        (r >= 0).then_some(v)
    }

    pub fn property_i64(&self, name: &str) -> Option<i64> {
        let n = CString::new(name).ok()?;
        let mut v: i64 = 0;
        let r = unsafe {
            sys::mpv_get_property(
                self.raw(),
                n.as_ptr(),
                sys::FORMAT_INT64,
                &mut v as *mut i64 as *mut c_void,
            )
        };
        (r >= 0).then_some(v)
    }

    pub fn property_bool(&self, name: &str) -> Option<bool> {
        let n = CString::new(name).ok()?;
        let mut v: i32 = 0;
        let r = unsafe {
            sys::mpv_get_property(
                self.raw(),
                n.as_ptr(),
                sys::FORMAT_FLAG,
                &mut v as *mut i32 as *mut c_void,
            )
        };
        (r >= 0).then_some(v != 0)
    }

    pub fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
        let (n, v) = (cstring(name)?, cstring(value)?);
        check(
            unsafe { sys::mpv_set_property_string(self.raw(), n.as_ptr(), v.as_ptr()) },
            || format!("set {name}={value}"),
        )
    }

    /// Asks for `Property` events when `name` changes. `format` is one of the `sys::FORMAT_*`.
    pub fn observe(&self, name: &str, format: ObserveFormat) -> Result<(), Error> {
        let n = cstring(name)?;
        let f = match format {
            ObserveFormat::Flag => sys::FORMAT_FLAG,
            ObserveFormat::Int => sys::FORMAT_INT64,
            ObserveFormat::Double => sys::FORMAT_DOUBLE,
            ObserveFormat::Str => sys::FORMAT_STRING,
        };
        check(
            unsafe { sys::mpv_observe_property(self.raw(), 0, n.as_ptr(), f) },
            || format!("observe {name}"),
        )
    }

    /// Like `observe`, and `watched_*` then answer from the last event. A `property_*` read waits
    /// for the mpv core thread, which can be busy for 200 ms (an audio chain rebuild), so the UI
    /// thread reads watched values instead.
    pub fn watch(&self, name: &str, format: ObserveFormat) -> Result<(), Error> {
        self.observe(name, format)
    }

    fn watched(&self, name: &str) -> Option<PropValue> {
        let w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        w.get(name).cloned()
    }

    /// `None` until the first event for `name`, and while the property has no value.
    pub fn watched_f64(&self, name: &str) -> Option<f64> {
        self.watched(name)?.as_f64()
    }

    pub fn watched_bool(&self, name: &str) -> Option<bool> {
        self.watched(name)?.as_bool()
    }

    pub fn watched_i64(&self, name: &str) -> Option<i64> {
        match self.watched(name)? {
            PropValue::Int(i) => Some(i),
            _ => None,
        }
    }

    pub fn watched_string(&self, name: &str) -> Option<String> {
        match self.watched(name)? {
            PropValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The function runs on an mpv thread when events are waiting. It must not call mpv and
    /// must return fast. Pass `None` to remove it.
    pub fn set_waker(&self, waker: Option<Waker>) {
        let mut slot = self.handle.wake.lock().unwrap_or_else(|e| e.into_inner());
        let new = waker.map(|w| Box::into_raw(Box::new(w)));
        unsafe {
            match new {
                Some(p) => sys::mpv_set_wakeup_callback(
                    self.raw(),
                    Some(wake_trampoline),
                    p as *mut c_void,
                ),
                None => sys::mpv_set_wakeup_callback(self.raw(), None, std::ptr::null_mut()),
            }
        }
        // The old box is freed after the callback is replaced, so mpv cannot still hold it.
        if let Some(old) = std::mem::replace(&mut *slot, new) {
            unsafe { drop(Box::from_raw(old)) };
        }
    }

    /// The next event, or `None` after `timeout`. A zero timeout does not block. Call it from
    /// one thread at a time.
    pub fn next_event(&self, timeout: Duration) -> Option<Event> {
        loop {
            let ev = unsafe { &*sys::mpv_wait_event(self.raw(), timeout.as_secs_f64()) };
            if ev.event_id == sys::EV_NONE {
                return None;
            }
            if ev.event_id == sys::EV_FILE_LOADED {
                self.loaded.store(true, Ordering::Release);
            }
            let loaded = self.is_loaded();
            let Some(event) = (unsafe { events::convert(ev, loaded) }) else {
                // An unused event type: keep draining, so the wake-up is not lost.
                if timeout.is_zero() {
                    continue;
                }
                return None;
            };
            match &event {
                Event::LoadFailed { .. } | Event::PlaybackFailed { .. } | Event::EndFile(_) => {
                    self.loaded.store(false, Ordering::Release)
                }
                Event::Property { name, value } => {
                    let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
                    match value {
                        PropValue::Unavailable => w.remove(name),
                        v => w.insert(name.clone(), v.clone()),
                    };
                }
                Event::Log(line) => {
                    let mut t = self.log_tail.lock().unwrap_or_else(|e| e.into_inner());
                    if t.len() == LOG_TAIL {
                        t.pop_front();
                    }
                    t.push_back(line.clone());
                }
                _ => {}
            }
            return Some(event);
        }
    }

    /// Reads events until `f` returns `Some`, or `timeout` passes.
    pub fn wait_for<T>(
        &self,
        timeout: Duration,
        mut f: impl FnMut(&Event) -> Option<T>,
    ) -> Option<T> {
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if let Some(e) = self.next_event(left.min(Duration::from_millis(50)))
                && let Some(t) = f(&e)
            {
                return Some(t);
            }
            if Instant::now() >= end {
                return None;
            }
        }
    }

    /// Recent warnings and errors from mpv, oldest first.
    pub fn log_tail(&self) -> Vec<LogLine> {
        let t = self.log_tail.lock().unwrap_or_else(|e| e.into_inner());
        t.iter().cloned().collect()
    }

    /// The tracks of the loaded file, in mpv's order.
    pub fn tracks(&self) -> Vec<Track> {
        let n = self.property_i64("track-list/count").unwrap_or(0);
        (0..n)
            .filter_map(|i| {
                let get = |f: &str| self.property_string(&format!("track-list/{i}/{f}"));
                let kind = match get("type")?.as_str() {
                    "video" => TrackKind::Video,
                    "audio" => TrackKind::Audio,
                    "sub" => TrackKind::Sub,
                    _ => return None,
                };
                Some(Track {
                    id: get("id")?.parse().ok()?,
                    kind,
                    codec: get("codec").unwrap_or_default(),
                    channels: get("demux-channel-count")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0),
                    layout: get("demux-channels").unwrap_or_default(),
                    lang: get("lang"),
                    title: get("title"),
                    selected: get("selected").as_deref() == Some("yes"),
                    image: get("image").as_deref() == Some("yes"),
                })
            })
            .collect()
    }

    /// Destroys the core and returns how long that took. Fails, and gives the core back, while a
    /// render context is alive: free it on the GL thread first.
    pub fn destroy(self) -> Result<Duration, Core> {
        if Arc::strong_count(&self.handle) > 1 {
            return Err(self);
        }
        let t = Instant::now();
        drop(self);
        Ok(t.elapsed())
    }

    /// Destroys the core on its own thread and returns at once. For a core that may not
    /// answer, such as a camera open that waits for permission: a stuck destroy then costs a
    /// thread, not the window. The render context must be freed first.
    pub fn destroy_detached(self) -> std::thread::JoinHandle<()> {
        std::thread::Builder::new()
            .name("anyplay-mpv-destroy".into())
            .spawn(move || drop(self))
            .expect("spawn destroy thread")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserveFormat {
    Flag,
    Int,
    Double,
    Str,
}

impl fmt::Debug for Core {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Core")
            .field("loaded", &self.is_loaded())
            .finish()
    }
}
