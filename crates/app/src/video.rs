//! The mpv picture in an egui paint callback, with the render form the spike proved: mpv draws
//! into an FBO and the callback blits it into the window. The GL thread owns the render context
//! (ADR 0009), so create and free both happen inside a callback, or in `flush` at exit.

use anyplay_player::options::ring_slots;
use anyplay_player::{
    AidLook, AidPass, AlphaPass, Backdrop, Core, Look, RenderContext, RingLink, Screen,
};
use anyplay_scopes::{Aids, Band, Matrix};
use anyplay_ui::model::{AlphaBackground, AlphaView};
use anyplay_ui::panels::alpha_view;
use anyplay_ui::panels::view_aids;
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

/// Whether a paint reads the frame for the scopes now. Only a frame that mpv drew since the
/// last read is read. A read stalls the GPU, so none runs while the window resizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeRead {
    Skip,
    Now,
    Later,
}

fn scope_read(
    wanted: bool,
    fresh: bool,
    last: Option<Instant>,
    resizing: bool,
    now: Instant,
) -> ScopeRead {
    if !wanted || !fresh {
        ScopeRead::Skip
    } else if resizing
        || last.is_some_and(|t| now.saturating_duration_since(t) < SCOPE_READ_INTERVAL)
    {
        ScopeRead::Later
    } else {
        ScopeRead::Now
    }
}

/// Decides if a paint asks mpv to draw. Otherwise the blit shows the FBO from the last draw, so
/// hover, meter and timer repaints cost no mpv render.
#[derive(Debug, Default)]
struct RenderGate {
    /// The FBO (allocation serial) and size of the last draw.
    drawn: Option<(u64, i32, i32)>,
    forced: bool,
}

impl RenderGate {
    /// True for a new mpv frame, a new or resized target, or a forced redraw.
    fn decide(&mut self, new_frame: bool, fbo: u64, w: i32, h: i32) -> bool {
        let target = Some((fbo, w, h));
        let draw = new_frame || std::mem::take(&mut self.forced) || self.drawn != target;
        if draw {
            self.drawn = target;
        }
        draw
    }
}

/// The GL calls of the scope read, so a fast test can count them without a GPU.
trait PackTarget {
    type Buf: Copy;
    type Fence: Copy;
    /// A pixel pack buffer of `bytes`.
    fn create(&mut self, bytes: usize) -> Option<Self::Buf>;
    fn delete(&mut self, buf: Self::Buf);
    /// Starts the read of `w` by `h` RGBA pixels of the bound read framebuffer into `buf`.
    fn start(&mut self, buf: Self::Buf, w: i32, h: i32) -> Option<Self::Fence>;
    fn ready(&mut self, fence: Self::Fence) -> bool;
    fn copy_out(&mut self, buf: Self::Buf, out: &mut [u8]);
    fn delete_fence(&mut self, fence: Self::Fence);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartRead {
    Started,
    /// Both buffers still wait for the GPU.
    Busy,
    /// The GL has no pixel buffer or fence for it.
    Failed,
}

struct PackSlot<B, F> {
    buf: B,
    bytes: usize,
    /// The read in flight: its fence, size and order.
    read: Option<(F, i32, i32, u64)>,
}

/// Reads the scope frame through two pixel buffers in turn: a paint starts the read of this
/// frame and a later paint maps the one that finished, so `read_pixels` never waits for the GPU.
struct ScopeReader<B, F> {
    slots: [Option<PackSlot<B, F>>; 2],
    next: usize,
    reads: u64,
    /// The mapped bytes, kept between reads.
    staging: Vec<u8>,
}

impl<B, F> Default for ScopeReader<B, F> {
    fn default() -> Self {
        ScopeReader {
            slots: [None, None],
            next: 0,
            reads: 0,
            staging: Vec::new(),
        }
    }
}

impl<B: Copy, F: Copy> ScopeReader<B, F> {
    fn in_flight(&self) -> bool {
        self.slots.iter().flatten().any(|s| s.read.is_some())
    }

    fn start<P: PackTarget<Buf = B, Fence = F>>(&mut self, p: &mut P, w: i32, h: i32) -> StartRead {
        let need = w.max(1) as usize * h.max(1) as usize * 4;
        let i = self.next;
        if self.slots[i].as_ref().is_some_and(|s| s.read.is_some()) {
            return StartRead::Busy;
        }
        if self.slots[i].as_ref().is_none_or(|s| s.bytes < need) {
            if let Some(old) = self.slots[i].take() {
                p.delete(old.buf);
            }
            let Some(buf) = p.create(need) else {
                return StartRead::Failed;
            };
            self.slots[i] = Some(PackSlot {
                buf,
                bytes: need,
                read: None,
            });
        }
        let Some(slot) = self.slots[i].as_mut() else {
            return StartRead::Failed;
        };
        let Some(fence) = p.start(slot.buf, w, h) else {
            return StartRead::Failed;
        };
        self.reads += 1;
        slot.read = Some((fence, w, h, self.reads));
        self.next = 1 - i;
        StartRead::Started
    }

