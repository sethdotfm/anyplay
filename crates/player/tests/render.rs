//! Render context. The software path needs no window. The GL test uses an offscreen CGL context
//! on macOS, and the example test needs a display.

mod common;

use anyplay_player::{Core, Event, Options, RenderContext};
use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[cfg(target_os = "macos")]
const NO_GL: &str = "no offscreen GL context on this machine";

fn noop() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

#[test]
#[ignore = "long"]
fn render_context_free_before_destroy() {
    let _g = serial();
    let core = Core::create(&Options::headless()).unwrap();
    let rc = RenderContext::new_sw(&core, noop()).unwrap();
    // The type system holds the core handle while the render context lives: destroy refuses.
    let core = core
        .destroy()
        .expect_err("destroy must refuse while a render context lives");
    drop(rc);
    core.destroy()
        .expect("destroy after the render context is freed");
}

#[test]
#[ignore = "long"]
fn render_context_may_outlive_the_core_value() {
    let _g = serial();
    // Dropping the core first is safe: mpv is destroyed only after the context is freed.
    let core = Core::create(&Options::headless()).unwrap();
    let rc = RenderContext::new_sw(&core, noop()).unwrap();
    drop(core);
    drop(rc);
}

#[test]
#[ignore = "long"]
fn render_update_callback_wakes() {
    let _g = serial();
    let core = Core::create(&Options::headless()).unwrap();
    let main = std::thread::current().id();
    let calls = Arc::new(AtomicUsize::new(0));
    let other = Arc::new(AtomicUsize::new(0));
    let (c2, o2) = (calls.clone(), other.clone());
    let rc = RenderContext::new_sw(
        &core,
        Arc::new(move || {
            c2.fetch_add(1, Ordering::SeqCst);
            if std::thread::current().id() != main {
                o2.fetch_add(1, Ordering::SeqCst);
            }
        }),
    )
    .unwrap();
    core.load(&media("h264_709.mp4")).unwrap();
    core.wait_for(Duration::from_secs(10), |e| {
        matches!(e, Event::FileLoaded).then_some(())
    })
    .expect("loaded");
    core.set_property("pause", "no").unwrap();
    // Render from this thread while mpv calls back: a lock inside the callback path would
    // deadlock here.
    let mut buf = vec![0u8; 320 * 180 * 4];
    let end = std::time::Instant::now() + Duration::from_millis(800);
    while std::time::Instant::now() < end {
        if rc.update() {
            rc.render_sw(&mut buf, 320, 180, 320 * 4, anyplay_player::SwFormat::Rgb0)
                .unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        calls.load(Ordering::SeqCst) > 5,
        "wakes: {}",
        calls.load(Ordering::SeqCst)
    );
    // mpv may also call it inline from `update` on the render thread, so most calls, not all,
    // come from mpv's own threads.
    assert!(
        other.load(Ordering::SeqCst) > 5,
        "calls from mpv threads: {}",
        other.load(Ordering::SeqCst)
    );
    drop(rc);
    core.destroy().unwrap();
}

/// Longer than the 200 ms that mpv waits for a frame to be drawn, for the frame and its redraw.
const STALL: Duration = Duration::from_millis(600);

#[test]
#[ignore = "long"]
fn frame_that_mpv_stopped_waiting_for_is_still_drawn() {
    let _g = serial();
    let mut h = sw::Harness::open("h264_709.mp4");
    let serve = |h: &mut sw::Harness, want: u32, what: &str| {
        std::thread::sleep(STALL);
        let end = std::time::Instant::now() + Duration::from_secs(2);
        while h.shown_frame() != Some(want) {
            assert!(
                std::time::Instant::now() < end,
                "{what}: frame {want} expected, {:?} shown",
                h.shown_frame()
            );
            while h.core.next_event(Duration::ZERO).is_some() {}
            h.service();
            std::thread::sleep(Duration::from_millis(5));
        }
        // Nothing else is due, so the next action's frame is its own.
        h.settled_frame();
    };
    serve(&mut h, 0, "open");
    h.core
        .command_async(&["seek", "2.0", "absolute+exact"])
        .unwrap();
    serve(&mut h, 50, "seek");
    h.core.command_async(&["frame-step"]).unwrap();
    serve(&mut h, 51, "step");
}

#[test]
#[ignore = "long"]
fn render_sw_shows_frame_number() {
    let _g = serial();
    let mut h = sw::Harness::open("h264_709.mp4");
    assert_eq!(h.core.property_i64("width"), Some(320));
    h.core.command(&["seek", "1.48", "absolute+exact"]).unwrap();
    // 1.48 s is frame 37 at 25 fps.
    assert_eq!(h.wait_frame(37, Duration::from_secs(3)), 37);
}

#[cfg(target_os = "macos")]
mod gl {
    use super::*;
    use anyplay_player::GlLoader;
    use std::ffi::{CStr, c_void};

    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut *mut c_void, n: *mut i32) -> i32;
        fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
        fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
        fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
        fn CGLDestroyContext(ctx: *mut c_void) -> i32;
        fn glGenFramebuffers(n: i32, ids: *mut u32);
        fn glBindFramebuffer(target: u32, id: u32);
        fn glGenTextures(n: i32, ids: *mut u32);
        fn glBindTexture(target: u32, id: u32);
        fn glTexImage2D(
            target: u32,
            level: i32,
            internal: i32,
            w: i32,
            h: i32,
            border: i32,
            format: u32,
            ty: u32,
            data: *const c_void,
        );
        fn glFramebufferTexture2D(target: u32, att: u32, textarget: u32, tex: u32, level: i32);
        fn glCheckFramebufferStatus(target: u32) -> u32;
        fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, out: *mut c_void);
        fn glFinish();
    }

    const FRAMEBUFFER: u32 = 0x8D40;
    const COLOR_ATTACHMENT0: u32 = 0x8CE0;
    const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
    const TEXTURE_2D: u32 = 0x0DE1;
    const RGBA: u32 = 0x1908;
    const UNSIGNED_BYTE: u32 = 0x1401;

    /// A current offscreen 3.2 core context, or `None` where the machine gives none.
    fn offscreen() -> Option<*mut c_void> {
        let attribs: [i32; 4] = [99, 0x3200, 73, 0]; // OpenGLProfile 3.2 core, Accelerated
        unsafe {
            let (mut pix, mut n) = (std::ptr::null_mut(), 0);
            if CGLChoosePixelFormat(attribs.as_ptr(), &mut pix, &mut n) != 0 || pix.is_null() {
                return None;
            }
            let mut ctx = std::ptr::null_mut();
            let r = CGLCreateContext(pix, std::ptr::null_mut(), &mut ctx);
            CGLDestroyPixelFormat(pix);
            if r != 0 || ctx.is_null() || CGLSetCurrentContext(ctx) != 0 {
                return None;
            }
            Some(ctx)
        }
    }

    #[test]
    #[ignore = "long"]
    fn render_gl_offscreen_shows_frame() {
        let _g = serial();
        let Some(ctx) = offscreen() else {
            skip("render_gl_offscreen_shows_frame", NO_GL);
            return;
        };
        // A context with no window has no complete default framebuffer, so mpv's setup must
        // run with a complete FBO bound.
        let (w, h) = (320usize, 180usize);
        let (mut tex, mut fbo) = (0u32, 0u32);
        unsafe {
            glGenTextures(1, &mut tex);
            glBindTexture(TEXTURE_2D, tex);
            glTexImage2D(
                TEXTURE_2D,
                0,
                RGBA as i32,
                w as i32,
                h as i32,
                0,
                RGBA,
                UNSIGNED_BYTE,
                std::ptr::null(),
            );
            glGenFramebuffers(1, &mut fbo);
            glBindFramebuffer(FRAMEBUFFER, fbo);
            glFramebufferTexture2D(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, tex, 0);
            assert_eq!(glCheckFramebufferStatus(FRAMEBUFFER), FRAMEBUFFER_COMPLETE);
        }
        let core = Core::create(&Options::headless()).unwrap();
        let loader: GlLoader = Box::new(|name: &CStr| unsafe {
            libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void
        });
        let rc = unsafe { RenderContext::new_gl(&core, loader, noop()) }.unwrap();
        core.load(&media("h264_709.mp4")).unwrap();
        core.wait_for(Duration::from_secs(10), |e| {
            matches!(e, Event::FileLoaded).then_some(())
        })
        .expect("loaded");
        core.command(&["seek", "1.48", "absolute+exact"]).unwrap();

        let mut rows = vec![0u8; w * h * 4];
        let mut upright = vec![0u8; w * h * 4];
        let end = std::time::Instant::now() + Duration::from_secs(4);
        let mut number = u32::MAX;
        while number != 37 && std::time::Instant::now() < end {
            while core.next_event(Duration::ZERO).is_some() {}
            rc.update();
            rc.render_gl(fbo as i32, w as i32, h as i32).unwrap();
            unsafe {
                glFinish();
                // mpv leaves its own framebuffer bound.
                glBindFramebuffer(FRAMEBUFFER, fbo);
                glReadPixels(
                    0,
                    0,
                    w as i32,
                    h as i32,
                    RGBA,
                    UNSIGNED_BYTE,
                    rows.as_mut_ptr() as *mut c_void,
                );
            }
            // GL rows run bottom to top.
            for y in 0..h {
                let src = (h - 1 - y) * w * 4;
                upright[y * w * 4..(y + 1) * w * 4].copy_from_slice(&rows[src..src + w * 4]);
            }
            number = sw::read_burn_in(&upright, w * 4);
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(number, 37, "frame number read back from the GL framebuffer");
        // The picture is upright, not blank: the picture has more than one colour.
        let first = &upright[..4];
        assert!(upright.chunks(4).any(|p| p[..3] != first[..3]));

        // Release order: the render context on the GL thread with the context current, then the core.
        drop(rc);
        core.destroy().unwrap();
        unsafe {
            CGLSetCurrentContext(std::ptr::null_mut());
            CGLDestroyContext(ctx);
        }
    }

    /// ADR 0012: mpv's `lut` option changes the GL picture. The software render path ignores it.
    #[test]
    #[ignore = "long"]
    #[allow(clippy::needless_range_loop)]
    fn lut_changes_the_rendered_frame() {
        let _g = serial();
        let Some(ctx) = offscreen() else {
            skip("lut_changes_the_rendered_frame", NO_GL);
            return;
        };
        let (w, h) = (320usize, 180usize);
        let (mut tex, mut fbo) = (0u32, 0u32);
        unsafe {
            glGenTextures(1, &mut tex);
            glBindTexture(TEXTURE_2D, tex);
            glTexImage2D(
                TEXTURE_2D,
                0,
                RGBA as i32,
                w as i32,
                h as i32,
                0,
                RGBA,
                UNSIGNED_BYTE,
                std::ptr::null(),
            );
            glGenFramebuffers(1, &mut fbo);
            glBindFramebuffer(FRAMEBUFFER, fbo);
            glFramebufferTexture2D(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, tex, 0);
            assert_eq!(glCheckFramebufferStatus(FRAMEBUFFER), FRAMEBUFFER_COMPLETE);
        }
        let core = Core::create(&Options::headless()).unwrap();
        let loader: GlLoader = Box::new(|name: &CStr| unsafe {
            libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void
        });
        let rc = unsafe { RenderContext::new_gl(&core, loader, noop()) }.unwrap();
        core.load(&media("h264_709.mp4")).unwrap();
        core.wait_for(Duration::from_secs(10), |e| {
            matches!(e, Event::FileLoaded).then_some(())
        })
        .expect("loaded");
        core.command(&["seek", "1.48", "absolute+exact"]).unwrap();

        // Draws for a while, so a changed option has reached a frame, then the mean of R, G, B.
        let mean = || {
            let mut rows = vec![0u8; w * h * 4];
            for _ in 0..20 {
                while core.next_event(Duration::ZERO).is_some() {}
                rc.update();
                rc.render_gl(fbo as i32, w as i32, h as i32).unwrap();
                std::thread::sleep(Duration::from_millis(15));
            }
            unsafe {
                glFinish();
                glBindFramebuffer(FRAMEBUFFER, fbo);
                glReadPixels(
                    0,
                    0,
                    w as i32,
                    h as i32,
                    RGBA,
                    UNSIGNED_BYTE,
                    rows.as_mut_ptr() as *mut c_void,
                );
            }
            let mut sum = [0f64; 3];
            for p in rows.chunks(4) {
                for c in 0..3 {
                    sum[c] += f64::from(p[c]);
                }
            }
            sum.map(|v| v / (w * h) as f64)
        };
        let plain = mean();

        // An inverting 2 x 2 x 2 cube: red runs fastest.
        let mut cube = String::from("LUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    cube += &format!("{} {} {}\n", 1 - r, 1 - g, 1 - b);
                }
            }
        }
        let path = std::env::temp_dir().join(format!("anyplay-invert-{}.cube", std::process::id()));
        std::fs::write(&path, cube).unwrap();
        anyplay_player::lut::apply(&core, Some(&path)).unwrap();
        let inverted = mean();
        for c in 0..3 {
            assert!(
                (plain[c] + inverted[c] - 255.0).abs() < 12.0,
                "channel {c}: plain {} inverted {}",
                plain[c],
                inverted[c]
            );
        }

        // No LUT gives the plain picture again.
        anyplay_player::lut::apply(&core, None).unwrap();
        let back = mean();
        for c in 0..3 {
            assert!((back[c] - plain[c]).abs() < 4.0, "channel {c} after clear");
        }
        let _ = std::fs::remove_file(&path);

        drop(rc);
        core.destroy().unwrap();
        unsafe {
            CGLSetCurrentContext(std::ptr::null_mut());
            CGLDestroyContext(ctx);
        }
    }
}

