//! The real paint callbacks on an offscreen GL context, with a paced loop that stands in for a
//! vsync'd 60 Hz window. No window opens.
#![cfg(target_os = "macos")]

mod common;

use anyplay_app::video::{Surface, alpha_parts};
use anyplay_player::{Core, LIBMPV_LINKED, Options};
use anyplay_ui::model::{AlphaBackground, AlphaView};
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::ffi::{CStr, c_void};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const W: u32 = 320;
const H: u32 = 180;
const REFRESH: Duration = Duration::from_micros(16_667);

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut *mut c_void, n: *mut i32) -> i32;
    fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
    fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
    fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
}

fn lookup(name: &CStr) -> *const c_void {
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void }
}

/// A current offscreen 3.2 core context, or `None` where the machine gives none.
fn offscreen() -> Option<Arc<glow::Context>> {
    let attribs: [i32; 4] = [99, 0x3200, 73, 0]; // OpenGLProfile 3.2 core, Accelerated
    unsafe {
        let (mut pix, mut n) = (std::ptr::null_mut(), 0);
        if CGLChoosePixelFormat(attribs.as_ptr(), &mut pix, &mut n) != 0 || pix.is_null() {
            return None;
        }
        let mut cgl = std::ptr::null_mut();
        let r = CGLCreateContext(pix, std::ptr::null_mut(), &mut cgl);
        CGLDestroyPixelFormat(pix);
        if r != 0 || cgl.is_null() || CGLSetCurrentContext(cgl) != 0 {
            return None;
        }
        Some(Arc::new(glow::Context::from_loader_function_cstr(lookup)))
    }
}

/// A context with no window has no default framebuffer, so this one stands in for the window.
fn bind_window(gl: &glow::Context) {
    unsafe {
        let tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            W as i32,
            H as i32,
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
    }
}

/// 8 s of 160x90 at 60 fps: small, so the loop's speed does not depend on the decoder.
fn clip_60fps(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("anyplay-{name}-{}.y4m", std::process::id()));
    let mut f = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    writeln!(f, "YUV4MPEG2 W160 H90 F60:1 Ip A1:1 C420jpeg").unwrap();
    for n in 0..480u32 {
        writeln!(f, "FRAME").unwrap();
        f.write_all(&[16 + (n % 200) as u8; 160 * 90]).unwrap();
        f.write_all(&[128; 160 * 90 / 2]).unwrap();
    }
    f.flush().unwrap();
    path
}

struct Window {
    painter: egui_glow::Painter,
    surface: Surface,
}

impl Window {
    fn paint(&mut self, alpha: bool) {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W as f32, H as f32));
        let callback = if alpha {
            let parts = alpha_parts(
                rect,
                16.0 / 9.0,
                AlphaView::Fill,
                AlphaBackground::Black,
                1.0,
            );
            self.surface.alpha_callback(rect, parts)
        } else {
            self.surface.paint_callback(rect)
        };
        self.painter.paint_primitives(
            [W, H],
            1.0,
            &[egui::ClippedPrimitive {
                clip_rect: rect,
                primitive: egui::epaint::Primitive::Callback(callback),
            }],
        );
    }

    /// Paints once a refresh for `time` and returns the number of paints.
    fn run(&mut self, core: &Core, alpha: bool, time: Duration) -> u64 {
        let start = Instant::now();
        let mut next = start;
        let mut paints = 0;
        while start.elapsed() < time {
            while core.next_event(Duration::ZERO).is_some() {}
            self.paint(alpha);
            paints += 1;
            // The blocking swap: a paint that overruns waits for the refresh after.
            next += REFRESH;
            while next < Instant::now() {
                next += REFRESH;
            }
            std::thread::sleep(next - Instant::now());
        }
        paints
    }
}

/// mpv frames drawn for each paint while a 60 fps file plays on a 60 Hz loop.
fn frames_per_paint(test: &str, gl: &Arc<glow::Context>, file: &Path, alpha: bool) -> f64 {
    let core = Arc::new(Core::create(&Options::headless()).unwrap());
    let mut window = Window {
        painter: egui_glow::Painter::new(gl.clone(), "", None, false).unwrap(),
        surface: Surface::new(egui::Context::default(), Arc::new(lookup)),
    };
    window.surface.attach(&core);
    window.paint(false);
    core.load(file).unwrap();
    // As the app opens a file: paused, and the plain picture is painted before the header probe
    // says that the track has alpha.
    window.run(&core, false, Duration::from_millis(500));
    core.set_property("pause", "no").unwrap();
    // `take_counts` restarts its count only once a second has passed since the last restart.
    let _ = window.surface.take_counts();
    window.run(&core, alpha, Duration::from_millis(1200));
    let _ = window.surface.take_counts();
    let paints = window.run(&core, alpha, Duration::from_millis(2000));
    let (frames, _) = window.surface.take_counts().expect("2 s have passed");

    let _ack = window.surface.detach();
    window.surface.flush(gl);
    window.painter.destroy();
    let ratio = frames as f64 / paints as f64;
    eprintln!("{test}: {frames} frames in {paints} paints");
    ratio
}

#[test]
#[ignore = "long"]
fn paint_draws_every_frame_of_a_60fps_file() {
    let name = "paint_draws_every_frame_of_a_60fps_file";
    if !LIBMPV_LINKED {
        return;
    }
    let Some(gl) = offscreen() else {
        common::skip(name, "no offscreen GL context");
        return;
    };
    bind_window(&gl);
    let file = clip_60fps("paint-rate");
    let plain = frames_per_paint("plain", &gl, &file, false);
    let alpha = frames_per_paint("alpha", &gl, &file, true);
    let _ = std::fs::remove_file(&file);
    // About 1 when each frame is drawn at the next paint, 0.5 when each takes two.
    assert!(plain > 0.75, "plain paint: {plain:.2} frames a paint");
    assert!(alpha > 0.75, "alpha paint: {alpha:.2} frames a paint");
}