    /// Maps the reads that finished, oldest first, and returns the newest frame.
    fn poll<P: PackTarget<Buf = B, Fence = F>>(&mut self, p: &mut P) -> Option<ScopeFrame> {
        let mut order: Vec<usize> = (0..2)
            .filter(|&i| self.slots[i].as_ref().is_some_and(|s| s.read.is_some()))
            .collect();
        order.sort_by_key(|&i| self.slots[i].as_ref().and_then(|s| s.read).map(|r| r.3));
        let mut out = None;
        for i in order {
            let Some(slot) = self.slots[i].as_mut() else {
                continue;
            };
            let Some((fence, w, h, _)) = slot.read else {
                continue;
            };
            if !p.ready(fence) {
                break;
            }
            let n = w as usize * h as usize * 4;
            self.staging.resize(n, 0);
            p.copy_out(slot.buf, &mut self.staging[..n]);
            p.delete_fence(fence);
            slot.read = None;
            out = rgb_from_gl_rgba(&self.staging, w as usize, h as usize).map(|rgb| ScopeFrame {
                width: w as usize,
                height: h as usize,
                rgb,
            });
        }
        out
    }

    fn free<P: PackTarget<Buf = B, Fence = F>>(&mut self, p: &mut P) {
        for slot in self.slots.iter_mut().filter_map(Option::take) {
            if let Some((fence, ..)) = slot.read {
                p.delete_fence(fence);
            }
            p.delete(slot.buf);
        }
        self.next = 0;
    }
}

/// The blocking read of the bound read framebuffer, for a GL with no pixel buffers or fences.
fn read_now(gl: &glow::Context, w: i32, h: i32) -> Option<ScopeFrame> {
    let mut buf = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: GL calls with the context current; the read fills exactly `w * h` RGBA pixels.
    unsafe {
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
        gl.read_pixels(
            0,
            0,
            w,
            h,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut buf)),
        );
    }
    rgb_from_gl_rgba(&buf, w as usize, h as usize).map(|rgb| ScopeFrame {
        width: w as usize,
        height: h as usize,
        rgb,
    })
}

/// glow panics when it calls a function that the driver does not have, so ask before the first.
fn has_fences(major: u32, minor: u32, embedded: bool, arb_sync: bool) -> bool {
    let core = if embedded { (3, 0) } else { (3, 2) };
    (major, minor) >= core || arb_sync
}

struct GlPack<'a>(&'a glow::Context);

/// A GL fence. It is only made, waited on and freed on the GL thread; `Gpu` moves between
/// threads only inside its mutex.
#[derive(Clone, Copy, Debug)]
struct GlFence(glow::NativeFence);

// SAFETY: see `GlFence`. The pointer is never used off the thread that owns the GL context.
unsafe impl Send for GlFence {}

