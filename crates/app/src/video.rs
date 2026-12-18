//! The mpv picture in an egui paint callback, with the render form the spike proved: mpv draws
//! into an FBO and the callback blits it into the window. The GL thread owns the render context
//! (ADR 0009), so create and free both happen inside a callback, or in `flush` at exit.

use anyplay_player::{AlphaPass, Backdrop, Core, Look, RenderContext};
use anyplay_ui::model::{AlphaBackground, AlphaView};
use anyplay_ui::panels::alpha_view;
use anyplay_ui::theme;
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::collections::VecDeque;
use std::ffi::{CStr, c_void};
use std::num::NonZeroU32;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

pub type Loader = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

/// The largest frame the scopes bin (SPEC 7.16), so the cost is the same at HD and at 4K.
const SCOPE_MAX: (i32, i32) = (480, 270);
/// `read_pixels` waits for the GPU, so the scope read is capped at 20 a second to keep the frame
/// rate of 4K playback.
const SCOPE_READ_INTERVAL: Duration = Duration::from_millis(50);

/// The picture FBO grows in steps of this many px, so a window resize reallocates it rarely.
const FBO_STEP: i32 = 256;
/// A picture FBO larger than its step size is freed this long after the size last changed.
const FBO_SHRINK_AFTER: Duration = Duration::from_secs(1);
/// A size change this recent counts as a resize in progress, as in a fullscreen transition.
const RESIZE_SETTLE: Duration = Duration::from_millis(250);

/// `ANYPLAY_MPV_BLOCK_RENDER=1` lets mpv wait for the frame's display time, to measure against.
const BLOCK_RENDER_ENV: &str = "ANYPLAY_MPV_BLOCK_RENDER";

fn step_up(v: i32) -> i32 {
    (v.max(1) as u32).div_ceil(FBO_STEP as u32) as i32 * FBO_STEP
}

/// Decides the size of the picture FBO while the picture size changes. It only grows, in
/// `FBO_STEP` steps, and gives back the extra size once the size has held for `FBO_SHRINK_AFTER`.
#[derive(Debug, Default)]
struct FboSizer {
    size: Option<(i32, i32)>,
    changed_at: Option<Instant>,
}

impl FboSizer {
    /// The size to allocate for a picture of `w` by `h`, or `None` to keep `current`.
    fn want(
        &mut self,
        current: Option<(i32, i32)>,
        w: i32,
        h: i32,
        now: Instant,
    ) -> Option<(i32, i32)> {
        if self.size != Some((w, h)) {
            if self.size.is_some() {
                self.changed_at = Some(now);
            }
            self.size = Some((w, h));
        }
        let fit = (step_up(w), step_up(h));
        match current {
            None => Some(fit),
            Some((aw, ah)) if w > aw || h > ah => Some((aw.max(fit.0), ah.max(fit.1))),
            Some(cur) if cur != fit && self.settled_for(now, FBO_SHRINK_AFTER) => Some(fit),
            Some(_) => None,
        }
    }

    fn settled_for(&self, now: Instant, d: Duration) -> bool {
        self.changed_at
            .is_none_or(|t| now.saturating_duration_since(t) >= d)
    }

    /// The picture size changed within `RESIZE_SETTLE`.
    fn resizing(&self, now: Instant) -> bool {
        !self.settled_for(now, RESIZE_SETTLE)
    }

    /// The FBO holds extra size that a later paint frees.
    fn shrink_pending(&self, current: Option<(i32, i32)>) -> bool {
        match (self.size, current) {
            (Some((w, h)), Some(cur)) => cur != (step_up(w), step_up(h)),
            _ => false,
        }
    }
}

/// Whether a paint reads the frame for the scopes now. A read stalls the GPU, so none runs while
/// the window resizes; it waits for a later paint instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeRead {
    Skip,
    Now,
    Later,
}

fn scope_read(wanted: bool, last: Option<Instant>, resizing: bool, now: Instant) -> ScopeRead {
    if !wanted {
        ScopeRead::Skip
    } else if resizing
        || last.is_some_and(|t| now.saturating_duration_since(t) < SCOPE_READ_INTERVAL)
    {
        ScopeRead::Later
    } else {
        ScopeRead::Now
    }
}

