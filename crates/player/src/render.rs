//! mpv's render context: OpenGL for the window, software for headless checks.
//!
//! The shape is the one the spike proved. The GL thread owns the context. mpv draws into an
//! FBO that the caller gives; `render.h` forbids client API calls from the update callback, so
//! the callback only runs the caller's waker. A render context frees itself before it releases
//! the core handle, so the core cannot be destroyed under it (ADR 0009).

use crate::core::{Core, Error, Handle, check};
use crate::sys;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::Arc;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Looks up a GL function by name. Called while the context is created.
pub type GlLoader = Box<dyn Fn(&CStr) -> *const c_void + Send>;

/// Pixel layouts for the software path. Each has 4 bytes per pixel, the last one unused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwFormat {
    /// Bytes in memory: R, G, B, unused.
    Rgb0,
    /// Bytes in memory: B, G, R, unused.
    Bgr0,
}

impl SwFormat {
    fn name(self) -> &'static CStr {
        match self {
            SwFormat::Rgb0 => c"rgb0",
            SwFormat::Bgr0 => c"bgr0",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Gl,
    Sw,
}

pub struct RenderContext {
    // Dropped after `Drop::drop` has freed the context: this keeps the core alive until then.
    _core: Arc<Handle>,
    raw: *mut sys::mpv_render_context,
    kind: Kind,
    /// Passed to mpv as the update callback's data. Freed after the callback is removed.
    waker: *mut Waker,
    loader: *mut GlLoader,
}

// Created and used on one thread at a time (the GL thread for `Gl`). Not `Sync`.
unsafe impl Send for RenderContext {}

extern "C" fn update_trampoline(data: *mut c_void) {
    // An mpv thread calls this. No mpv calls and no locks: only the caller's waker runs.
    let w = unsafe { &*(data as *const Waker) };
    w();
}

extern "C" fn gl_proc_trampoline(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let loader = unsafe { &*(ctx as *const GlLoader) };
    loader(unsafe { CStr::from_ptr(name) }) as *mut c_void
}

impl RenderContext {
    /// Creates an OpenGL render context.
    ///
    /// # Safety
    /// The GL context must be current on this thread, and must stay valid until this value is
    /// dropped, on the same thread with the context current. The core needs `vo=libmpv`.
    pub unsafe fn new_gl(core: &Core, loader: GlLoader, waker: Waker) -> Result<Self, Error> {
        let loader = Box::into_raw(Box::new(loader));
        let mut init = sys::mpv_opengl_init_params {
            get_proc_address: gl_proc_trampoline,
            get_proc_address_ctx: loader as *mut c_void,
        };
        let mut params = [
            sys::mpv_render_param {
                ty: sys::RP_API_TYPE,
                data: c"opengl".as_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_GL_INIT,
                data: &mut init as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        match Self::create(core, Kind::Gl, &mut params, waker, loader) {
            Ok(r) => Ok(r),
            Err(e) => {
                drop(unsafe { Box::from_raw(loader) });
                Err(e)
            }
        }
    }

    /// Creates a software render context. It needs no window or GL context, so tests use it.
    pub fn new_sw(core: &Core, waker: Waker) -> Result<Self, Error> {
        let mut params = [
            sys::mpv_render_param {
                ty: sys::RP_API_TYPE,
                data: c"sw".as_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        Self::create(core, Kind::Sw, &mut params, waker, std::ptr::null_mut())
    }

    fn create(
        core: &Core,
        kind: Kind,
        params: &mut [sys::mpv_render_param],
        waker: Waker,
        loader: *mut GlLoader,
    ) -> Result<Self, Error> {
        let mut raw: *mut sys::mpv_render_context = std::ptr::null_mut();
        check(
            unsafe { sys::mpv_render_context_create(&mut raw, core.raw(), params.as_mut_ptr()) },
            || "render context".into(),
        )?;
        let waker = Box::into_raw(Box::new(waker));
        unsafe {
            sys::mpv_render_context_set_update_callback(
                raw,
                Some(update_trampoline),
                waker as *mut c_void,
            )
        };
        Ok(RenderContext {
            _core: Arc::clone(&core.handle),
            raw,
            kind,
            waker,
            loader,
        })
    }

    /// Takes mpv's state change. True when a new frame is ready to draw. Call it before each
    /// render, from the render thread.
    pub fn update(&self) -> bool {
        unsafe { sys::mpv_render_context_update(self.raw) & sys::RENDER_UPDATE_FRAME != 0 }
    }

    /// Draws the current frame into `fbo` (0 for the window's framebuffer). The image is
    /// flipped so that it is upright in a GL texture.
    pub fn render_gl(&self, fbo: i32, width: i32, height: i32) -> Result<(), Error> {
        debug_assert_eq!(self.kind, Kind::Gl);
        let mut f = sys::mpv_opengl_fbo {
            fbo,
            w: width,
            h: height,
            internal_format: 0,
        };
        let mut flip: c_int = 1;
        let mut params = [
            sys::mpv_render_param {
                ty: sys::RP_GL_FBO,
                data: &mut f as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_FLIP_Y,
                data: &mut flip as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        check(
            unsafe { sys::mpv_render_context_render(self.raw, params.as_mut_ptr()) },
            || "render".into(),
        )
    }

    /// Draws the current frame into `buf`, `stride` bytes per row. The picture is scaled to
    /// `width` by `height`.
    pub fn render_sw(
        &self,
        buf: &mut [u8],
        width: usize,
        height: usize,
        stride: usize,
        format: SwFormat,
    ) -> Result<(), Error> {
        debug_assert_eq!(self.kind, Kind::Sw);
        assert!(stride >= width * 4 && stride.is_multiple_of(4) && buf.len() >= stride * height);
        let mut size: [c_int; 2] = [width as c_int, height as c_int];
        let mut stride_v: usize = stride;
        let mut params = [
            sys::mpv_render_param {
                ty: sys::RP_SW_SIZE,
                data: size.as_mut_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_SW_FORMAT,
                data: format.name().as_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_SW_STRIDE,
                data: &mut stride_v as *mut usize as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_SW_POINTER,
                data: buf.as_mut_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        check(
            unsafe { sys::mpv_render_context_render(self.raw, params.as_mut_ptr()) },
            || "render".into(),
        )
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe {
            sys::mpv_render_context_set_update_callback(self.raw, None, std::ptr::null_mut());
            sys::mpv_render_context_free(self.raw);
            drop(Box::from_raw(self.waker));
            if !self.loader.is_null() {
                drop(Box::from_raw(self.loader));
            }
        }
    }
}

impl std::fmt::Debug for RenderContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderContext")
            .field("kind", &self.kind)
            .finish()
    }
}