impl PackTarget for GlPack<'_> {
    type Buf = glow::NativeBuffer;
    type Fence = GlFence;

    // SAFETY for each method: GL calls on the thread that owns the context, which is current in
    // a paint callback. Each leaves no pixel pack buffer bound, as egui expects.
    fn create(&mut self, bytes: usize) -> Option<Self::Buf> {
        unsafe {
            let buf = self.0.create_buffer().ok()?;
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buf));
            self.0
                .buffer_data_size(glow::PIXEL_PACK_BUFFER, bytes as i32, glow::STREAM_READ);
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            Some(buf)
        }
    }

    fn delete(&mut self, buf: Self::Buf) {
        unsafe { self.0.delete_buffer(buf) }
    }

    fn start(&mut self, buf: Self::Buf, w: i32, h: i32) -> Option<Self::Fence> {
        let v = self.0.version();
        let arb = self.0.supported_extensions().contains("GL_ARB_sync");
        if !has_fences(v.major, v.minor, v.is_embedded, arb) {
            return None;
        }
        unsafe {
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buf));
            self.0.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            self.0.read_pixels(
                0,
                0,
                w,
                h,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::BufferOffset(0),
            );
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            self.0
                .fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0)
                .ok()
                .map(GlFence)
        }
    }

    fn ready(&mut self, fence: Self::Fence) -> bool {
        let r = unsafe { self.0.client_wait_sync(fence.0, 0, 0) };
        r == glow::ALREADY_SIGNALED || r == glow::CONDITION_SATISFIED
    }

    fn copy_out(&mut self, buf: Self::Buf, out: &mut [u8]) {
        unsafe {
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buf));
            self.0.get_buffer_sub_data(glow::PIXEL_PACK_BUFFER, 0, out);
            self.0.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        }
    }

    fn delete_fence(&mut self, fence: Self::Fence) {
        unsafe { self.0.delete_sync(fence.0) }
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
    /// Moves on each allocation. A driver often hands back the GL name it just freed, so the
    /// name alone does not tell a new, empty FBO from the one mpv drew into.
    serial: u64,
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
    aids: Option<AidLook>,
    aid_pass: Option<AidPass>,
    aid_failed: bool,
    /// mpv scales the picture by this inside its target.
    aid_zoom: f32,
    aid_fbo: Option<Fbo>,
    /// A scope is on screen. False means no frame is read (SPEC 7.16).
    scope_wanted: bool,
    scope_fbo: Option<Fbo>,
    /// The last frame read, until `app` takes it.
    scope_frame: Option<ScopeFrame>,
    scope_read_at: Option<Instant>,
    /// A read was held back by the interval.
    scope_deferred: bool,
    gate: RenderGate,
    /// mpv drew into the FBO since the last scope read.
    scope_fresh: bool,
    reader: ScopeReader<glow::NativeBuffer, GlFence>,
    /// A scope read waits for the GPU, so a later paint maps it.
    scope_mapping: bool,
    /// mpv renders and scope reads since `counted_since`, for `--trace`.
    renders: u64,
    scope_reads: u64,
    counted_since: Option<Instant>,
    ring: Ring,
}

/// The textures of a backward play from kept pictures (`anyplay_player::gop_ring`).
#[derive(Default)]
struct Ring {
    link: RingLink,
    /// The core of the render context: a copy steps it to its next frame.
    core: Weak<Core>,
    /// mpv draws here while the ring is on, so the picture on screen does not follow it.
    capture: Option<Fbo>,
    gate: RenderGate,
    slots: Vec<Option<Fbo>>,
    /// The slot that the picture FBO holds.
    shown: Option<usize>,
    /// The part of the picture FBO in use, and what the last paint showed.
    used: (i32, i32),
    screen: Screen,
}

impl Ring {
    fn bytes(&self) -> u64 {
        let fbos = self.slots.iter().flatten().chain(&self.capture);
        fbos.map(|f| 4 * f.w as u64 * f.h as u64).sum()
    }

    fn free(&mut self, gl: &glow::Context) {
        free_fbo(gl, &mut self.capture);
        for mut slot in self.slots.drain(..) {
            free_fbo(gl, &mut slot);
        }
        self.gate = RenderGate::default();
        self.shown = None;
    }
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
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *slot = Some(Fbo {
            fbo,
            serial,
            tex,
            w,
            h,
        });
        fbo
    }
}

/// Copies a whole picture, scaled when the sizes differ. Leaves both framebuffer bindings for the
/// caller to set.
fn copy_fbo(
    gl: &glow::Context,
    from: (glow::NativeFramebuffer, i32, i32),
    to: (glow::NativeFramebuffer, i32, i32),
) {
    let scaled = (from.1, from.2) != (to.1, to.2);
    let filter = if scaled { glow::LINEAR } else { glow::NEAREST };
    // SAFETY: called from a paint callback with the scissor test off; both framebuffers are
    // complete and at least this size.
    unsafe {
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(from.0));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to.0));
        gl.blit_framebuffer(
            0,
            0,
            from.1,
            from.2,
            0,
            0,
            to.1,
            to.2,
            glow::COLOR_BUFFER_BIT,
            filter,
        );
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

/// What the view aid pass draws for `aids` on a picture of `matrix`. `None` when both are off.
pub fn aid_look(aids: Aids, matrix: Matrix) -> Option<AidLook> {
    aids.any().then(|| AidLook {
        luma: matrix.weights(),
        bands: aids.false_color.then(|| {
            Band::ALL.map(|b| {
                let (from, to) = b.ire();
                (
                    from / 100.0,
                    to.min(1000.0) / 100.0,
                    code_values(view_aids::false_color(b)),
                )
            })
        }),
        peaking: aids.peaking.then(|| {
            (
                aids.sensitivity.threshold(),
                code_values(view_aids::peak_color(aids.color)),
            )
        }),
    })
}

