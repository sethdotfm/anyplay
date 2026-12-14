//! The eframe app: builds the view model from the session each frame, draws the shell and the
//! picture, and carries out the actions that the shell returns.

use crate::cli::Cli;
use crate::session::{FailKind, PictureInfo, Player, PlayerEvent, Session, State};
use crate::video::Surface;
use anyplay_player::{Core, Event, Options};
use anyplay_ui::action::Action;
use anyplay_ui::fonts;
use anyplay_ui::model::{Fault, FaultKind, Picture, Session as UiSession, TopBar, ViewModel};
use anyplay_ui::shell::Shell;
use anyplay_ui::theme;
use eframe::{egui, glow};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The picture check of `--exit-after-first-frame` gives up after this long.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(8);
/// The window start-up draws about five frames in the first 150 ms (winit and egui events), and
/// focus events can add a few up to about 1.2 s when another window of the app has just closed.
/// The reactive test counts the frames after this.
const SETTLE: Duration = Duration::from_secs(2);
/// SPEC 10.2: the process waits this long for the release threads at window close.
const EXIT_RELEASE_WAIT: Duration = Duration::from_secs(2);
/// A render context that does not free in this time leaves its core to be destroyed later.
const DETACH_WAIT: Duration = Duration::from_secs(2);

/// The mpv core of one session. It draws through the shared `Surface`.
pub struct MpvPlayer {
    core: Arc<Core>,
    surface: Surface,
    first_frame_sent: bool,
    /// Held until the render context exists.
    pending_load: Option<std::path::PathBuf>,
    attach_id: u64,
}

impl MpvPlayer {
    pub fn new(options: &Options, surface: &Surface, ctx: &egui::Context) -> Result<Self, String> {
        let core = Arc::new(Core::create(options).map_err(|e| e.to_string())?);
        let c = ctx.clone();
        // Runs on an mpv thread: it only asks egui to repaint.
        core.set_waker(Some(Arc::new(move || c.request_repaint())));
        let attach_id = surface.attach(&core);
        Ok(Self {
            core,
            surface: surface.clone(),
            first_frame_sent: false,
            pending_load: None,
            attach_id,
        })
    }
}

impl MpvPlayer {
    fn start_pending_load(&mut self) -> Result<(), String> {
        if !self.surface.attached(self.attach_id) {
            return Ok(());
        }
        match self.pending_load.take() {
            Some(p) => self.core.load(&p).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }
}

impl Player for MpvPlayer {
    fn load(&mut self, path: &Path) -> Result<(), String> {
        self.pending_load = Some(path.to_path_buf());
        self.start_pending_load()
    }

    fn poll(&mut self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        if let Err(e) = self.start_pending_load() {
            out.push(PlayerEvent::LoadFailed(e));
        }
        while let Some(ev) = self.core.next_event(Duration::ZERO) {
            match ev {
                // mpv sends it after the first frame of a load that starts paused.
                Event::PlaybackRestart if !self.first_frame_sent => {
                    self.first_frame_sent = true;
                    out.push(PlayerEvent::FirstFrame);
                }
                Event::LoadFailed { reason, .. } => out.push(PlayerEvent::LoadFailed(reason)),
                Event::PlaybackFailed { reason, .. } => {
                    out.push(PlayerEvent::PlaybackFailed(reason))
                }
                _ => {}
            }
        }
        out
    }

    fn picture(&self) -> Option<PictureInfo> {
        let w = self.core.property_i64("width")?;
        let h = self.core.property_i64("height")?;
        let (dw, dh) = (
            self.core.property_i64("dwidth").unwrap_or(w),
            self.core.property_i64("dheight").unwrap_or(h),
        );
        (w > 0 && h > 0 && dw > 0 && dh > 0).then_some(PictureInfo {
            width: w as u32,
            height: h as u32,
            aspect: dw as f32 / dh as f32,
        })
    }

    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        let this = *self;
        let _ = this.core.unload();
        let freed = this.surface.detach();
        std::thread::Builder::new()
            .name("anyplay-release".into())
            .spawn(move || {
                // The render context frees on the GL thread first; then the last Arc destroys the core.
                let _ = freed.recv_timeout(DETACH_WAIT);
                drop(this.core);
            })
            .ok()
    }
}

