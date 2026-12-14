//! The mpv picture in an egui paint callback, with the render form the spike proved: mpv draws
//! into an FBO and the callback blits it into the window. The GL thread owns the render context
//! (ADR 0009), so create and free both happen inside a callback, or in `flush` at exit.

use anyplay_player::{Core, RenderContext};
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::collections::VecDeque;
use std::ffi::{CStr, c_void};
use std::num::NonZeroU32;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};

pub type Loader = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

enum Cmd {
    /// Weak, so a core that was released before the next paint is not kept alive for it.
    Attach(Weak<Core>, u64),
    /// Frees the render context, then signals. The core is destroyed only after the signal.
    Detach(Sender<()>),
}

struct Fbo {
    fbo: glow::NativeFramebuffer,
    tex: glow::NativeTexture,
    w: i32,
    h: i32,
}

#[derive(Default)]
struct Gpu {
    rc: Option<RenderContext>,
    /// The `attach` call that the live render context answers.
    rc_id: Option<u64>,
    next_id: u64,
    pending: VecDeque<Cmd>,
    fbo: Option<Fbo>,
    /// Frame size of the file, for the readback check.
    native: (i32, i32),
    check_armed: bool,
    /// The frame number read from the burned-in cells, once a frame was read.
    check_read: Option<u32>,
}

#[derive(Clone)]
pub struct Surface {
    gpu: Arc<Mutex<Gpu>>,
    loader: Loader,
    ctx: egui::Context,
}

fn fbo_of(raw: i32) -> Option<glow::NativeFramebuffer> {
    NonZeroU32::new(raw as u32).map(glow::NativeFramebuffer)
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
    // SAFETY: GL calls on the thread that owns the context, which is current in a callback.
    unsafe {
        free_fbo(gl, slot);
        let tex = gl.create_texture().expect("create texture");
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
        let fbo = gl.create_framebuffer().expect("create framebuffer");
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

fn free_fbo(gl: &glow::Context, slot: &mut Option<Fbo>) {
    if let Some(f) = slot.take() {
        // SAFETY: as in `ensure_fbo`.
        unsafe {
            gl.delete_framebuffer(f.fbo);
            gl.delete_texture(f.tex);
        }
    }
}

/// Reads the burn-in cells and a sanity pixel from the blitted picture at `vp`. The sanity pixel
/// is the red bar of the test pattern: all cells of frame 0 are black, and so is a blank window.
fn read_burn_in(
    gl: &glow::Context,
    vp: &egui::epaint::ViewportInPixels,
    native: (i32, i32),
) -> Option<u32> {
    let (nw, nh) = native;
    let at = |nx: f32, ny: f32| -> [u8; 4] {
        let x = vp.left_px + (nx * vp.width_px as f32 / nw as f32) as i32;
        let y =
            vp.from_bottom_px + vp.height_px - (ny * vp.height_px as f32 / nh as f32) as i32 - 1;
        let mut px = [0u8; 4];
        // SAFETY: a 1x1 read into a 4-byte buffer, with the context current.
        unsafe {
            gl.read_pixels(
                x,
                y,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut px)),
            );
        }
        px
    };
    let red = at(nw as f32 * 0.08, nh as f32 * 0.8);
    if !(red[0] > 200 && red[1] < 60 && red[2] < 60) {
        return None;
    }
    Some((0..16).fold(0, |acc, i| {
        (acc << 1) | u32::from(at((i * 16 + 8) as f32, 8.0)[1] > 128)
    }))
}

