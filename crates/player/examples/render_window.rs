//! A minimal window that plays a file through the GL render context.
//!
//!   render_window FILE                 show the file; close the window to exit
//!   render_window FILE --check [N]     read back frame N (default 0) from the GL framebuffer,
//!                                      compare it with the number burned into the test media,
//!                                      exit 0 on a match, 1 on a mismatch, 77 when no GL window
//!                                      can be made (a skip)
use anyplay_player::{Core, Event, Options, RenderContext};
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EXIT_SKIP: i32 = 77;
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// A seek still not on screen after this long is taken as lost and sent again.
const SEEK_RETRY_AFTER: Duration = Duration::from_millis(1500);
const SEEK_TRIES: u32 = 3;

struct Fbo {
    fbo: glow::NativeFramebuffer,
    tex: glow::NativeTexture,
    w: i32,
    h: i32,
}

#[derive(Default)]
struct Gpu {
    rc: Option<RenderContext>,
    fbo: Option<Fbo>,
    /// Check mode: the frame number read from the pixels, once there was a frame to read.
    last_read: Option<u32>,
}

struct App {
    core: Option<Core>,
    gpu: Arc<Mutex<Gpu>>,
    check: Option<u32>,
    ready: bool,
    seek_sent: Option<Instant>,
    seek_tries: u32,
    started: Instant,
    exit: Arc<Mutex<Option<i32>>>,
}

fn ensure_fbo(
    gl: &glow::Context,
    slot: &mut Option<Fbo>,
    w: i32,
    h: i32,
) -> glow::NativeFramebuffer {
    if let Some(f) = slot.as_ref().filter(|f| f.w == w && f.h == h) {
        return f.fbo;
    }
    unsafe {
        if let Some(f) = slot.take() {
            gl.delete_framebuffer(f.fbo);
            gl.delete_texture(f.tex);
        }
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
        *slot = Some(Fbo { fbo, tex, w, h });
        fbo
    }
}

/// 16 cells of 16 px, most significant bit first, white for 1 (manifest `burn_in`).
fn burn_in_number(upright_rgba: &[u8], w: usize) -> u32 {
    (0..16).fold(0, |acc, i| {
        let (x, y) = (i * 16 + 8, 8);
        (acc << 1) | u32::from(upright_rgba[(y * w + x) * 4 + 1] > 128)
    })
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        check: Option<u32>,
        exit: Arc<Mutex<Option<i32>>>,
    ) -> Result<App, String> {
        let gpa = cc.get_proc_address.clone().ok_or("no glow backend")?;
        let ctx = cc.egui_ctx.clone();
        let core = Core::create(&Options::default()).map_err(|e| e.to_string())?;
        let ctx2 = ctx.clone();
        // The callback runs on an mpv thread: it only asks egui to repaint.
        let rc = unsafe {
            RenderContext::new_gl(
                &core,
                Box::new(move |n| gpa(n)),
                Arc::new(move || ctx2.request_repaint()),
            )
        }
        .map_err(|e| e.to_string())?;
        let waker_ctx = ctx;
        core.set_waker(Some(Arc::new(move || waker_ctx.request_repaint())));
        Ok(App {
            core: Some(core),
            gpu: Arc::new(Mutex::new(Gpu {
                rc: Some(rc),
                ..Gpu::default()
            })),
            check,
            ready: false,
            seek_sent: None,
            seek_tries: 0,
            started: Instant::now(),
            exit,
        })
    }
}

