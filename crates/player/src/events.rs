//! Events from a core, copied out of mpv's event buffer so callers own them.

use crate::sys;
use std::ffi::{CStr, c_char};

#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    /// The property has no value now (no file, or not known yet).
    Unavailable,
    Flag(bool),
    Int(i64),
    Double(f64),
    Str(String),
}

impl PropValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            PropValue::Double(d) => Some(*d),
            PropValue::Int(i) => Some(*i as f64),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            PropValue::Flag(b) => Some(*b),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Fatal,
    Error,
    Warn,
    Info,
    Verbose,
    Debug,
    Trace,
}

impl LogLevel {
    fn from_raw(n: i32) -> LogLevel {
        match n {
            ..=10 => LogLevel::Fatal,
            11..=20 => LogLevel::Error,
            21..=30 => LogLevel::Warn,
            31..=40 => LogLevel::Info,
            41..=50 => LogLevel::Verbose,
            51..=60 => LogLevel::Debug,
            _ => LogLevel::Trace,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub level: LogLevel,
    /// The mpv module, for example `ffmpeg/demuxer` or `cplayer`.
    pub prefix: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Playback reached the end. With `keep-open` this arrives only when the file is closed.
    Eof,
    Stop,
    Quit,
    Redirect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    StartFile,
    FileLoaded,
    VideoReconfig,
    AudioReconfig,
    Seek,
    /// A seek or a start finished and playback state is settled.
    PlaybackRestart,
    /// The file ended normally or was stopped.
    EndFile(EndReason),
    /// The file did not open. `reason` is mpv's error text, never empty.
    LoadFailed {
        code: i32,
        reason: String,
    },
    /// The file opened and then failed while playing.
    PlaybackFailed {
        code: i32,
        reason: String,
    },
    Property {
        name: String,
        value: PropValue,
    },
    Log(LogLine),
    /// mpv dropped events because nobody read them.
    QueueOverflow,
    Shutdown,
}

/// # Safety
/// `p` is null or a valid C string.
pub(crate) unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

pub(crate) fn error_text(code: i32) -> String {
    unsafe { cstr(sys::mpv_error_string(code)) }
}

/// Converts one raw event. `loaded` tells a load failure from a failure during playback.
/// Returns `None` for events that AnyPlay does not use.
///
/// # Safety
/// `ev` is the pointer from `mpv_wait_event` and has not been overwritten by a later call.
pub(crate) unsafe fn convert(ev: &sys::mpv_event, loaded: bool) -> Option<Event> {
    Some(match ev.event_id {
        sys::EV_START_FILE => Event::StartFile,
        sys::EV_FILE_LOADED => Event::FileLoaded,
        sys::EV_VIDEO_RECONFIG => Event::VideoReconfig,
        sys::EV_AUDIO_RECONFIG => Event::AudioReconfig,
        sys::EV_SEEK => Event::Seek,
        sys::EV_PLAYBACK_RESTART => Event::PlaybackRestart,
        sys::EV_SHUTDOWN => Event::Shutdown,
        sys::EV_QUEUE_OVERFLOW => Event::QueueOverflow,
        sys::EV_END_FILE => {
            let e = unsafe { &*(ev.data as *const sys::mpv_event_end_file) };
            match e.reason {
                sys::END_ERROR => {
                    let mut reason = error_text(e.error);
                    if reason.is_empty() {
                        reason = format!("error {}", e.error);
                    }
                    if loaded {
                        Event::PlaybackFailed {
                            code: e.error,
                            reason,
                        }
                    } else {
                        Event::LoadFailed {
                            code: e.error,
                            reason,
                        }
                    }
                }
                sys::END_EOF => Event::EndFile(EndReason::Eof),
                sys::END_STOP => Event::EndFile(EndReason::Stop),
                sys::END_REDIRECT => Event::EndFile(EndReason::Redirect),
                _ => Event::EndFile(EndReason::Quit),
            }
        }
        sys::EV_PROPERTY_CHANGE => {
            let p = unsafe { &*(ev.data as *const sys::mpv_event_property) };
            let value = if p.data.is_null() {
                PropValue::Unavailable
            } else {
                match p.format {
                    sys::FORMAT_FLAG => PropValue::Flag(unsafe { *(p.data as *const i32) } != 0),
                    sys::FORMAT_INT64 => PropValue::Int(unsafe { *(p.data as *const i64) }),
                    sys::FORMAT_DOUBLE => PropValue::Double(unsafe { *(p.data as *const f64) }),
                    sys::FORMAT_STRING => {
                        PropValue::Str(unsafe { cstr(*(p.data as *const *const c_char)) })
                    }
                    _ => PropValue::Unavailable,
                }
            };
            Event::Property {
                name: unsafe { cstr(p.name) },
                value,
            }
        }
        sys::EV_LOG_MESSAGE => {
            let m = unsafe { &*(ev.data as *const sys::mpv_event_log_message) };
            Event::Log(LogLine {
                level: LogLevel::from_raw(m.log_level),
                prefix: unsafe { cstr(m.prefix) },
                text: unsafe { cstr(m.text) }.trim_end().to_string(),
            })
        }
        _ => return None,
    })
}