impl Gpu {
    fn apply_pending(&mut self, gl: &glow::Context, loader: &Loader, ctx: &egui::Context) {
        while let Some(cmd) = self.pending.pop_front() {
            match cmd {
                Cmd::Attach(core, id) => {
                    let Some(core) = core.upgrade() else { continue };
                    let (l, c) = (loader.clone(), ctx.clone());
                    // SAFETY: the GL context is current here and outlives the render context,
                    // which `Detach` or `flush` frees on this same thread.
                    let rc = unsafe {
                        RenderContext::new_gl(
                            &core,
                            Box::new(move |n| l(n)),
                            Arc::new(move || c.request_repaint()),
                        )
                    };
                    match rc {
                        Ok(rc) => {
                            self.rc = Some(rc);
                            self.rc_id = Some(id);
                            // The session starts the load on the first poll after this.
                            ctx.request_repaint();
                        }
                        Err(e) => eprintln!("render context: {e}"),
                    }
                }
                Cmd::Detach(ack) => {
                    self.rc = None;
                    self.rc_id = None;
                    self.check_read = None;
                    free_fbo(gl, &mut self.fbo);
                    let _ = ack.send(());
                }
            }
        }
    }

    fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo) {
        let Some(rc) = self.rc.as_ref() else { return };
        // SAFETY: GL calls inside a callback, with the context current. Every binding that
        // mpv or the blit changes is put back for egui.
        unsafe {
            let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            rc.update();
            gl.disable(glow::SCISSOR_TEST);
            let vp = info.viewport_in_pixels();
            let (vw, vh) = (vp.width_px.max(1), vp.height_px.max(1));
            let f = ensure_fbo(gl, &mut self.fbo, vw, vh);
            let _ = rc.render_gl(f.0.get() as i32, vw, vh);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(f));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, fbo_of(prev_draw));
            // mpv leaves its own scissor box (the FBO size) behind, which would cut the blit.
            let clip = info.clip_rect_in_pixels();
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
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
            if self.check_armed && self.native.0 > 0 {
                // Read what the blit put in the window, so a wrong blit, scissor or offset fails the check.
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, fbo_of(prev_draw));
                self.check_read = read_burn_in(gl, &vp, self.native);
            }
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, fbo_of(prev_read));
        }
    }
}

impl Surface {
    pub fn new(ctx: egui::Context, loader: Loader) -> Self {
        Self {
            gpu: Arc::new(Mutex::new(Gpu::default())),
            loader,
            ctx,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Gpu> {
        self.gpu.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues a render context for `core` and returns its id. It exists after the next paint.
    pub fn attach(&self, core: &Arc<Core>) -> u64 {
        let mut g = self.lock();
        g.next_id += 1;
        let id = g.next_id;
        g.pending.push_back(Cmd::Attach(Arc::downgrade(core), id));
        drop(g);
        self.ctx.request_repaint();
        id
    }

    /// Queues the free of the render context. The receiver gets a message once it is freed.
    pub fn detach(&self) -> Receiver<()> {
        let (tx, rx) = channel();
        self.lock().pending.push_back(Cmd::Detach(tx));
        self.ctx.request_repaint();
        rx
    }

    /// Applies the queue now. For exit, where the GL context is current but no frame follows.
    pub fn flush(&self, gl: &glow::Context) {
        self.lock().apply_pending(gl, &self.loader, &self.ctx);
    }

    /// Native frame size of the open file, from mpv's `width` and `height`.
    pub fn set_native_size(&self, w: i32, h: i32) {
        self.lock().native = (w, h);
    }

    /// From now on a paint reads frame 0 back at native size and keeps the number it finds.
    pub fn arm_check(&self) {
        self.lock().check_armed = true;
        self.ctx.request_repaint();
    }

    /// True once the render context of this `attach` exists. mpv fails a load with `vo=libmpv`
    /// that starts before it. An older context that is still queued to free does not count.
    pub fn attached(&self, id: u64) -> bool {
        let g = self.lock();
        g.rc_id == Some(id) && !g.pending.iter().any(|c| matches!(c, Cmd::Detach(_)))
    }

    pub fn check_read(&self) -> Option<u32> {
        self.lock().check_read
    }

    /// Always added, even when nothing plays, because the queue runs inside the callback.
    /// With no render context the callback draws nothing.
    pub fn paint_callback(&self, rect: egui::Rect) -> egui::PaintCallback {
        let this = self.clone();
        egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                let mut g = this.lock();
                g.apply_pending(painter.gl(), &this.loader, &this.ctx);
                g.paint(painter.gl(), &info);
            })),
        }
    }
}