/// The displayed frame for the scopes, reduced to at most `SCOPE_MAX`. RGB8, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeFrame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// The size that fits `SCOPE_MAX` with the picture's aspect, at least 1 by 1.
pub fn scope_size(w: i32, h: i32) -> (i32, i32) {
    let (w, h) = (w.max(1), h.max(1));
    let (mw, mh) = SCOPE_MAX;
    if w <= mw && h <= mh {
        return (w, h);
    }
    let s = f64::min(f64::from(mw) / f64::from(w), f64::from(mh) / f64::from(h));
    (
        ((f64::from(w) * s).round() as i32).clamp(1, mw),
        ((f64::from(h) * s).round() as i32).clamp(1, mh),
    )
}

/// GL rows run bottom up: the scope frame runs top down, as a picture does.
pub fn rgb_from_gl_rgba(buf: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || buf.len() < width * height * 4 {
        return None;
    }
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in (0..height).rev() {
        let line = &buf[row * width * 4..(row + 1) * width * 4];
        for px in line.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
    }
    Some(rgb)
}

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
    sizer: FboSizer,
    /// The last paint drew a new mpv frame, so the swap that followed showed it.
    swap_to_report: bool,
    /// A later paint must run to free the extra size of the picture FBO.
    shrink_repaint: bool,
    /// Frame size of the file, for the readback check.
    native: (i32, i32),
    check_armed: bool,
    /// The frame number read from the burned-in cells, once a frame was read.
    check_read: Option<u32>,
    /// Made at the first paint of a track with alpha, freed with the render context.
    pass: Option<AlphaPass>,
    /// The pass did not compile: the picture falls back to the plain blit, without asking again.
    pass_failed: bool,
    /// A scope is on screen. False means no frame is read (SPEC 7.16).
    scope_wanted: bool,
    scope_fbo: Option<Fbo>,
    /// The last frame read, until `app` takes it.
    scope_frame: Option<ScopeFrame>,
    scope_read_at: Option<Instant>,
    /// A read was held back by the interval.
    scope_deferred: bool,
}

/// True for an ffmpeg pixel format with an alpha plane, such as yuva444p12le from ProRes 4444.
pub fn pix_fmt_has_alpha(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    [
        "yuva", "gbrap", "ya", "argb", "abgr", "ayuv", "vuya", "uyva",
    ]
    .iter()
    .any(|p| n.starts_with(p))
        || n.contains("rgba")
        || n.contains("bgra")
}

/// The track that mpv shows by default is the first video track.
pub fn media_has_alpha(media: &anyplay_probe::MediaInfo) -> bool {
    media
        .tracks
        .iter()
        .find_map(|t| t.video())
        .and_then(|v| v.pix_fmt.as_deref())
        .is_some_and(pix_fmt_has_alpha)
}

/// Hardware decode can drop the alpha plane (VideoToolbox with ProRes 4444), so a track with alpha
/// decodes in software when either the setting or mpv's choice is a hardware decoder. mpv may not
/// have chosen yet when the header probe answers, so the option counts too.
pub fn needs_software(hwdec_option: Option<&str>, hwdec_current: Option<&str>) -> bool {
    let hw = |v: Option<&str>| v.is_some_and(|v| !v.is_empty() && v != "no");
    hw(hwdec_option) || hw(hwdec_current)
}

fn code_values(c: egui::Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0)
}

/// The setting as the pass draws it. The tile size is in points, so it scales with the display.
pub fn backdrop(bg: AlphaBackground, pixels_per_point: f32) -> Backdrop {
    match bg {
        AlphaBackground::Checkerboard => Backdrop::Tiles {
            light: code_values(theme::AP_ALPHA_TILE_LIGHT),
            dark: code_values(theme::AP_ALPHA_TILE_DARK),
            size: theme::ALPHA_TILE_SIZE * pixels_per_point,
        },
        AlphaBackground::Black => Backdrop::Color(code_values(theme::AP_ALPHA_BLACK)),
        AlphaBackground::White => Backdrop::Color(code_values(theme::AP_ALPHA_WHITE)),
        AlphaBackground::Gray => Backdrop::Color(code_values(theme::AP_ALPHA_GRAY)),
    }
}