/// The alpha pass on mpv's output, in an offscreen GL context (macOS). The generated clip is a red
/// fill whose alpha is 1 left of x = 160 + frame and 0 right of it.
#[cfg(target_os = "macos")]
mod alpha {
    use super::*;
    use anyplay_player::{AlphaPass, Backdrop, Look};
    use glow::HasContext;

    const W: i32 = 320;
    const H: i32 = 180;
    /// Middle row, a quarter in from each side: well clear of the edge at x = 160 on frame 0.
    const OPAQUE: (i32, i32) = (80, 90);
    const CLEAR: (i32, i32) = (240, 90);

    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut *mut c_void, n: *mut i32) -> i32;
        fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
        fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
        fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
        fn CGLDestroyContext(ctx: *mut c_void) -> i32;
    }
    use std::ffi::{CStr, c_void};

    struct Gl {
        cgl: *mut c_void,
        gl: glow::Context,
    }

    impl Drop for Gl {
        fn drop(&mut self) {
            unsafe {
                CGLSetCurrentContext(std::ptr::null_mut());
                CGLDestroyContext(self.cgl);
            }
        }
    }

    fn lookup(name: &CStr) -> *const c_void {
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void }
    }

    /// A current offscreen 3.2 core context, as eframe makes on macOS.
    fn offscreen() -> Option<Gl> {
        let attribs: [i32; 4] = [99, 0x3200, 73, 0];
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
            let gl = glow::Context::from_loader_function_cstr(lookup);
            Some(Gl { cgl, gl })
        }
    }

    fn target(
        gl: &glow::Context,
        w: i32,
        h: i32,
    ) -> (glow::NativeFramebuffer, glow::NativeTexture) {
        unsafe {
            let tex = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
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
            assert_eq!(
                gl.check_framebuffer_status(glow::FRAMEBUFFER),
                glow::FRAMEBUFFER_COMPLETE
            );
            (fbo, tex)
        }
    }

    /// RGBA at (x, y) from the top left, as a person reads the picture.
    fn pixel(gl: &glow::Context, fbo: glow::NativeFramebuffer, h: i32, x: i32, y: i32) -> [u8; 4] {
        let mut px = [0u8; 4];
        unsafe {
            gl.finish();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.read_pixels(
                x,
                h - 1 - y,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut px)),
            );
        }
        px
    }

    fn near(px: [u8; 4], rgb: [u8; 3], what: &str) {
        for i in 0..3 {
            assert!(
                (i32::from(px[i]) - i32::from(rgb[i])).abs() <= 3,
                "{what}: got {px:?}, want {rgb:?}"
            );
        }
    }

    /// mpv's picture of frame 0 of the alpha clip in a W x H texture, with what owns it.
    struct Frame {
        _gl: Gl,
        core: Option<Core>,
        rc: Option<RenderContext>,
        fbo: glow::NativeFramebuffer,
        tex: glow::NativeTexture,
    }

    impl Frame {
        /// `None`, with the skip recorded for `test`, on a machine that gives no GL context.
        fn open(test: &str) -> Option<Frame> {
            let Some(g) = offscreen() else {
                skip(test, NO_GL);
                return None;
            };
            let (fbo, tex) = target(&g.gl, W, H);
            let core = Core::create(&Options::headless()).unwrap();
            let loader: anyplay_player::GlLoader = Box::new(lookup);
            let rc = unsafe { RenderContext::new_gl(&core, loader, noop()) }.unwrap();
            core.load(&media("prores4444_alpha.mov")).unwrap();
            core.wait_for(Duration::from_secs(10), |e| {
                matches!(e, Event::FileLoaded).then_some(())
            })
            .expect("loaded");
            let f = Frame {
                _gl: g,
                core: Some(core),
                rc: Some(rc),
                fbo,
                tex,
            };
            // The first frame is in once the opaque side reads red.
            let end = std::time::Instant::now() + Duration::from_secs(5);
            let core = f.core.as_ref().unwrap();
            let rc = f.rc.as_ref().unwrap();
            loop {
                while core.next_event(Duration::ZERO).is_some() {}
                rc.update();
                rc.render_gl(fbo.0.get() as i32, W, H).unwrap();
                let px = pixel(&f._gl.gl, fbo, H, OPAQUE.0, OPAQUE.1);
                if px[0] > 200 || std::time::Instant::now() > end {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Some(f)
        }

        fn gl(&self) -> &glow::Context {
            &self._gl.gl
        }
    }

    impl Drop for Frame {
        fn drop(&mut self) {
            // The render context goes first, on this thread with the context current.
            drop(self.rc.take());
            if let Some(core) = self.core.take() {
                core.destroy().unwrap();
            }
        }
    }

    #[test]
    #[ignore = "long"]
    fn key_view_shows_alpha_as_grey() {
        let _g = serial();
        let Some(f) = Frame::open("key_view_shows_alpha_as_grey") else {
            return;
        };
        let gl = f.gl();
        // mpv's own output is premultiplied with the alpha kept: no background was blended in.
        near(
            pixel(gl, f.fbo, H, OPAQUE.0, OPAQUE.1),
            [255, 0, 0],
            "mpv, opaque",
        );
        assert!(pixel(gl, f.fbo, H, OPAQUE.0, OPAQUE.1)[3] > 250);
        assert_eq!(
            pixel(gl, f.fbo, H, CLEAR.0, CLEAR.1),
            [0, 0, 0, 0],
            "mpv, transparent"
        );

        let pass = AlphaPass::new(gl).expect("alpha pass compiles");
        let (out, out_tex) = target(gl, W, H);
        unsafe { gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(out)) };
        pass.draw(gl, f.tex, [0, 0, W, H], Look::Key);
        near(
            pixel(gl, out, H, OPAQUE.0, OPAQUE.1),
            [255, 255, 255],
            "key, opaque",
        );
        near(
            pixel(gl, out, H, CLEAR.0, CLEAR.1),
            [0, 0, 0],
            "key, transparent",
        );

        // FILL + KEY: the same picture twice, fill in the left half and key in the right, each
        // scaled to half size.
        let (split, split_tex) = target(gl, W, H);
        unsafe { gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(split)) };
        let half = [W / 2, H / 2];
        let y = H / 4;
        pass.draw(
            gl,
            f.tex,
            [0, y, half[0], half[1]],
            Look::Fill(Backdrop::Color([0.0; 3])),
        );
        pass.draw(gl, f.tex, [W / 2, y, half[0], half[1]], Look::Key);
        let (ox, cx, row) = (OPAQUE.0 / 2, CLEAR.0 / 2, H / 2);
        near(
            pixel(gl, split, H, ox, row),
            [255, 0, 0],
            "split fill, opaque",
        );
        near(
            pixel(gl, split, H, cx, row),
            [0, 0, 0],
            "split fill, transparent",
        );
        near(
            pixel(gl, split, H, W / 2 + ox, row),
            [255, 255, 255],
            "split key, opaque",
        );
        near(
            pixel(gl, split, H, W / 2 + cx, row),
            [0, 0, 0],
            "split key, transparent",
        );

        unsafe {
            for (fbo, tex) in [(out, out_tex), (split, split_tex), (f.fbo, f.tex)] {
                gl.delete_framebuffer(fbo);
                gl.delete_texture(tex);
            }
        }
        pass.free(gl);
    }

    #[test]
    #[ignore = "long"]
    fn alpha_background_shows_behind_transparent_pixels() {
        let _g = serial();
        let Some(f) = Frame::open("alpha_background_shows_behind_transparent_pixels") else {
            return;
        };
        let gl = f.gl();
        let pass = AlphaPass::new(gl).expect("alpha pass compiles");
        let (out, out_tex) = target(gl, W, H);
        let grey = |v: u8| [f32::from(v) / 255.0; 3];
        let cases = [
            ("black", Backdrop::Color(grey(0)), [0u8; 3], [0u8; 3]),
            ("white", Backdrop::Color(grey(255)), [255; 3], [255; 3]),
            ("gray", Backdrop::Color(grey(128)), [128; 3], [128; 3]),
            (
                "checkerboard",
                Backdrop::Tiles {
                    light: grey(140),
                    dark: grey(89),
                    size: 16.0,
                },
                [140; 3],
                [89; 3],
            ),
        ];
        for (name, backdrop, even, odd) in cases {
            unsafe {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(out));
                gl.clear_color(0.5, 0.0, 0.5, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            pass.draw(gl, f.tex, [0, 0, W, H], Look::Fill(backdrop));
            // The fill keeps its own color where it is opaque, whatever the backdrop.
            near(pixel(gl, out, H, OPAQUE.0, OPAQUE.1), [255, 0, 0], name);
            // Tiles of 16 px from the bottom left: (248, 172) is tile (15, 0), (232, 172) is (14, 0).
            near(
                pixel(gl, out, H, 232, 172),
                even,
                &format!("{name}, even tile"),
            );
            near(
                pixel(gl, out, H, 248, 172),
                odd,
                &format!("{name}, odd tile"),
            );
            near(
                pixel(gl, out, H, 232, 156),
                odd,
                &format!("{name}, tile above"),
            );
        }
        unsafe {
            gl.delete_framebuffer(out);
            gl.delete_texture(out_tex);
            gl.delete_framebuffer(f.fbo);
            gl.delete_texture(f.tex);
        }
        pass.free(gl);
    }
}

