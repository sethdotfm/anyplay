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
use std::sync::atomic::{AtomicBool, Ordering};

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

struct Notify {
    waker: Waker,
    /// mpv has handed over a frame since the last `update`. mpv drops its own flag when a frame
    /// is not drawn within 200 ms, but still draws that frame when asked.
    frame_due: AtomicBool,
}

pub struct RenderContext {
    // Dropped after `Drop::drop` has freed the context: this keeps the core alive until then.
    _core: Arc<Handle>,
    raw: *mut sys::mpv_render_context,
    kind: Kind,
    /// Passed to mpv as the update callback's data. Freed after the callback is removed.
    notify: *mut Notify,
    loader: *mut GlLoader,
    /// mpv waits in `render_gl` for the frame's display time. Off: the UI thread never waits.
    block_for_target_time: bool,
}

// Created and used on one thread at a time (the GL thread for `Gl`). Not `Sync`.
unsafe impl Send for RenderContext {}

extern "C" fn update_trampoline(data: *mut c_void) {
    // An mpv thread calls this. No mpv calls and no locks: only the caller's waker runs.
    let n = unsafe { &*(data as *const Notify) };
    n.frame_due.store(true, Ordering::Release);
    (n.waker)();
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
        let notify = Box::into_raw(Box::new(Notify {
            waker,
            frame_due: AtomicBool::new(false),
        }));
        unsafe {
            sys::mpv_render_context_set_update_callback(
                raw,
                Some(update_trampoline),
                notify as *mut c_void,
            )
        };
        // mpv also calls back once when the callback is set, with no frame.
        unsafe { &*notify }
            .frame_due
            .store(false, Ordering::Release);
        Ok(RenderContext {
            _core: Arc::clone(&core.handle),
            raw,
            kind,
            notify,
            loader,
            block_for_target_time: false,
        })
    }

    /// Lets mpv wait in `render_gl` for the frame's display time, as it does by default. Only to
    /// measure against the default of not waiting.
    pub fn set_block_for_target_time(&mut self, block: bool) {
        self.block_for_target_time = block;
    }

    // `mpv_render_context_report_swap` is left out on purpose. After one call mpv holds the next
    // frame until each later swap is reported, and egui has no hook right after its swap: a report
    // from the next paint halves the frame rate, and a paint path that never reports gets 5 fps.

    /// Takes mpv's state change. True when a new frame is ready to draw. Call it before each
    /// render, from the render thread.
    pub fn update(&self) -> bool {
        // Taken before mpv's flag, so a frame that arrives in between is drawn again, not lost.
        let due = unsafe { &*self.notify }
            .frame_due
            .swap(false, Ordering::AcqRel);
        let flag =
            unsafe { sys::mpv_render_context_update(self.raw) & sys::RENDER_UPDATE_FRAME != 0 };
        due || flag
    }

    /// The frame that the next render draws is the one already drawn (an OSD or state redraw).
    /// Call it before the render, from the render thread.
    pub fn next_is_redraw(&self) -> bool {
        let mut info = sys::mpv_render_frame_info::default();
        let param = sys::mpv_render_param {
            ty: sys::RP_NEXT_FRAME_INFO,
            data: (&raw mut info).cast(),
        };
        // SAFETY: the context is live and `info` outlives the call.
        let ok = unsafe { sys::mpv_render_context_get_info(self.raw, param) } >= 0;
        ok && info.flags & (sys::FRAME_INFO_REDRAW | sys::FRAME_INFO_REPEAT) != 0
    }

    /// Takes the new frame and draws nothing, so mpv goes on. The next render draws it.
    pub fn skip(&self) -> Result<(), Error> {
        let mut yes: c_int = 1;
        let mut params = [
            sys::mpv_render_param {
                ty: sys::RP_SKIP_RENDERING,
                data: (&raw mut yes).cast(),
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

    /// Draws the current frame into `fbo` (0 for the window's framebuffer). The image is
    /// flipped so that it is upright in a GL texture.
    pub fn render_gl(&self, fbo: i32, width: i32, height: i32) -> Result<(), Error> {
        debug_assert_eq!(self.kind, Kind::Gl);
        let mut args = GlRenderArgs::new(fbo, width, height, self.block_for_target_time);
        let mut params = args.params();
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

/// The values that `render_gl` points mpv at. They live here so the params cannot outlive them.
struct GlRenderArgs {
    fbo: sys::mpv_opengl_fbo,
    flip: c_int,
    block: c_int,
}

impl GlRenderArgs {
    fn new(fbo: i32, width: i32, height: i32, block: bool) -> Self {
        GlRenderArgs {
            fbo: sys::mpv_opengl_fbo {
                fbo,
                w: width,
                h: height,
                internal_format: 0,
            },
            flip: 1,
            block: c_int::from(block),
        }
    }

    fn params(&mut self) -> [sys::mpv_render_param; 4] {
        [
            sys::mpv_render_param {
                ty: sys::RP_GL_FBO,
                data: &mut self.fbo as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_FLIP_Y,
                data: &mut self.flip as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_BLOCK_FOR_TARGET_TIME,
                data: &mut self.block as *mut _ as *mut c_void,
            },
            sys::mpv_render_param {
                ty: sys::RP_INVALID,
                data: std::ptr::null_mut(),
            },
        ]
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe {
            sys::mpv_render_context_set_update_callback(self.raw, None, std::ptr::null_mut());
            sys::mpv_render_context_free(self.raw);
            drop(Box::from_raw(self.notify));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn int_param(params: &[sys::mpv_render_param], ty: c_int) -> Option<c_int> {
        params
            .iter()
            .find(|p| p.ty == ty)
            .map(|p| unsafe { *(p.data as *const c_int) })
    }

    #[test]
    fn render_does_not_block_for_target_time() {
        let mut args = GlRenderArgs::new(7, 1920, 1080, false);
        let params = args.params();
        assert_eq!(sys::RP_BLOCK_FOR_TARGET_TIME, 12, "render.h value");
        assert_eq!(int_param(&params, sys::RP_BLOCK_FOR_TARGET_TIME), Some(0));
        assert_eq!(int_param(&params, sys::RP_FLIP_Y), Some(1));
        assert_eq!(params.last().unwrap().ty, sys::RP_INVALID);
        let fbo = params.iter().find(|p| p.ty == sys::RP_GL_FBO).unwrap();
        let fbo = unsafe { &*(fbo.data as *const sys::mpv_opengl_fbo) };
        assert_eq!((fbo.fbo, fbo.w, fbo.h), (7, 1920, 1080));
        // The measurement seam puts mpv's own wait back.
        let mut args = GlRenderArgs::new(7, 1920, 1080, true);
        assert_eq!(
            int_param(&args.params(), sys::RP_BLOCK_FOR_TARGET_TIME),
            Some(1)
        );
    }
}
