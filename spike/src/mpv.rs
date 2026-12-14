//! Thin hand-written FFI to libmpv client.h / render.h / render_gl.h.
use std::ffi::{c_char, c_int, c_void, CStr, CString};

#[repr(C)]
pub struct Event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}
pub const EV_SHUTDOWN: c_int = 1;
pub const EV_END_FILE: c_int = 7;
pub const EV_FILE_LOADED: c_int = 8;

#[repr(C)]
pub struct RenderParam {
    pub ty: c_int,
    pub data: *mut c_void,
}
pub const P_API_TYPE: c_int = 1;
pub const P_GL_INIT: c_int = 2;
pub const P_GL_FBO: c_int = 3;
pub const P_FLIP_Y: c_int = 4;
#[repr(C)]
pub struct GlInit {
    pub get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    pub ctx: *mut c_void,
}
#[repr(C)]
pub struct GlFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(h: *mut c_void) -> c_int;
    fn mpv_terminate_destroy(h: *mut c_void);
    fn mpv_set_option_string(h: *mut c_void, n: *const c_char, v: *const c_char) -> c_int;
    fn mpv_command_string(h: *mut c_void, c: *const c_char) -> c_int;
    fn mpv_get_property_string(h: *mut c_void, n: *const c_char) -> *mut c_char;
    fn mpv_free(p: *mut c_void);
    fn mpv_wait_event(h: *mut c_void, t: f64) -> *mut Event;
    fn mpv_error_string(e: c_int) -> *const c_char;
    fn mpv_render_context_create(r: *mut *mut c_void, h: *mut c_void, p: *mut RenderParam) -> c_int;
    fn mpv_render_context_set_update_callback(
        r: *mut c_void,
        cb: Option<extern "C" fn(*mut c_void)>,
        ud: *mut c_void,
    );
    fn mpv_render_context_update(r: *mut c_void) -> u64;
    fn mpv_render_context_render(r: *mut c_void, p: *mut RenderParam) -> c_int;
    fn mpv_render_context_free(r: *mut c_void);
    fn setlocale(cat: c_int, loc: *const c_char) -> *const c_char;
}

fn err(code: c_int) -> String {
    unsafe { CStr::from_ptr(mpv_error_string(code)).to_string_lossy().into_owned() }
}

pub struct Mpv {
    h: *mut c_void,
    render: *mut c_void,
}
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

impl Mpv {
    /// mpv requires LC_NUMERIC=C before mpv_create. LC_NUMERIC is 4 on macOS.
    pub fn create() -> Result<Mpv, String> {
        unsafe {
            setlocale(4, c"C".as_ptr());
            let h = mpv_create();
            if h.is_null() {
                return Err("mpv_create failed".into());
            }
            Ok(Mpv { h, render: std::ptr::null_mut() })
        }
    }
    pub fn option(&self, k: &str, v: &str) -> Result<(), String> {
        let (k2, v2) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        let r = unsafe { mpv_set_option_string(self.h, k2.as_ptr(), v2.as_ptr()) };
        if r < 0 { Err(format!("option {k}={v}: {}", err(r))) } else { Ok(()) }
    }
    pub fn init(&self) -> Result<(), String> {
        let r = unsafe { mpv_initialize(self.h) };
        if r < 0 { Err(err(r)) } else { Ok(()) }
    }
    pub fn command(&self, c: &str) -> Result<(), String> {
        let c2 = CString::new(c).unwrap();
        let r = unsafe { mpv_command_string(self.h, c2.as_ptr()) };
        if r < 0 { Err(format!("command {c}: {}", err(r))) } else { Ok(()) }
    }
    pub fn prop(&self, n: &str) -> Option<String> {
        let n2 = CString::new(n).unwrap();
        unsafe {
            let p = mpv_get_property_string(self.h, n2.as_ptr());
            if p.is_null() { return None; }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            mpv_free(p as *mut c_void);
            Some(s)
        }
    }
    pub fn wait_event(&self, t: f64) -> c_int {
        unsafe { (*mpv_wait_event(self.h, t)).event_id }
    }
    /// Needs the GL context current.
    pub fn create_render_ctx(
        &mut self,
        gpa: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
        gpa_ctx: *mut c_void,
        on_update: extern "C" fn(*mut c_void),
        ud: *mut c_void,
    ) -> Result<(), String> {
        unsafe {
            let mut init = GlInit { get_proc_address: gpa, ctx: gpa_ctx };
            let mut ps = [
                RenderParam { ty: P_API_TYPE, data: c"opengl".as_ptr() as *mut c_void },
                RenderParam { ty: P_GL_INIT, data: &mut init as *mut _ as *mut c_void },
                RenderParam { ty: 0, data: std::ptr::null_mut() },
            ];
            let r = mpv_render_context_create(&mut self.render, self.h, ps.as_mut_ptr());
            if r < 0 { return Err(err(r)); }
            mpv_render_context_set_update_callback(self.render, Some(on_update), ud);
        }
        Ok(())
    }
    pub fn render(&self, fbo: i32, w: i32, h: i32) {
        unsafe {
            mpv_render_context_update(self.render);
            let mut f = GlFbo { fbo, w, h, internal_format: 0 };
            let mut flip: c_int = 1;
            let mut ps = [
                RenderParam { ty: P_GL_FBO, data: &mut f as *mut _ as *mut c_void },
                RenderParam { ty: P_FLIP_Y, data: &mut flip as *mut _ as *mut c_void },
                RenderParam { ty: 0, data: std::ptr::null_mut() },
            ];
            mpv_render_context_render(self.render, ps.as_mut_ptr());
        }
    }
    /// Frees the render context first (GL context must be current), then destroys the handle.
    pub fn shutdown(&mut self) {
        unsafe {
            if !self.render.is_null() {
                mpv_render_context_set_update_callback(self.render, None, std::ptr::null_mut());
                mpv_render_context_free(self.render);
                self.render = std::ptr::null_mut();
            }
            if !self.h.is_null() {
                mpv_terminate_destroy(self.h);
                self.h = std::ptr::null_mut();
            }
        }
    }
}