/// Runs the window example in check mode. Needs a display, so CI reports a skip where there is none.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "long"]
fn render_example_shows_frame() {
    use std::process::Command;
    let _g = serial();
    // The build directory layout varies, so find the profile directory above the test binary.
    let exe = std::env::current_exe().unwrap();
    let profile = exe
        .ancestors()
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n == "debug" || n == "release")
        })
        .expect("profile directory above the test binary");
    let example = profile.join("examples/render_window");
    if !example.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = Command::new(cargo)
            .args([
                "build",
                "-p",
                "anyplay-player",
                "--example",
                "render_window",
            ])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(status.success());
    }
    for (file, frame) in [
        ("h264_709.mp4", 0),
        ("h264_709.mp4", 61),
        ("prores422hq.mov", 100),
    ] {
        let mut child = Command::new(&example)
            .arg(media(file))
            .args(["--check", &frame.to_string()])
            .spawn()
            .unwrap();
        // Bounded: the example has its own 8 s check timeout, this covers a hung window system.
        let end = std::time::Instant::now() + Duration::from_secs(40);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if std::time::Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("example hung on {file} frame {frame}");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        match status.code() {
            Some(0) => {}
            Some(77) => {
                skip("render_example_shows_frame", "no GL window on this machine");
                return;
            }
            other => panic!("example exit {other:?} on {file} frame {frame}"),
        }
    }
}