impl Gpu {
    /// The picture with the view aids, when one is on, else the source itself. `used` is the part
    /// of the picture FBO that mpv drew. The scopes read before this, from the source.
    fn aided(
        &mut self,
        gl: &glow::Context,
        used: (i32, i32),
    ) -> Option<(glow::NativeFramebuffer, glow::NativeTexture)> {
        let src = self.fbo.as_ref()?;
        let (fbo, tex, size) = (src.fbo, src.tex, (src.w, src.h));
        let Some(look) = self.aids else {
            free_fbo(gl, &mut self.aid_fbo);
            return Some((fbo, tex));
        };
        if self.aid_pass.is_none() && !self.aid_failed {
            match AidPass::new(gl) {
                Ok(p) => self.aid_pass = Some(p),
                Err(e) => {
                    eprintln!("{e}");
                    self.aid_failed = true;
                }
            }
        }
        let Some(pass) = self.aid_pass.as_ref() else {
            return Some((fbo, tex));
        };
        let out = ensure_fbo(gl, &mut self.aid_fbo, used.0, used.1);
        // SAFETY: GL calls inside a callback, with the context current. The caller binds its
        // framebuffers again.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(out));
        }
        let step = anyplay_player::source_step(used, self.native, self.aid_zoom);
        pass.draw(gl, tex, size, used, &look, step);
        self.aid_fbo.as_ref().map(|f| (f.fbo, f.tex))
    }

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
                            self.ring.core = Arc::downgrade(&core);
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
                    if let Some(pass) = self.pass.take() {
                        pass.free(gl);
                    }
                    if let Some(pass) = self.aid_pass.take() {
                        pass.free(gl);
                    }
                    free_fbo(gl, &mut self.aid_fbo);
                    free_fbo(gl, &mut self.scope_fbo);
                    self.ring.free(gl);
                    self.ring.core = Weak::new();
                    self.reader.free(&mut GlPack(gl));
                    self.gate = RenderGate::default();
                    self.scope_fresh = false;
                    self.scope_frame = None;
                    self.scope_read_at = None;
                    let _ = ack.send(());
                }
            }
        }
    }

    /// Puts the picture for this paint into the picture FBO, at `w` by `h`. `exact` makes the FBO
    /// that size and not larger. The scissor test is off. Leaves the framebuffer bindings for the
    /// caller to set.
    fn picture(
        &mut self,
        gl: &glow::Context,
        w: i32,
        h: i32,
        exact: bool,
    ) -> glow::NativeFramebuffer {
        self.ring.link.set_picture((w, h), ring_slots(w, h));
        let screen = self.ring.link.screen();
        // mpv's frame is not the picture on screen now, so a new size takes the old picture.
        let old = if screen != Screen::Mpv && self.ring.used != (w, h) {
            self.fbo.take()
        } else {
            None
        };
        let f = if exact {
            self.sizer = FboSizer::default();
            ensure_fbo(gl, &mut self.fbo, w, h)
        } else {
            sized_fbo(gl, &mut self.fbo, &mut self.sizer, w, h)
        };
        if old.is_some() {
            let (ow, oh) = self.ring.used;
            let mut old = old;
            if let Some(o) = &old {
                copy_fbo(gl, (o.fbo, ow, oh), (f, w, h));
            }
            free_fbo(gl, &mut old);
        }
        self.ring.used = (w, h);
        if let Some(rc) = self.rc.take() {
            self.draw(gl, &rc, screen, (f, w, h));
            self.rc = Some(rc);
        }
        self.ring.screen = screen;
        f
    }

    fn draw(
        &mut self,
        gl: &glow::Context,
        rc: &RenderContext,
        screen: Screen,
        picture: (glow::NativeFramebuffer, i32, i32),
    ) {
        let (f, w, h) = picture;
        let due = rc.update();
        // mpv draws the old frame again around a frame step, which must not pass for the new one.
        let new_picture = due && !rc.next_is_redraw();
        if screen != Screen::Kept {
            self.ring.free(gl);
        }
        match screen {
            Screen::Mpv => {
                // What the picture FBO holds is from the ring, and mpv may have no newer frame.
                self.gate.forced |= self.ring.screen != Screen::Mpv;
                let serial = self.fbo.as_ref().map_or(0, |f| f.serial);
                if self.gate.decide(due, serial, w, h) {
                    // SAFETY: inside the paint callback that called this.
                    unsafe {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
                        gl.viewport(0, 0, w, h);
                    }
                    let _ = rc.render_gl(f.0.get() as i32, w, h);
                    self.drew();
                }
                self.ring.link.painted(new_picture);
            }
            Screen::Hold => {
                if due {
                    let _ = rc.skip();
                }
                self.ring.link.painted(new_picture);
            }
            Screen::Kept => self.draw_kept(gl, rc, (due, new_picture), picture),
        }
    }

    /// mpv draws next to the picture on screen. The copy that the transport asks for is kept, and
    /// the one that it picks goes on screen.
    fn draw_kept(
        &mut self,
        gl: &glow::Context,
        rc: &RenderContext,
        (due, new_picture): (bool, bool),
        picture: (glow::NativeFramebuffer, i32, i32),
    ) {
        let (_, w, h) = picture;
        let ring = &mut self.ring;
        let capture = ensure_fbo(gl, &mut ring.capture, w, h);
        let serial = ring.capture.as_ref().map_or(0, |f| f.serial);
        if ring.gate.decide(due, serial, w, h) {
            // SAFETY: inside the paint callback that called this.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(capture));
                gl.viewport(0, 0, w, h);
            }
            let _ = rc.render_gl(capture.0.get() as i32, w, h);
        }
        if let Some(i) = ring.link.painted(new_picture) {
            if ring.slots.len() <= i {
                ring.slots.resize_with(i + 1, || None);
            }
            let slot = ensure_fbo(gl, &mut ring.slots[i], w, h);
            copy_fbo(gl, (capture, w, h), (slot, w, h));
            if let Some(core) = ring.core.upgrade() {
                let _ = ring.link.copied(&*core);
            }
            if ring.shown == Some(i) {
                ring.shown = None;
            }
        }
        let show = ring.link.shown();
        if let Some(i) = show
            && show != ring.shown
            && let Some(Some(slot)) = ring.slots.get(i)
        {
            copy_fbo(gl, (slot.fbo, slot.w, slot.h), picture);
            ring.shown = show;
            // The scopes read it, and `--trace` counts pictures on screen, not decoded ones.
            self.drew();
        }
    }

    fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo) {
        if self.rc.is_none() {
            return;
        }
        // SAFETY: GL calls inside a callback, with the context current. Every binding that
        // mpv or the blit changes is put back for egui.
        unsafe {
            let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            let vp = info.viewport_in_pixels();
            let (vw, vh) = (vp.width_px.max(1), vp.height_px.max(1));
            let f = self.picture(gl, vw, vh, false);
            self.shrink_repaint = self
                .sizer
                .shrink_pending(self.fbo.as_ref().map(|f| (f.w, f.h)));
            self.read_scope(gl, f, vw, vh);
            let shown = self.aided(gl, (vw, vh)).map_or(f, |(fbo, _)| fbo);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(shown));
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
    fn drew(&mut self) {
        self.renders += 1;
        self.scope_fresh = true;
    }

    /// Reduces the frame that mpv drew into `src` and starts its read for the scopes; maps a read
    /// that finished. Leaves the read and draw bindings for the caller to set.
    fn read_scope(&mut self, gl: &glow::Context, src: glow::NativeFramebuffer, w: i32, h: i32) {
        let now = Instant::now();
        let mut pack = GlPack(gl);
        if let Some(frame) = self.reader.poll(&mut pack)
            && self.scope_wanted
        {
            self.scope_frame = Some(frame);
        }
        let read = scope_read(
            self.scope_wanted,
            self.scope_fresh,
            self.scope_read_at,
            self.sizer.resizing(now),
            now,
        );
        match read {
            ScopeRead::Skip => {}
            // The frame stays fresh, so a later paint reads it.
            ScopeRead::Later => self.scope_deferred = true,
            ScopeRead::Now => {
                let (sw, sh) = scope_size(w, h);
                let dst = ensure_fbo(gl, &mut self.scope_fbo, sw, sh);
                // SAFETY: GL calls on the thread that owns the context, with the scissor test off.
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
                }
                let started = match self.reader.start(&mut pack, sw, sh) {
                    StartRead::Started => true,
                    StartRead::Busy => false,
                    StartRead::Failed => {
                        self.scope_frame = read_now(gl, sw, sh);
                        true
                    }
                };
                if started {
                    self.scope_fresh = false;
                    self.scope_read_at = Some(now);
                    self.scope_reads += 1;
                } else {
                    self.scope_deferred = true;
                }
            }
        }
        self.scope_mapping = self.reader.in_flight();
    }

    /// Renders and scope reads since the last call, once a second has passed.
    fn take_counts(&mut self, now: Instant) -> Option<(u64, u64)> {
        let since = *self.counted_since.get_or_insert(now);
        if now.saturating_duration_since(since) < Duration::from_secs(1) {
            return None;
        }
        self.counted_since = Some(now);
        Some((
            std::mem::take(&mut self.renders),
            std::mem::take(&mut self.scope_reads),
        ))
    }

    fn repaint_later(&mut self, ctx: &egui::Context) {
        match self.ring.link.screen() {
            Screen::Mpv => {}
            // The seek has landed or lands soon, and mpv wakes the window only once for it.
            Screen::Hold => ctx.request_repaint_after(Duration::from_millis(16)),
            // Each paint can take one picture of the chunk, and takes none while mpv decodes.
            Screen::Kept => ctx.request_repaint_after(Duration::from_millis(8)),
        }
        if std::mem::take(&mut self.scope_deferred) {
            ctx.request_repaint_after(SCOPE_READ_INTERVAL);
        }
        if std::mem::take(&mut self.shrink_repaint) {
            ctx.request_repaint_after(FBO_SHRINK_AFTER);
        }
        if std::mem::take(&mut self.scope_mapping) {
            // One frame later the GPU has the pixels, and that paint maps them.
            ctx.request_repaint_after(Duration::from_millis(16));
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
        // SAFETY: as in `paint`.
        unsafe {
            let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            // The pass samples the whole texture, so this FBO is the exact size.
            let f = self.picture(gl, w, h, true);
            self.read_scope(gl, f, w, h);
            let (shown, tex) = match self.aided(gl, (w, h)) {
                Some((fbo, tex)) => (fbo, Some(tex)),
                None => (f, None),
            };
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, fbo_of(prev_draw));
            let clip = info.clip_rect_in_pixels();
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
            );
            gl.enable(glow::SCISSOR_TEST);
            match (&self.pass, tex) {
                (Some(pass), Some(tex)) => {
                    for (dst, look) in dsts {
                        pass.draw(gl, tex, dst, look);
                    }
                }
                // No pass: the plain picture, as mpv drew it, in the first part.
                _ => {
                    let [x, y, dw, dh] = dsts[0].0;
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(shown));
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

    /// Something waits for a paint: a render context to make or free, or the textures of a ring.
    pub fn has_pending(&self) -> bool {
        let g = self.lock();
        !g.pending.is_empty() || (g.ring.bytes() > 0 && g.ring.link.screen() != Screen::Kept)
    }

    /// A new link for the transport of the core that attaches next.
    pub fn new_ring(&self) -> RingLink {
        let link = RingLink::default();
        self.lock().ring.link = link.clone();
        link
    }

    /// Bytes of video memory that a backward play holds now, with the picture that mpv draws into.
    pub fn ring_bytes(&self) -> u64 {
        self.lock().ring.bytes()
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

    /// The view aids on the picture. They change only what the window shows.
    pub fn set_aids(&self, aids: Aids, matrix: Matrix, zoom: f32) {
        let look = aid_look(aids, matrix);
        let mut g = self.lock();
        if g.aids != look || (look.is_some() && g.aid_zoom != zoom) {
            g.aids = look;
            g.aid_zoom = zoom;
            self.ctx.request_repaint();
        }
    }

    /// While false, no paint reads a frame for the scopes, and the last one is dropped.
    pub fn set_scopes_wanted(&self, wanted: bool) {
        let mut g = self.lock();
        if g.scope_wanted != wanted {
            g.scope_wanted = wanted;
            g.scope_frame = None;
            g.scope_read_at = None;
            if wanted {
                // The FBO holds the frame on screen, so it is read with no new render.
                g.scope_fresh = true;
                self.ctx.request_repaint();
            }
        }
    }

    /// Reads the frame on screen again, for a new scope kind of a paused frame.
    pub fn read_scope_again(&self) {
        self.lock().scope_fresh = true;
        self.ctx.request_repaint();
    }

    /// The next paint asks mpv to draw even with no new frame. For a change that mpv may not
    /// report as a frame, such as zoom, pan and the LUT.
    pub fn request_redraw(&self) {
        let mut g = self.lock();
        g.gate.forced = true;
        g.ring.link.invalidate();
        drop(g);
        self.ctx.request_repaint();
    }

    /// For `--trace`: mpv renders and scope reads in the last second or more, once a second.
    pub fn take_counts(&self) -> Option<(u64, u64)> {
        self.lock().take_counts(Instant::now())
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
                g.repaint_later(&this.ctx);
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
                g.repaint_later(&this.ctx);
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
        assert_eq!(
            scope_read(true, true, None, s.resizing(t0), t0),
            ScopeRead::Now
        );
        s.want(Some((1536, 1024)), 1500, 850, ms(t0, 100));
        let during = ms(t0, 200);
        assert!(s.resizing(during));
        assert_eq!(
            scope_read(true, true, None, s.resizing(during), during),
            ScopeRead::Later
        );
        // Once the size holds, the read runs again.
        let after = ms(t0, 100) + RESIZE_SETTLE;
        assert_eq!(
            scope_read(true, true, None, s.resizing(after), after),
            ScopeRead::Now
        );
        // The interval still holds, and no scope on screen reads nothing.
        assert_eq!(
            scope_read(true, true, Some(ms(after, 0)), false, ms(after, 10)),
            ScopeRead::Later
        );
        assert_eq!(
            scope_read(true, true, Some(after), false, ms(after, 50)),
            ScopeRead::Now
        );
        assert_eq!(scope_read(false, true, None, true, after), ScopeRead::Skip);
    }

    #[test]
    fn paused_frame_renders_once() {
        let mut g = RenderGate::default();
        // The first paint of a new FBO draws; mpv also has its first frame then.
        assert!(g.decide(true, 3, 1920, 1080));
        // Hover for 1 s at 60 paints a second while paused: mpv has no new frame.
        let renders = (0..60).filter(|_| g.decide(false, 3, 1920, 1080)).count();
        assert_eq!(renders, 0);
    }

    #[test]
    fn new_frame_renders() {
        let mut g = RenderGate::default();
        g.decide(true, 3, 1920, 1080);
        // Playing: each new mpv frame draws, the paints between frames do not.
        let pattern = [true, false, false, true, false, true];
        let drawn: Vec<bool> = pattern
            .iter()
            .map(|&f| g.decide(f, 3, 1920, 1080))
            .collect();
        assert_eq!(drawn, pattern);
        // A resized picture or a new FBO draws with no new frame.
        assert!(g.decide(false, 3, 1280, 720));
        assert!(!g.decide(false, 3, 1280, 720));
        assert!(g.decide(false, 4, 1280, 720));
    }

    #[test]
    fn reallocated_fbo_with_the_same_gl_name_renders() {
        let mut g = RenderGate::default();
        assert!(g.decide(true, 7, 1920, 1080));
        assert!(!g.decide(false, 7, 1920, 1080));
        // The shrink after a resize frees the FBO and makes a new one, often with the same GL
        // name and the same viewport: a new serial still draws, also while paused.
        assert!(g.decide(false, 8, 1920, 1080));
        assert!(!g.decide(false, 8, 1920, 1080));
    }

    #[test]
    fn zoom_and_lut_change_render() {
        let mut g = RenderGate::default();
        g.decide(true, 3, 1920, 1080);
        // `request_redraw` after zoom, pan or a LUT: the next paint draws once.
        g.forced = true;
        assert!(g.decide(false, 3, 1920, 1080));
        assert!(!g.decide(false, 3, 1920, 1080));
    }

    #[test]
    fn scope_reads_only_new_frames() {
        let t0 = Instant::now();
        // No new frame since the last read: nothing is read, however long the wait.
        assert_eq!(
            scope_read(true, false, Some(t0), false, ms(t0, 5000)),
            ScopeRead::Skip
        );
        assert_eq!(scope_read(true, false, None, false, t0), ScopeRead::Skip);
        // A new frame is read, at most every 50 ms.
        assert_eq!(scope_read(true, true, None, false, t0), ScopeRead::Now);
        assert_eq!(
            scope_read(true, true, Some(t0), false, ms(t0, 20)),
            ScopeRead::Later
        );
        assert_eq!(
            scope_read(true, true, Some(t0), false, ms(t0, 50)),
            ScopeRead::Now
        );
        // A paused frame that was drawn once is read once.
        let mut g = RenderGate::default();
        let mut fresh = false;
        let mut last = None;
        let mut reads = 0;
        for i in 0..120u64 {
            let now = ms(t0, i * 16);
            if g.decide(i == 0, 3, 1920, 1080) {
                fresh = true;
            }
            if scope_read(true, fresh, last, false, now) == ScopeRead::Now {
                reads += 1;
                fresh = false;
                last = Some(now);
            }
        }
        assert_eq!(reads, 1);
    }

    #[test]
    fn two_scopes_on_a_paused_picture_read_no_new_frame() {
        use crate::app::{BinFor, ScopeBinner};
        use anyplay_scopes::{Matrix, ScopeKind, TraceMode};
        let wakes = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let w = wakes.clone();
        let binner = ScopeBinner::new(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let what = BinFor {
            kinds: vec![ScopeKind::Waveform, ScopeKind::Vectorscope],
            mode: TraceMode::Color,
        };
        let t0 = Instant::now();
        let mut g = RenderGate::default();
        let (mut fresh, mut last, mut reads, mut bins) = (false, None, 0, 0);
        // 2 s of paints at 60 a second while paused: hover, meters, and the binner's wake.
        for i in 0..120u64 {
            let now = ms(t0, i * 16);
            if g.decide(i == 0, 3, 1920, 1080) {
                fresh = true;
            }
            if scope_read(true, fresh, last, false, now) == ScopeRead::Now {
                reads += 1;
                fresh = false;
                last = Some(now);
                let frame = ScopeFrame {
                    width: 64,
                    height: 8,
                    rgb: vec![128; 64 * 8 * 3],
                };
                binner.submit(frame, what.clone(), Matrix::Bt709);
                // The worker's wake is a repaint like any other.
                let until = Instant::now() + Duration::from_secs(5);
                while wakes.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                    assert!(Instant::now() < until, "no bins");
                    std::thread::yield_now();
                }
            }
            if let Some(data) = binner.take(&what) {
                assert_eq!(data.len(), 2);
                bins += 1;
            }
        }
        assert_eq!((reads, bins), (1, 1));
    }

    #[test]
    fn fences_need_gl_3_2_or_arb_sync() {
        for (major, minor, embedded, arb, want) in [
            (2, 1, false, false, false),
            (2, 1, false, true, true),
            (3, 1, false, false, false),
            (3, 2, false, false, true),
            (4, 1, false, false, true),
            (2, 0, true, false, false),
            (3, 0, true, false, true),
        ] {
            assert_eq!(
                has_fences(major, minor, embedded, arb),
                want,
                "{major}.{minor}"
            );
        }
    }

    /// A GPU stand-in: buffers are numbers, a fence is ready when the test says so.
    #[derive(Default)]
    struct FakePack {
        created: Vec<usize>,
        deleted: usize,
        started: u32,
        ready_up_to: u32,
        fences_left: i32,
        no_fences: bool,
    }

    impl PackTarget for FakePack {
        type Buf = usize;
        type Fence = u32;
        fn create(&mut self, bytes: usize) -> Option<usize> {
            self.created.push(bytes);
            Some(self.created.len())
        }
        fn delete(&mut self, _buf: usize) {
            self.deleted += 1;
        }
        fn start(&mut self, _buf: usize, _w: i32, _h: i32) -> Option<u32> {
            if self.no_fences {
                return None;
            }
            self.started += 1;
            self.fences_left += 1;
            Some(self.started)
        }
        fn ready(&mut self, fence: u32) -> bool {
            fence <= self.ready_up_to
        }
        fn copy_out(&mut self, _buf: usize, out: &mut [u8]) {
            // The bottom row first, as GL gives it: each frame's first byte is its read number.
            out.fill(0);
            out[0] = self.started as u8;
        }
        fn delete_fence(&mut self, _fence: u32) {
            self.fences_left -= 1;
        }
    }

    #[test]
    fn scope_read_uses_reused_buffers() {
        let mut p = FakePack::default();
        let mut r: ScopeReader<usize, u32> = ScopeReader::default();
        let mut staging_at = None;
        let mut frames = 0;
        // 20 reads, each mapped one paint later.
        for _ in 0..20 {
            assert_eq!(r.start(&mut p, 480, 270), StartRead::Started);
            p.ready_up_to = p.started;
            let f = r.poll(&mut p).expect("the read of the last paint maps");
            assert_eq!((f.width, f.height, f.rgb.len()), (480, 270, 480 * 270 * 3));
            frames += 1;
            let at = r.staging.as_ptr();
            assert_eq!(*staging_at.get_or_insert(at), at, "the map buffer is kept");
        }
        assert_eq!(frames, 20);
        assert_eq!(
            p.created,
            [480 * 270 * 4; 2],
            "two pixel buffers for all reads"
        );
        // Two reads may wait on the GPU; a third waits for a buffer and nothing new is made.
        p.ready_up_to = p.started;
        assert_eq!(r.start(&mut p, 480, 270), StartRead::Started);
        assert_eq!(r.start(&mut p, 480, 270), StartRead::Started);
        assert_eq!(r.start(&mut p, 480, 270), StartRead::Busy);
        assert_eq!(r.poll(&mut p), None, "not ready: no wait, no frame");
        p.ready_up_to = p.started;
        assert!(r.poll(&mut p).is_some());
        assert!(!r.in_flight());
        // A larger frame grows a buffer once; a free gives every buffer and fence back.
        assert_eq!(r.start(&mut p, 480, 360), StartRead::Started);
        assert_eq!(p.created.len(), 3);
        r.free(&mut p);
        assert_eq!(p.deleted, 3);
        assert_eq!(p.fences_left, 0);
        // A GL with no fences says so, and the caller reads the blocking way.
        p.no_fences = true;
        assert_eq!(r.start(&mut p, 480, 270), StartRead::Failed);
        assert!(!r.in_flight());
    }
}