/// Each place the picture goes in `area` for `view`, and how it is drawn there.
pub fn alpha_parts(
    area: egui::Rect,
    aspect: f32,
    view: AlphaView,
    bg: AlphaBackground,
    pixels_per_point: f32,
) -> Vec<(egui::Rect, Look)> {
    let fill = Look::Fill(backdrop(bg, pixels_per_point));
    let looks: &[Look] = match view {
        AlphaView::Fill => &[fill],
        AlphaView::Key => &[Look::Key],
        AlphaView::Split => &[fill, Look::Key],
    };
    alpha_view::video_rects(area, aspect, view)
        .into_iter()
        .zip(looks.iter().copied())
        .collect()
}

/// A rect in points as GL pixels: x, y from the bottom, width, height.
fn gl_rect(r: egui::Rect, pixels_per_point: f32, screen_height_px: i32) -> [i32; 4] {
    let [x0, y0, x1, y1] =
        [r.min.x, r.min.y, r.max.x, r.max.y].map(|v| (v * pixels_per_point).round() as i32);
    [x0, screen_height_px - y1, x1 - x0, y1 - y0]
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
    alloc_fbo(gl, slot, w, h)
}

/// The picture FBO at the size `sizer` picks: at least `w` by `h`, so mpv draws into its corner.
fn sized_fbo(
    gl: &glow::Context,
    slot: &mut Option<Fbo>,
    sizer: &mut FboSizer,
    w: i32,
    h: i32,
) -> glow::NativeFramebuffer {
    let current = slot.as_ref().map(|f| (f.w, f.h));
    match (sizer.want(current, w, h, Instant::now()), slot.as_ref()) {
        (None, Some(f)) => f.fbo,
        (Some((aw, ah)), _) => alloc_fbo(gl, slot, aw, ah),
        (None, None) => alloc_fbo(gl, slot, step_up(w), step_up(h)),
    }
}

