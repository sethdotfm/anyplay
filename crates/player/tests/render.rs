//! Render context. The software path needs no window. The GL test uses an offscreen CGL context
//! on macOS, and the example test needs a display.

mod common;

use anyplay_player::{Core, Event, LIBMPV_LINKED, Options, RenderContext};
use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn noop() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

#[test]
fn render_context_free_before_destroy() {
    if !LIBMPV_LINKED {
        return;
    }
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
fn render_context_may_outlive_the_core_value() {
    if !LIBMPV_LINKED {
        return;
    }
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
            eprintln!("SKIP: no offscreen GL context on this machine");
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
                eprintln!("SKIP: no GL window available");
                return;
            }
            other => panic!("example exit {other:?} on {file} frame {frame}"),
        }
    }
}