impl App {
    fn seek_to(&mut self, n: u32) {
        let core = self.core.as_ref().unwrap();
        let fps = core.property_f64("container-fps").unwrap_or(25.0);
        // mpv shows the first frame at or after the target, so aim a quarter frame early.
        let t = (f64::from(n) - 0.25) / fps;
        // Async: this thread renders, and mpv waits for that render before it finishes the seek.
        let _ = core.command_async(&["seek", &t.to_string(), "absolute+exact"]);
        self.seek_sent = Some(Instant::now());
        self.seek_tries += 1;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Some(ev) = self.core.as_ref().unwrap().next_event(Duration::ZERO) {
            match ev {
                // Seek after the first restart, as the app does: a seek sent at FileLoaded was lost
                // on a slow CI runner and the first frame stayed on screen.
                Event::PlaybackRestart => match self.check {
                    Some(n) if n > 0 && self.seek_sent.is_none() => self.seek_to(n),
                    _ => self.ready = true,
                },
                Event::LoadFailed { reason, .. } => {
                    eprintln!("load failed: {reason}");
                    *self.exit.lock().unwrap() = Some(1);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }

        let core = self.core.as_ref().unwrap();
        let (w, h) = (
            core.property_i64("width").unwrap_or(0) as i32,
            core.property_i64("height").unwrap_or(0) as i32,
        );
        let check = self.check.filter(|_| self.ready && w > 0 && h > 0);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let gpu = self.gpu.clone();
                let cb = egui_glow::CallbackFn::new(move |info, painter| {
                    let gl = painter.gl();
                    let vp = info.viewport_in_pixels();
                    let mut g = gpu.lock().unwrap();
                    let Gpu { rc, fbo, last_read } = &mut *g;
                    let Some(rc) = rc.as_ref() else { return };
                    unsafe {
                        let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                        let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
                        let restore = |gl: &glow::Context| {
                            gl.bind_framebuffer(
                                glow::DRAW_FRAMEBUFFER,
                                std::num::NonZeroU32::new(prev_draw as u32)
                                    .map(glow::NativeFramebuffer),
                            );
                            gl.bind_framebuffer(
                                glow::READ_FRAMEBUFFER,
                                std::num::NonZeroU32::new(prev_read as u32)
                                    .map(glow::NativeFramebuffer),
                            );
                        };
                        rc.update();
                        gl.disable(glow::SCISSOR_TEST);
                        if check.is_some() {
                            // Native size, so the burned-in cells land on their pixels.
                            let f = ensure_fbo(gl, fbo, w, h);
                            let _ = rc.render_gl(f.0.get() as i32, w, h);
                            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(f));
                            let mut rows = vec![0u8; (w * h * 4) as usize];
                            gl.read_pixels(
                                0,
                                0,
                                w,
                                h,
                                glow::RGBA,
                                glow::UNSIGNED_BYTE,
                                glow::PixelPackData::Slice(Some(&mut rows)),
                            );
                            // GL rows run bottom to top.
                            let stride = (w * 4) as usize;
                            let upright: Vec<u8> =
                                rows.chunks(stride).rev().flatten().copied().collect();
                            *last_read = Some(burn_in_number(&upright, w as usize));
                            restore(gl);
                        } else {
                            let (vw, vh) = (vp.width_px.max(1), vp.height_px.max(1));
                            let f = ensure_fbo(gl, fbo, vw, vh);
                            let _ = rc.render_gl(f.0.get() as i32, vw, vh);
                            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(f));
                            gl.bind_framebuffer(
                                glow::DRAW_FRAMEBUFFER,
                                std::num::NonZeroU32::new(prev_draw as u32)
                                    .map(glow::NativeFramebuffer),
                            );
                            gl.enable(glow::SCISSOR_TEST);
                            gl.blit_framebuffer(
                                0,
                                0,
                                vw,
                                vh,
                                vp.left_px,
                                vp.from_bottom_px,
                                vp.left_px + vw,
                                vp.from_bottom_px + vh,
                                glow::COLOR_BUFFER_BIT,
                                glow::NEAREST,
                            );
                            gl.bind_framebuffer(
                                glow::READ_FRAMEBUFFER,
                                std::num::NonZeroU32::new(prev_read as u32)
                                    .map(glow::NativeFramebuffer),
                            );
                        }
                    }
                });
                ui.painter().add(egui::PaintCallback {
                    rect,
                    callback: Arc::new(cb),
                });
            });

        if let Some(want) = self.check.filter(|_| self.exit.lock().unwrap().is_none()) {
            let got = self.gpu.lock().unwrap().last_read;
            if got == Some(want) {
                println!("frame {want} read back from the GL framebuffer: ok");
                *self.exit.lock().unwrap() = Some(0);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.ready
                && got.is_some()
                && want > 0
                && self.seek_tries < SEEK_TRIES
                && self
                    .seek_sent
                    .is_some_and(|t| t.elapsed() > SEEK_RETRY_AFTER)
            {
                // A seek was lost once on a CI runner and frame 0 stayed until the timeout.
                eprintln!("frame {want} expected, read {got:?}: seek again");
                self.seek_to(want);
                ctx.request_repaint_after(Duration::from_millis(15));
            } else if self.started.elapsed() > CHECK_TIMEOUT {
                eprintln!("frame {want} expected, read {got:?}");
                *self.exit.lock().unwrap() = Some(1);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(Duration::from_millis(15));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        // The GL context is current here. Release order: render context, then the core.
        let mut g = self.gpu.lock().unwrap();
        g.rc = None;
        if let Some(core) = self.core.take() {
            let _ = core.destroy();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(file) = args.first().map(PathBuf::from) else {
        eprintln!("usage: render_window FILE [--check [FRAME]]");
        std::process::exit(2);
    };
    let check = args
        .iter()
        .position(|a| a == "--check")
        .map(|i| args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0));
    let exit = Arc::new(Mutex::new(None));
    let exit2 = exit.clone();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 540.0])
            .with_title("anyplay render example"),
        ..Default::default()
    };
    let result = eframe::run_native(
        "anyplay-render-window",
        opts,
        Box::new(move |cc| {
            let app = App::new(cc, check, exit2)
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.into() })?;
            app.core.as_ref().unwrap().load(&file).map_err(
                |e| -> Box<dyn std::error::Error + Send + Sync> { e.to_string().into() },
            )?;
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        eprintln!("SKIP: cannot open a GL window: {e}");
        std::process::exit(EXIT_SKIP);
    }
    let code = exit.lock().unwrap().unwrap_or(0);
    std::process::exit(code);
}
