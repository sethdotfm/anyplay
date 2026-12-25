//! The app's player on an offscreen GL context, with the picture read back. No window opens.
#![allow(dead_code)]

use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, PlayerEvent};
use anyplay_app::video::Surface;
use anyplay_player::{AudioOut, Options};
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::ffi::{CStr, c_void};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const W: u32 = 160;
pub const H: u32 = 90;

#[cfg(target_os = "macos")]
#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut *mut c_void, n: *mut i32) -> i32;
    fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
    fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
    fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
}

#[cfg(target_os = "macos")]
pub fn lookup(name: &CStr) -> *const c_void {
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void }
}

#[cfg(target_os = "macos")]
fn make_current() -> bool {
    let attribs: [i32; 4] = [99, 0x3200, 73, 0]; // OpenGLProfile 3.2 core, Accelerated
    unsafe {
        let (mut pix, mut n) = (std::ptr::null_mut(), 0);
        if CGLChoosePixelFormat(attribs.as_ptr(), &mut pix, &mut n) != 0 || pix.is_null() {
            return false;
        }
        let mut cgl = std::ptr::null_mut();
        let r = CGLCreateContext(pix, std::ptr::null_mut(), &mut cgl);
        CGLDestroyPixelFormat(pix);
        r == 0 && !cgl.is_null() && CGLSetCurrentContext(cgl) == 0
    }
}

/// EGL is opened at run time, so a machine without it still links the tests.
#[cfg(target_os = "linux")]
fn egl(name: &CStr) -> *mut c_void {
    use std::sync::OnceLock;
    static LIB: OnceLock<usize> = OnceLock::new();
    let lib = *LIB.get_or_init(|| unsafe {
        libc::dlopen(c"libEGL.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) as usize
    });
    if lib == 0 {
        return std::ptr::null_mut();
    }
    unsafe { libc::dlsym(lib as *mut c_void, name.as_ptr()) }
}

#[cfg(target_os = "linux")]
pub fn lookup(name: &CStr) -> *const c_void {
    let get = egl(c"eglGetProcAddress");
    assert!(!get.is_null());
    unsafe {
        let get: extern "C" fn(*const std::ffi::c_char) -> *const c_void = std::mem::transmute(get);
        get(name.as_ptr())
    }
}

/// Mesa's surfaceless platform needs no display server.
#[cfg(target_os = "linux")]
fn make_current() -> bool {
    type P = *mut c_void;
    if egl(c"eglGetProcAddress").is_null() {
        return false;
    }
    unsafe {
        let display: extern "C" fn(u32, P, *const isize) -> P =
            std::mem::transmute(egl(c"eglGetPlatformDisplay"));
        let init: extern "C" fn(P, *mut i32, *mut i32) -> u32 =
            std::mem::transmute(egl(c"eglInitialize"));
        let bind: extern "C" fn(u32) -> u32 = std::mem::transmute(egl(c"eglBindAPI"));
        let create: extern "C" fn(P, P, P, *const i32) -> P =
            std::mem::transmute(egl(c"eglCreateContext"));
        let current: extern "C" fn(P, P, P, P) -> u32 = std::mem::transmute(egl(c"eglMakeCurrent"));
        let none = std::ptr::null_mut();
        // EGL_PLATFORM_SURFACELESS_MESA, EGL_OPENGL_API, then a 3.3 context.
        let d = display(0x31DD, none, std::ptr::null());
        if d.is_null() || init(d, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            return false;
        }
        bind(0x30A2);
        let context = create(d, none, none, [0x3098, 3, 0x30FB, 3, 0x3038].as_ptr());
        !context.is_null() && current(d, none, none, context) != 0
    }
}

/// A current offscreen core context with an FBO that stands in for the window.
pub fn offscreen() -> Option<(Arc<glow::Context>, glow::NativeFramebuffer)> {
    offscreen_of((W, H))
}

pub fn offscreen_of(size: (u32, u32)) -> Option<(Arc<glow::Context>, glow::NativeFramebuffer)> {
    if !make_current() {
        return None;
    }
    unsafe {
        let gl = glow::Context::from_loader_function_cstr(lookup);
        let tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            size.0 as i32,
            size.1 as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        let fbo = gl.create_framebuffer().unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        Some((Arc::new(gl), fbo))
    }
}

pub struct Screen {
    pub gl: Arc<glow::Context>,
    pub fbo: glow::NativeFramebuffer,
    pub painter: egui_glow::Painter,
    pub size: (u32, u32),
}

pub struct Open {
    pub player: Box<MpvPlayer>,
    pub surface: Surface,
    pub first_frame: bool,
}

impl Screen {
    pub fn new(gl: Arc<glow::Context>, fbo: glow::NativeFramebuffer) -> Self {
        let painter = egui_glow::Painter::new(gl.clone(), "", None, false).unwrap();
        Screen {
            gl,
            fbo,
            painter,
            size: (W, H),
        }
    }

    pub fn open(&mut self, file: &Path, lut: Option<&Path>) -> Open {
        let surface = Surface::new(egui::Context::default(), Arc::new(lookup));
        let options = Options {
            audio_out: AudioOut::Null,
            lut: lut.map(Path::to_path_buf),
            ..Options::default()
        };
        self.open_with(&surface, file, &options)
    }

    pub fn open_with(&mut self, surface: &Surface, file: &Path, options: &Options) -> Open {
        let surface = surface.clone();
        let player = MpvPlayer::windowed(options, &surface, &egui::Context::default()).unwrap();
        let mut open = Open {
            player: Box::new(player),
            surface,
            first_frame: false,
        };
        self.paint(&open);
        open.player.load(file).unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        while !open.first_frame {
            assert!(Instant::now() < end, "{}: no first frame", file.display());
            self.step(&mut open);
        }
        self.settle(&mut open);
        open
    }

    /// Waits for the GPU, as a window waits for its display.
    pub fn finish(&self) {
        unsafe { self.gl.finish() }
    }

    pub fn paint(&mut self, open: &Open) {
        self.paint_surface(&open.surface);
    }

    pub fn paint_surface(&mut self, surface: &Surface) {
        self.paint_with(|area| surface.paint_callback(area));
    }

    pub fn paint_with(&mut self, callback: impl Fn(egui::Rect) -> egui::PaintCallback) {
        let (w, h) = self.size;
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        let callback = callback(rect);
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo)) };
        self.painter.paint_primitives(
            [w, h],
            1.0,
            &[egui::ClippedPrimitive {
                clip_rect: rect,
                primitive: egui::epaint::Primitive::Callback(callback),
            }],
        );
    }

    pub fn step(&mut self, open: &mut Open) {
        for e in open.player.poll() {
            match e {
                PlayerEvent::FirstFrame => open.first_frame = true,
                PlayerEvent::LoadFailed(e) => panic!("load failed: {e}"),
                _ => {}
            }
        }
        self.paint(open);
        std::thread::sleep(Duration::from_millis(5));
    }

    /// Time for a LUT change, its redraw and mpv's log lines.
    pub fn settle(&mut self, open: &mut Open) {
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end {
            self.step(open);
        }
    }

    pub fn read(&self) -> Vec<u8> {
        let (w, h) = self.size;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
        }
        buf.chunks(4).flat_map(|p| p[..3].to_vec()).collect()
    }

    pub fn close(&mut self, open: Open) {
        let _ack = open.surface.detach();
        open.surface.flush(&self.gl);
        drop(open.player);
    }
}