/// Services the context until mpv raises no frame for 300 ms. False if it keeps raising frames.
fn settle(h: &mut sw::Harness) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(3);
    let mut quiet_since = std::time::Instant::now();
    while std::time::Instant::now() < end {
        while h.core.next_event(Duration::ZERO).is_some() {}
        if h.service() {
            quiet_since = std::time::Instant::now();
        } else if quiet_since.elapsed() > Duration::from_millis(300) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// mpv raises a new frame within 2 s of the change.
fn frame_rises(h: &mut sw::Harness) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < end {
        while h.core.next_event(Duration::ZERO).is_some() {}
        if h.service() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// The window draws the picture only when `update` has a new frame, so every change of the
/// picture must raise one, and a paused frame must not keep raising it.
#[test]
#[ignore = "long"]
fn update_flag_rises_for_each_picture_change() {
    use anyplay_player::{framing, lut};
    let _g = serial();
    let dir = root().join("target/test-media");
    std::fs::create_dir_all(&dir).unwrap();
    let cube = dir.join("identity_2.cube");
    std::fs::write(
        &cube,
        "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
    )
    .unwrap();
    let mut h = sw::Harness::open("h264_709.mp4");
    type Change<'a> = &'a dyn Fn(&Core);
    let cases: [(&str, Change); 7] = [
        ("zoom", &|c| framing::apply(c, 2.0, (0.5, 0.5)).unwrap()),
        ("pan", &|c| framing::apply(c, 2.0, (0.3, 0.6)).unwrap()),
        ("lut", &|c| lut::apply(c, Some(&cube)).unwrap()),
        ("lut off", &|c| lut::apply(c, None).unwrap()),
        ("step", &|c| c.command(&["frame-step"]).unwrap()),
        ("seek", &|c| {
            c.command(&["seek", "2", "absolute+exact"]).unwrap()
        }),
        ("play", &|c| c.set_property("pause", "no").unwrap()),
    ];
    for (name, change) in cases {
        assert!(
            settle(&mut h),
            "{name}: a paused frame keeps raising frames"
        );
        change(&h.core);
        assert!(frame_rises(&mut h), "{name}: no new frame from mpv");
    }
    h.core.set_property("pause", "yes").unwrap();
}