pub struct AnyPlay {
    session: Session,
    shell: Shell,
    surface: Surface,
    cli: Cli,
    started: Instant,
    /// Frames drawn, and those after the start-up burst, for the reactive test.
    frames: u64,
    settled_frames: u64,
    trace: bool,
    trace_printed: bool,
    settings_open: bool,
    ready_since: Option<Instant>,
    shot_asked: bool,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    exit: Arc<Mutex<Option<i32>>>,
}

fn view_model(app: &AnyPlay) -> ViewModel {
    let mut vm = ViewModel {
        settings_open: app.settings_open,
        ..ViewModel::default()
    };
    let (path, failure) = match app.session.state() {
        State::Empty => return vm,
        State::Opening { path } | State::Ready { path } => (path, None),
        State::Failed { path, failure } => (path, Some(failure)),
    };
    vm.session = UiSession::File;
    vm.top_bar = TopBar {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.display().to_string(),
        summary: None,
    };
    let mut picture = Picture::default();
    if let Some(info) = app.session.picture() {
        picture.aspect = info.aspect;
    }
    if let Some(f) = failure {
        let kind = match f.kind {
            FailKind::NotFound => FaultKind::FileNotFound,
            FailKind::CannotRead => FaultKind::CannotReadFile,
            FailKind::CannotPlay => FaultKind::CannotPlayThisFile,
        };
        picture.error = Some((Fault::new(kind), f.reason.clone()));
    }
    vm.picture = picture;
    vm
}

impl AnyPlay {
    pub fn new(cc: &eframe::CreationContext<'_>, cli: Cli, exit: Arc<Mutex<Option<i32>>>) -> Self {
        fonts::install(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        let loader = cc.get_proc_address.clone();
        let surface = Surface::new(
            cc.egui_ctx.clone(),
            loader.unwrap_or_else(|| Arc::new(|_| std::ptr::null())),
        );
        let (s, ctx) = (surface.clone(), cc.egui_ctx.clone());
        let session = Session::new(Box::new(move || {
            MpvPlayer::new(&Options::default(), &s, &ctx).map(|p| Box::new(p) as Box<dyn Player>)
        }));
        let mut app = Self {
            session,
            shell: Shell::default(),
            surface,
            cli,
            started: Instant::now(),
            frames: 0,
            settled_frames: 0,
            trace: std::env::var_os("ANYPLAY_TRACE").is_some_and(|v| !v.is_empty() && v != "0"),
            trace_printed: false,
            settings_open: false,
            ready_since: None,
            shot_asked: false,
            shot: Arc::default(),
            exit,
        };
        if let Some(path) = app.cli.open.clone() {
            app.session.open(&path);
        }
        app
    }

    fn finish(&self, ctx: &egui::Context, code: i32) {
        let mut e = self.exit.lock().unwrap_or_else(|e| e.into_inner());
        if e.is_none() {
            *e = Some(code);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::OpenFileDialog => {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    self.session.open(&path);
                }
            }
            Action::OpenFile(path) => self.session.open(&path),
            Action::Close => self.session.close(),
            Action::ShowSettings => self.settings_open = true,
            Action::HideSettings => self.settings_open = false,
            // Other actions belong to the tickets that wire them.
            _ => {}
        }
    }