fn alloc_fbo(
    gl: &glow::Context,
    slot: &mut Option<Fbo>,
    w: i32,
    h: i32,
) -> glow::NativeFramebuffer {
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
                        Ok(mut rc) => {
                            if std::env::var_os(BLOCK_RENDER_ENV).is_some() {
                                rc.set_block_for_target_time(true);
                            }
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
                    self.sizer = FboSizer::default();
                    self.swap_to_report = false;
                    if let Some(pass) = self.pass.take() {
                        pass.free(gl);
                    }
                    free_fbo(gl, &mut self.scope_fbo);
                    self.scope_frame = None;
                    self.scope_read_at = None;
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
            if std::mem::take(&mut self.swap_to_report) {
                rc.report_swap();
            }
            rc.update();
            gl.disable(glow::SCISSOR_TEST);
            let vp = info.viewport_in_pixels();
            let (vw, vh) = (vp.width_px.max(1), vp.height_px.max(1));
            let f = sized_fbo(gl, &mut self.fbo, &mut self.sizer, vw, vh);
            self.shrink_repaint = self
                .sizer
                .shrink_pending(self.fbo.as_ref().map(|f| (f.w, f.h)));
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
            gl.viewport(0, 0, vw, vh);
            self.swap_to_report = rc.render_gl(f.0.get() as i32, vw, vh).is_ok();
            self.read_scope(gl, f, vw, vh);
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

impl Gpu {
    /// Reduces the frame that mpv just drew into `src` and reads it back for the scopes. Leaves
    /// the read and draw bindings for the caller to set.
    fn read_scope(&mut self, gl: &glow::Context, src: glow::NativeFramebuffer, w: i32, h: i32) {
        let resizing = self.sizer.resizing(Instant::now());
        match scope_read(
            self.scope_wanted,
            self.scope_read_at,
            resizing,
            Instant::now(),
        ) {
            ScopeRead::Skip => return,
            ScopeRead::Later => {
                // A paused frame may have changed since the last read, so a later paint reads it.
                self.scope_deferred = true;
                return;
            }
            ScopeRead::Now => {}
        }
        let (sw, sh) = scope_size(w, h);
        let dst = ensure_fbo(gl, &mut self.scope_fbo, sw, sh);
        let mut buf = vec![0u8; sw as usize * sh as usize * 4];
        // SAFETY: GL calls on the thread that owns the context, with the scissor test off. The
        // read fills a buffer of exactly `sw * sh` RGBA pixels.
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(src));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(dst));
            gl.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                sw,
                sh,
                glow::COLOR_BUFFER_BIT,
                glow::LINEAR,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(dst));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            gl.read_pixels(
                0,
                0,
                sw,
                sh,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
        }
        self.scope_read_at = Some(Instant::now());
        self.scope_frame = rgb_from_gl_rgba(&buf, sw as usize, sh as usize).map(|rgb| ScopeFrame {
            width: sw as usize,
            height: sh as usize,
            rgb,
        });
    }

    fn repaint_for_scope(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.scope_deferred) {
            ctx.request_repaint_after(SCOPE_READ_INTERVAL);
        }
        if std::mem::take(&mut self.shrink_repaint) {
            ctx.request_repaint_after(FBO_SHRINK_AFTER);
        }
    }

    /// A track with alpha: mpv draws once into the FBO at the size of one part, then the pass
    /// draws it into each part, as the fill over the backdrop or as the key.
    fn paint_alpha(
        &mut self,
        gl: &glow::Context,
        info: &egui::PaintCallbackInfo,
        parts: &[(egui::Rect, Look)],
    ) {
        if self.rc.is_none() || parts.is_empty() {
            return;
        }
        if self.pass.is_none() && !self.pass_failed {
            match AlphaPass::new(gl) {
                Ok(p) => self.pass = Some(p),
                Err(e) => {
                    eprintln!("{e}");
                    self.pass_failed = true;
                }
            }
        }
        let screen_h = info.screen_size_px[1] as i32;
        let dsts: Vec<([i32; 4], Look)> = parts
            .iter()
            .map(|(r, look)| (gl_rect(*r, info.pixels_per_point, screen_h), *look))
            .collect();
        let (w, h) = (dsts[0].0[2].max(1), dsts[0].0[3].max(1));
        let Some(rc) = self.rc.as_ref() else { return };
        // SAFETY: as in `paint`.
        unsafe {
            let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            rc.update();
            gl.disable(glow::SCISSOR_TEST);
            // The pass samples the whole texture, so this FBO is the exact size.
            self.sizer = FboSizer::default();
            let f = ensure_fbo(gl, &mut self.fbo, w, h);
            let _ = rc.render_gl(f.0.get() as i32, w, h);
            self.read_scope(gl, f, w, h);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, fbo_of(prev_draw));
            let clip = info.clip_rect_in_pixels();
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
            );
            gl.enable(glow::SCISSOR_TEST);
            let tex = self.fbo.as_ref().map(|f| f.tex);
            match (&self.pass, tex) {
                (Some(pass), Some(tex)) => {
                    for (dst, look) in dsts {
                        pass.draw(gl, tex, dst, look);
                    }
                }
                // No pass: the plain picture, as mpv drew it, in the first part.
                _ => {
                    let [x, y, dw, dh] = dsts[0].0;
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(f));
                    gl.blit_framebuffer(
                        0,
                        0,
                        w,
                        h,
                        x,
                        y,
                        x + dw,
                        y + dh,
                        glow::COLOR_BUFFER_BIT,
                        glow::LINEAR,
                    );
                }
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

    /// While false, no paint reads a frame for the scopes, and the last one is dropped.
    pub fn set_scopes_wanted(&self, wanted: bool) {
        let mut g = self.lock();
        if g.scope_wanted != wanted {
            g.scope_wanted = wanted;
            g.scope_frame = None;
            g.scope_read_at = None;
            if wanted {
                self.ctx.request_repaint();
            }
        }
    }

    /// The frame read since the last call, if any.
    pub fn take_scope_frame(&self) -> Option<ScopeFrame> {
        self.lock().scope_frame.take()
    }

    /// The paint callback for a track with alpha, over the whole picture `area`. `parts` come from
    /// `alpha_parts`.
    pub fn alpha_callback(
        &self,
        area: egui::Rect,
        parts: Vec<(egui::Rect, Look)>,
    ) -> egui::PaintCallback {
        let this = self.clone();
        egui::PaintCallback {
            rect: area,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                let mut g = this.lock();
                g.apply_pending(painter.gl(), &this.loader, &this.ctx);
                g.paint_alpha(painter.gl(), &info, &parts);
                g.repaint_for_scope(&this.ctx);
            })),
        }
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
                g.repaint_for_scope(&this.ctx);
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2, vec2};

    #[test]
    fn pix_fmt_alpha_names() {
        for f in [
            "yuva444p12le",
            "yuva444p10le",
            "yuva420p",
            "gbrap12le",
            "rgba",
            "bgra",
            "argb",
            "abgr",
            "rgba64le",
            "ya8",
            "ayuv64le",
            "vuya",
            " YUVA422P ",
        ] {
            assert!(pix_fmt_has_alpha(f), "{f}");
        }
        for f in [
            "yuv422p10le",
            "yuv420p",
            "yuvj420p",
            "gbrp10le",
            "rgb24",
            "rgb0",
            "0rgb",
            "bgr0",
            "x2rgb10le",
            "nv12",
            "p010le",
            "gray",
            "vuyx",
            "",
        ] {
            assert!(!pix_fmt_has_alpha(f), "{f}");
        }
    }

    #[test]
    fn alpha_track_needs_software_for_any_hardware_decoder() {
        assert!(!needs_software(Some("no"), Some("no")));
        assert!(!needs_software(None, None));
        assert!(!needs_software(Some("no"), Some("")));
        assert!(
            needs_software(Some("auto-copy"), Some("no")),
            "mpv may not have chosen yet"
        );
        assert!(needs_software(Some("auto-copy"), None));
        assert!(needs_software(Some("no"), Some("videotoolbox-copy")));
    }

    #[test]
    fn alpha_parts_follow_view_and_backdrop() {
        let area = Rect::from_min_size(pos2(0.0, 56.0), vec2(960.0, 700.0));
        let tiles = backdrop(AlphaBackground::Checkerboard, 2.0);
        assert_eq!(
            tiles,
            Backdrop::Tiles {
                light: code_values(theme::AP_ALPHA_TILE_LIGHT),
                dark: code_values(theme::AP_ALPHA_TILE_DARK),
                size: 32.0,
            },
            "tile size is in points"
        );
        assert_eq!(
            backdrop(AlphaBackground::Black, 1.0),
            Backdrop::Color([0.0; 3])
        );
        assert_eq!(
            backdrop(AlphaBackground::White, 1.0),
            Backdrop::Color([1.0; 3])
        );
        assert_eq!(
            backdrop(AlphaBackground::Gray, 1.0),
            Backdrop::Color([128.0 / 255.0; 3])
        );

        let fill = alpha_parts(
            area,
            16.0 / 9.0,
            AlphaView::Fill,
            AlphaBackground::White,
            1.0,
        );
        assert_eq!(fill.len(), 1);
        assert_eq!(fill[0].1, Look::Fill(Backdrop::Color([1.0; 3])));
        let key = alpha_parts(
            area,
            16.0 / 9.0,
            AlphaView::Key,
            AlphaBackground::White,
            1.0,
        );
        assert_eq!(key, [(fill[0].0, Look::Key)]);
        let split = alpha_parts(
            area,
            16.0 / 9.0,
            AlphaView::Split,
            AlphaBackground::Black,
            1.0,
        );
        let rects = alpha_view::video_rects(area, 16.0 / 9.0, AlphaView::Split);
        assert_eq!(
            split,
            [
                (rects[0], Look::Fill(Backdrop::Color([0.0; 3]))),
                (rects[1], Look::Key)
            ]
        );
    }

    #[test]
    fn gl_rect_counts_rows_from_the_bottom() {
        let r = Rect::from_min_max(pos2(10.0, 20.0), pos2(110.0, 70.0));
        // 2 px per point on a 400 px high screen: rows 40 to 140 from the top are 260 to 360 from the bottom.
        assert_eq!(gl_rect(r, 2.0, 400), [20, 260, 200, 100]);
    }

    fn ms(base: Instant, n: u64) -> Instant {
        base + Duration::from_millis(n)
    }

    #[test]
    fn fbo_grows_in_steps() {
        let t0 = Instant::now();
        let mut s = FboSizer::default();
        assert_eq!(s.want(None, 1440, 810, t0), Some((1536, 1024)));
        let mut cur = (1536, 1024);
        // A fullscreen transition: the size grows a little on each frame to 3456 x 2234.
        let mut allocs = 0;
        for i in 1..=30 {
            let (w, h) = (1440 + i * 2016 / 30, 810 + i * 1424 / 30);
            if let Some(n) = s.want(Some(cur), w, h, ms(t0, i as u64 * 16)) {
                assert!(n.0 >= w && n.1 >= h, "{n:?} holds {w}x{h}");
                assert_eq!((n.0 % FBO_STEP, n.1 % FBO_STEP), (0, 0), "{n:?}");
                assert!(n.0 >= cur.0 && n.1 >= cur.1, "only grows");
                cur = n;
                allocs += 1;
            }
        }
        assert_eq!(cur, (3584, 2304));
        // At most one for each 256 px step on each axis (8 and 5 here), not one a frame.
        assert!(allocs <= 13, "{allocs} allocations in 30 frames");
        // A size inside the FBO needs nothing new.
        assert_eq!(s.want(Some(cur), 3456, 2234, ms(t0, 600)), None);
        assert_eq!(step_up(0), FBO_STEP);
        assert_eq!(step_up(256), 256);
        assert_eq!(step_up(257), 512);
    }

    #[test]
    fn fbo_does_not_reallocate_while_shrinking() {
        let t0 = Instant::now();
        let mut s = FboSizer::default();
        let cur = s.want(None, 3456, 2234, t0).unwrap();
        // Leaving fullscreen: the size falls on each frame, and the FBO stays.
        for i in 1..=30u64 {
            let (w, h) = (3456 - i as i32 * 67, 2234 - i as i32 * 47);
            assert_eq!(s.want(Some(cur), w, h, ms(t0, i * 16)), None, "frame {i}");
            assert!(s.resizing(ms(t0, i * 16)));
        }
        let end = ms(t0, 30 * 16);
        assert!(s.shrink_pending(Some(cur)));
        // Still none just before the size has held for a second.
        assert_eq!(s.want(Some(cur), 1446, 824, ms(t0, 30 * 16 + 999)), None);
        // Then the extra size is given back, once.
        let small = s
            .want(Some(cur), 1446, 824, end + FBO_SHRINK_AFTER)
            .unwrap();
        assert_eq!(small, (1536, 1024));
        assert!(!s.shrink_pending(Some(small)));
        assert_eq!(
            s.want(Some(small), 1446, 824, end + 2 * FBO_SHRINK_AFTER),
            None
        );
    }

    #[test]
    fn scope_read_skips_while_resizing() {
        let t0 = Instant::now();
        let mut s = FboSizer::default();
        s.want(None, 1440, 810, t0);
        assert!(!s.resizing(t0), "the first size is not a resize");
        assert_eq!(scope_read(true, None, s.resizing(t0), t0), ScopeRead::Now);
        s.want(Some((1536, 1024)), 1500, 850, ms(t0, 100));
        let during = ms(t0, 200);
        assert!(s.resizing(during));
        assert_eq!(
            scope_read(true, None, s.resizing(during), during),
            ScopeRead::Later
        );
        // Once the size holds, the read runs again.
        let after = ms(t0, 100) + RESIZE_SETTLE;
        assert_eq!(
            scope_read(true, None, s.resizing(after), after),
            ScopeRead::Now
        );
        // The interval still holds, and no scope on screen reads nothing.
        assert_eq!(
            scope_read(true, Some(ms(after, 0)), false, ms(after, 10)),
            ScopeRead::Later
        );
        assert_eq!(
            scope_read(true, Some(after), false, ms(after, 50)),
            ScopeRead::Now
        );
        assert_eq!(scope_read(false, None, true, after), ScopeRead::Skip);
    }
}
