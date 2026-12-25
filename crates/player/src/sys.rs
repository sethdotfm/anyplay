//! Hand-written libmpv FFI: only what AnyPlay calls (client.h, render.h, render_gl.h).
//! The spike proved this approach, and the Homebrew pkg-config file is broken, so no bindgen.
//! Without a libmpv at build time (`anyplay_mpv` cfg unset) the same names are stubs that are
//! never reached, because `mpv_create` returns null and `Core::create` fails first.
#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_int, c_void};

pub type mpv_handle = c_void;
pub type mpv_render_context = c_void;

pub const EV_NONE: c_int = 0;
pub const EV_SHUTDOWN: c_int = 1;
pub const EV_LOG_MESSAGE: c_int = 2;
pub const EV_START_FILE: c_int = 6;
pub const EV_END_FILE: c_int = 7;
pub const EV_FILE_LOADED: c_int = 8;
pub const EV_VIDEO_RECONFIG: c_int = 17;
pub const EV_AUDIO_RECONFIG: c_int = 18;
pub const EV_SEEK: c_int = 20;
pub const EV_PLAYBACK_RESTART: c_int = 21;
pub const EV_PROPERTY_CHANGE: c_int = 22;
pub const EV_QUEUE_OVERFLOW: c_int = 24;

pub const FORMAT_NONE: c_int = 0;
pub const FORMAT_STRING: c_int = 1;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;

pub const END_EOF: c_int = 0;
pub const END_STOP: c_int = 2;
pub const END_QUIT: c_int = 3;
pub const END_ERROR: c_int = 4;
pub const END_REDIRECT: c_int = 5;

pub const ERR_OPTION_NOT_FOUND: c_int = -5;
pub const ERR_LOADING_FAILED: c_int = -13;
pub const ERR_NOTHING_TO_PLAY: c_int = -16;
pub const ERR_UNKNOWN_FORMAT: c_int = -17;

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub struct mpv_render_param {
    pub ty: c_int,
    pub data: *mut c_void,
}

pub const RP_INVALID: c_int = 0;
pub const RP_API_TYPE: c_int = 1;
pub const RP_GL_INIT: c_int = 2;
pub const RP_GL_FBO: c_int = 3;
pub const RP_FLIP_Y: c_int = 4;
pub const RP_NEXT_FRAME_INFO: c_int = 11;
pub const RP_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub const RP_SKIP_RENDERING: c_int = 13;
pub const RP_SW_SIZE: c_int = 17;
pub const RP_SW_FORMAT: c_int = 18;
pub const RP_SW_STRIDE: c_int = 19;
pub const RP_SW_POINTER: c_int = 20;
pub const RENDER_UPDATE_FRAME: u64 = 1;
pub const FRAME_INFO_REDRAW: u64 = 2;
pub const FRAME_INFO_REPEAT: u64 = 4;

#[repr(C)]
#[derive(Default)]
pub struct mpv_render_frame_info {
    pub flags: u64,
    pub target_time: i64,
}

pub type GetProcAddress = extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;