    /// `--screenshot`: asks for the window once the picture has had a few frames, then saves it.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.cli.screenshot.clone() else {
            return;
        };
        let shot = self.shot.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(img) = shot {
            let code = match save_ppm(&path, &img) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("screenshot: {e}");
                    1
                }
            };
            self.finish(ctx, code);
            return;
        }
        match self.session.state() {
            State::Ready { .. } | State::Failed { .. } => {
                let since = *self.ready_since.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_millis(600) {
                    if !self.shot_asked {
                        self.shot_asked = true;
                        let (slot, c) = (self.shot.clone(), ctx.clone());
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::ScreenshotCallback::new(move |img| {
                                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(img);
                                c.request_repaint();
                            }),
                        ));
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            _ => {}
        }
    }

    /// The flags that tests use to end a run.
    fn check_exit(&mut self, ctx: &egui::Context) {
        if let Some(ms) = self.cli.exit_after_ms {
            let end = Duration::from_millis(ms);
            match end.checked_sub(self.started.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => {
                    if self.trace && self.exit.lock().is_ok_and(|e| e.is_none()) {
                        // The frame that ends the run is the deadline timer, not a repaint cause.
                        eprintln!(
                            "anyplay-trace frames={} settled-frames={}",
                            self.frames,
                            self.settled_frames.saturating_sub(1)
                        );
                    }
                    self.finish(ctx, 0);
                }
            }
        }
        if !self.cli.exit_after_first_frame {
            return;
        }
        match self.session.state() {
            State::Ready { .. } => {
                if let Some(info) = self.session.picture() {
                    self.surface
                        .set_native_size(info.width as i32, info.height as i32);
                    self.surface.arm_check();
                }
                if self.surface.check_read() == Some(0) {
                    if self.exit.lock().is_ok_and(|e| e.is_none()) {
                        println!("frame 0 on screen: ok");
                    }
                    self.finish(ctx, 0);
                    return;
                }
            }
            State::Failed { failure, .. } => {
                eprintln!("open failed: {}", failure.reason);
                self.finish(ctx, 1);
                return;
            }
            _ => {}
        }
        if self.started.elapsed() > FIRST_FRAME_TIMEOUT {
            eprintln!("frame 0 expected, read {:?}", self.surface.check_read());
            self.finish(ctx, 1);
        } else {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
    }
}

impl eframe::App for AnyPlay {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        if self.trace {
            eprintln!(
                "anyplay-trace frame={} at-ms={}",
                self.frames,
                self.started.elapsed().as_millis()
            );
        }
        if self.started.elapsed() > SETTLE {
            self.settled_frames += 1;
        }
        let was_opening = matches!(self.session.state(), State::Opening { .. });
        self.session.poll();
        self.session.reap();
        if was_opening
            && !self.trace_printed
            && let Some(t) = self.session.first_frame_time()
        {
            self.trace_printed = true;
            if self.trace {
                eprintln!("anyplay-trace first-frame-ms={}", t.as_millis());
            }
        }

        let vm = view_model(self);
        let out = self.shell.show(ui, &vm);
        // Above the shell's fills and below its overlays, which are in the Foreground order.
        let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::NULL.with("video"));
        ctx.layer_painter(layer)
            .with_clip_rect(out.picture_rect)
            .add(self.surface.paint_callback(out.video_rect));

        for action in out.actions {
            self.act(action);
        }
        self.check_exit(&ctx);
        self.screenshot(&ctx);
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        // The GL context is current here: the render context frees now, then the core.
        self.session.close();
        if let Some(gl) = gl {
            self.surface.flush(gl);
        }
        self.session.wait_released(EXIT_RELEASE_WAIT);
    }
}

pub fn run(cli: Cli) -> i32 {
    let exit = Arc::new(Mutex::new(None));
    let exit2 = exit.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AnyPlay")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1280.0, 720.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "anyplay",
        options,
        Box::new(move |cc| Ok(Box::new(AnyPlay::new(cc, cli, exit2)))),
    );
    if let Err(e) = result {
        eprintln!("anyplay: cannot open the window: {e}");
        return 1;
    }
    exit.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(0)
}

/// Binary PPM: no image crate and no child process for a dev aid.
fn save_ppm(path: &Path, img: &egui::ColorImage) -> Result<(), String> {
    let [w, h] = img.resolution();
    let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in img.pixels() {
        data.extend_from_slice(&[p.r(), p.g(), p.b()]);
    }
    std::fs::write(path, data).map_err(|e| e.to_string())
}