#[repr(C)]
pub struct mpv_opengl_init_params {
    pub get_proc_address: GetProcAddress,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

#[cfg(anyplay_mpv)]
unsafe extern "C" {
    pub fn mpv_create() -> *mut mpv_handle;
    pub fn mpv_initialize(h: *mut mpv_handle) -> c_int;
    pub fn mpv_terminate_destroy(h: *mut mpv_handle);
    pub fn mpv_set_option_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char) -> c_int;
    pub fn mpv_command(h: *mut mpv_handle, args: *const *const c_char) -> c_int;
    pub fn mpv_command_async(h: *mut mpv_handle, reply: u64, args: *const *const c_char) -> c_int;
    pub fn mpv_get_property_string(h: *mut mpv_handle, n: *const c_char) -> *mut c_char;
    pub fn mpv_set_property_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char)
    -> c_int;
    pub fn mpv_get_property(
        h: *mut mpv_handle,
        n: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    pub fn mpv_observe_property(
        h: *mut mpv_handle,
        userdata: u64,
        n: *const c_char,
        format: c_int,
    ) -> c_int;
    pub fn mpv_request_log_messages(h: *mut mpv_handle, level: *const c_char) -> c_int;
    pub fn mpv_set_wakeup_callback(
        h: *mut mpv_handle,
        cb: Option<extern "C" fn(*mut c_void)>,
        d: *mut c_void,
    );
    pub fn mpv_free(p: *mut c_void);
    pub fn mpv_wait_event(h: *mut mpv_handle, timeout: f64) -> *mut mpv_event;
    pub fn mpv_error_string(e: c_int) -> *const c_char;
    pub fn mpv_render_context_create(
        out: *mut *mut mpv_render_context,
        h: *mut mpv_handle,
        params: *mut mpv_render_param,
    ) -> c_int;
    pub fn mpv_render_context_set_update_callback(
        r: *mut mpv_render_context,
        cb: Option<extern "C" fn(*mut c_void)>,
        d: *mut c_void,
    );
    pub fn mpv_render_context_update(r: *mut mpv_render_context) -> u64;
    pub fn mpv_render_context_render(
        r: *mut mpv_render_context,
        params: *mut mpv_render_param,
    ) -> c_int;
    pub fn mpv_render_context_free(r: *mut mpv_render_context);
    pub fn mpv_render_context_get_info(r: *mut mpv_render_context, p: mpv_render_param) -> c_int;
    pub fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
}

pub const LC_NUMERIC: c_int = if cfg!(target_os = "linux") { 1 } else { 4 };

/// Stubs for a build without libmpv. `mpv_create` returns null, so nothing else runs.
#[cfg(not(anyplay_mpv))]
mod stub {
    use super::*;
    use std::ptr::null_mut;

    macro_rules! stub {
        ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $val:expr;)*) => {
            $(pub unsafe fn $name($(_: $ty),*) $(-> $ret)? { $val })*
        };
    }

    stub! {
        mpv_create() -> *mut mpv_handle = null_mut();
        mpv_initialize(h: *mut mpv_handle) -> c_int = -19;
        mpv_terminate_destroy(h: *mut mpv_handle) = ();
        mpv_set_option_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char) -> c_int = -19;
        mpv_command(h: *mut mpv_handle, a: *const *const c_char) -> c_int = -19;
        mpv_command_async(h: *mut mpv_handle, r: u64, a: *const *const c_char) -> c_int = -19;
        mpv_get_property_string(h: *mut mpv_handle, n: *const c_char) -> *mut c_char = null_mut();
        mpv_set_property_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char) -> c_int = -19;
        mpv_get_property(h: *mut mpv_handle, n: *const c_char, f: c_int, d: *mut c_void) -> c_int = -19;
        mpv_observe_property(h: *mut mpv_handle, u: u64, n: *const c_char, f: c_int) -> c_int = -19;
        mpv_request_log_messages(h: *mut mpv_handle, l: *const c_char) -> c_int = -19;
        mpv_set_wakeup_callback(h: *mut mpv_handle, cb: Option<extern "C" fn(*mut c_void)>, d: *mut c_void) = ();
        mpv_free(p: *mut c_void) = ();
        mpv_wait_event(h: *mut mpv_handle, t: f64) -> *mut mpv_event = null_mut();
        mpv_error_string(e: c_int) -> *const c_char = c"libmpv is not linked".as_ptr();
        mpv_render_context_create(o: *mut *mut mpv_render_context, h: *mut mpv_handle, p: *mut mpv_render_param) -> c_int = -19;
        mpv_render_context_set_update_callback(r: *mut mpv_render_context, cb: Option<extern "C" fn(*mut c_void)>, d: *mut c_void) = ();
        mpv_render_context_update(r: *mut mpv_render_context) -> u64 = 0;
        mpv_render_context_render(r: *mut mpv_render_context, p: *mut mpv_render_param) -> c_int = -19;
        mpv_render_context_free(r: *mut mpv_render_context) = ();
        mpv_render_context_get_info(r: *mut mpv_render_context, p: mpv_render_param) -> c_int = -19;
        setlocale(c: c_int, l: *const c_char) -> *const c_char = std::ptr::null();
    }
}

#[cfg(not(anyplay_mpv))]
pub use stub::*;

/// True when this build links libmpv.
pub const LINKED: bool = cfg!(anyplay_mpv);
