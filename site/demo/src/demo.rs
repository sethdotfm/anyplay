//! The state behind the interface, and what `crates/app` does with it: build the view model,
//! draw the shell, paint the picture and answer the actions.

use crate::audio::{Meters, same_stretch};
use crate::camera;
use crate::facts::{self, Results};
use crate::keys::{self, Binding};
use crate::picture;
use crate::transport::{Cmd, DURATION, FPS, Transport, frame_at};
use crate::view::{self, Lut};
use anyplay_meters::model::Ballistics as MeterBallistics;
use anyplay_meters::targets::{Preset, Status, Target};
use anyplay_scopes::{Aids, Frame};
use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::{
    Ballistics, CaptionPosition, CaptionRow, CaptionTrackView, CaptionsView, Cues, Decklink,
    EventData, EventKind, Fault, FaultEvent, FaultKind, Field, Job, LoudnessTargetKind,
    LoudnessTargetView, Mark, Ndi, Picture, PluginState, Range, ScopesView, Selector, Session,
    Settings, Tab, TopBar, ViewModel, group_occurrences,
};
use anyplay_ui::panels::picture::Framing;
use anyplay_ui::shell::Shell;
use anyplay_ui::source::Sources;
use anyplay_ui::{clock, fonts, labels, theme};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Shape, TextureHandle, TextureOptions, pos2, vec2,
};
use std::sync::Arc;

/// Seconds that the demo takes for ANALYZE, so that the progress shows.
const ANALYZE_S: f64 = 3.0;
const SCOPE_COLUMNS: usize = 480;
/// The one caption track.
const CAPTION_TRACK: u32 = 1;

struct Analyzing {
    range: Option<(f64, f64)>,
    done_s: f64,
}

pub struct Demo {
    pub shell: Shell,
    pub transport: Transport,
    /// What the last action needs that the page does not have. The page shows it under the app.
    pub notice: Option<&'static str>,
    /// The page puts the canvas in fullscreen, and clears this when the browser leaves it.
    pub fullscreen: bool,
    pub settings: Settings,
    /// Where the pieces of the last frame are, for the browser test.
    pub layout: anyplay_ui::shell::Regions,
    open: bool,
    /// The devices of the CAMERA panel. One is in use while a live input is open.
    sources: Sources,
    /// Seconds since the open of the live input.
    live_s: f64,
    range: Range,
    meters: Meters,
    cues: Cues,
    captions_on: bool,
    guides: bool,
    aids: Aids,
    lut: Lut,
    scopes: ScopesView,
    /// The picture that `scopes.data` was made from.
    binned: Option<(u64, Lut)>,
    analyzing: Option<Analyzing>,
    results: Option<Results>,
    texture: Option<TextureHandle>,
    /// The picture with its LUT, which the scopes read.
    pixels: (Option<(u64, Lut)>, Vec<u8>),
    /// What the texture shows.
    painted: Option<(u64, Lut, Aids)>,
    /// egui time of the last frame.
    last: Option<f64>,
}

impl Demo {
    pub fn new(ctx: &egui::Context) -> Self {
        fonts::install(ctx);
        theme::apply_setting(ctx, theme::ThemeSetting::default());
        // Ctrl and + is the zoom of the page.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let none = |name: &str| Selector {
            options: vec![name.to_owned()],
            selected: Some(0),
        };
        Self {
            shell: Shell::default(),
            transport: Transport::default(),
            notice: None,
            fullscreen: false,
            settings: Settings {
                audio_output: none(labels::SYSTEM_DEVICE),
                output: none(labels::NO_OUTPUT),
                decklink: Decklink {
                    state: PluginState::NotAvailable,
                    ..Decklink::default()
                },
                ndi: Ndi {
                    state: PluginState::NotAvailable,
                    ..Ndi::default()
                },
                ..Settings::default()
            },
            layout: anyplay_ui::shell::Regions::of(Rect::ZERO),
            open: true,
            sources: camera::devices(),
            live_s: 0.0,
            range: Range::default(),
            meters: Meters::default(),
            cues: facts::cues(),
            captions_on: false,
            guides: false,
            aids: Aids::default(),
            lut: Lut::default(),
            scopes: ScopesView::default(),
            binned: None,
            analyzing: None,
            results: None,
            texture: None,
            pixels: (None, Vec::new()),
            painted: None,
            last: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn is_live(&self) -> bool {
        self.sources.in_use.is_some()
    }

    /// The synthetic file is open, not a live input.
    fn has_file(&self) -> bool {
        self.open && !self.is_live()
    }

    fn send(&mut self, cmd: Cmd) {
        if self.has_file() {
            self.transport.command(cmd);
        }
    }

    fn open_file(&mut self) {
        self.close();
        self.transport = Transport::default();
        self.range = Range::default();
        self.meters = Meters::default();
        let ballistics = self.settings.ballistics;
        self.set_ballistics(ballistics);
        self.open = true;
        if self.settings.play_on_open {
            self.transport.command(Cmd::Play);
        }
    }

    fn open_source(
        &mut self,
        id: &str,
        mode: Option<anyplay_ui::source::SourceMode>,
        audio: Option<&str>,
    ) {
        self.close();
        camera::open(&mut self.sources, id, mode, audio);
        self.range = Range::default();
        self.meters = Meters::default();
        let ballistics = self.settings.ballistics;
        self.set_ballistics(ballistics);
        self.live_s = 0.0;
        self.meters.seek(camera::sound_position(0.0));
        self.open = self.is_live();
        // As in the app: the FILE tab has nothing for a live input.
        self.shell.view.tab = Tab::Video;
    }

    fn set_ballistics(&mut self, b: Ballistics) {
        self.meters.model.set_ballistics(match b {
            Ballistics::DigitalPeak => MeterBallistics::DigitalPeak,
            Ballistics::Vu => MeterBallistics::Vu,
            Ballistics::PpmI => MeterBallistics::PpmTypeI,
            Ballistics::PpmII => MeterBallistics::PpmTypeII,
        });
    }

    fn close(&mut self) {
        self.open = false;
        self.sources.in_use = None;
        self.transport = Transport::default();
        self.analyzing = None;
        self.results = None;
        self.fullscreen = false;
    }

    fn range_action(&mut self, action: &Action) {
        let frame = self.transport.position();
        let snap = |t: f64| frame_at(t) as f64 / FPS;
        let r = &mut self.range;
        match action {
            Action::MarkIn => r.set_in(frame, DURATION),
            // OUT is after the frame that shows, so that frame is in the range.
            Action::MarkOut => r.set_out(frame + 1.0 / FPS, DURATION),
            Action::SetIn(t) => r.set_in(snap(*t), DURATION),
            Action::SetOut(t) => r.set_out(snap(*t).max(1.0 / FPS), DURATION),
            Action::ClearIn => r.clear_in(),
            Action::ClearOut => r.clear_out(),
            Action::ClearRange => r.clear(),
            _ => r.toggle_loop(),
        }
        self.transport.set_loop(r.loop_bounds(DURATION));
    }

    fn analyze(&mut self, range: Option<(f64, f64)>) {
        self.results = None;
        self.analyzing = Some(Analyzing { range, done_s: 0.0 });
    }

    fn set(&mut self, ctx: &egui::Context, setting: Setting) {
        let s = &mut self.settings;
        match setting {
            Setting::Theme(t) => {
                s.theme = t;
                theme::apply_setting(ctx, t);
            }
            Setting::PlayOnOpen(on) => s.play_on_open = on,
            Setting::HardwareDecode(on) => s.hardware_decode = on,
            Setting::AlphaBackground(b) => s.alpha_background = b,
            Setting::Scrub(m) => s.scrub = m,
            Setting::Smoothing(v) => s.smoothing = v,
            Setting::LoudnessTarget(k) => s.loudness_target = k,
            Setting::CustomTarget(c) => s.custom_target = c,
            Setting::Captions(c) => s.captions = c,
            Setting::Ballistics(b) => {
                s.ballistics = b;
                self.set_ballistics(b);
            }
            Setting::AudioOutput(_) | Setting::Output(_) => {}
            Setting::AlphaView(_) => {}
            Setting::InstallDecklink(_) | Setting::InstallNdi(_) => {
                self.notice = Some("The demo cannot install a plugin.");
            }
        }
    }

    pub fn act(&mut self, ctx: &egui::Context, action: Action) {
        self.notice = None;
        match action {
            Action::OpenFileDialog | Action::OpenFile(_) => {
                self.open_file();
                self.notice = Some("The demo opens only its own synthetic file.");
            }
            Action::Close => self.close(),
            Action::Pause => self.send(Cmd::Stop),
            Action::PlayPause => self.send(Cmd::Toggle),
            Action::PlayBackward => self.send(Cmd::PlayBackward),
            Action::ShuttleForward => self.send(Cmd::ShuttleForward),
            Action::SetSpeed(s) => self.send(Cmd::SetSpeed(s)),
            Action::StepForward => self.send(Cmd::StepForward),
            Action::StepBack => self.send(Cmd::StepBack),
            Action::GoToStart => self.send(Cmd::GoToStart),
            Action::GoToEnd => self.send(Cmd::GoToEnd),
            Action::SeekTo(t) | Action::Scrub(t) => self.send(Cmd::SeekTo(t)),
            a @ (Action::MarkIn
            | Action::MarkOut
            | Action::SetIn(_)
            | Action::SetOut(_)
            | Action::ClearIn
            | Action::ClearOut
            | Action::ClearRange
            | Action::ToggleLoop) => {
                if self.has_file() {
                    self.range_action(&a);
                }
            }
            Action::ToggleSolo(n) => self.meters.toggle_solo(n),
            Action::ToggleMute(n) => self.meters.toggle_mute(n),
            Action::CycleRoute(n) => {
                self.meters.monitor.cycle(n as u32);
            }
            Action::ResetMeters => self.meters.reset(),
            Action::ClearClip(n) => self.meters.clear_clip(n),
            Action::SetVolume(db) => self.meters.volume_db = db,
            Action::AnalyzeFile if self.has_file() => self.analyze(None),
            Action::AnalyzeRange if self.has_file() && self.range.is_set() => {
                self.analyze(Some((self.range.start(), self.range.end(DURATION))));
            }
            Action::CancelJob => self.analyzing = None,
            Action::CopyText(text) => ctx.copy_text(text),
            Action::OpenSettings => self.shell.view.settings_open = true,
            Action::ToggleShortcuts => {
                self.shell.view.shortcuts_open = !self.shell.view.shortcuts_open;
            }
            Action::SetSetting(s) => self.set(ctx, s),
            Action::SetFullscreen(on) => self.fullscreen = on,
            Action::SetGuides(on) => self.guides = on,
            Action::SetAids(aids) => self.aids = aids,
            Action::ToggleScopeKind(kind) => {
                self.scopes.kinds = self.scopes.toggled(kind);
                self.binned = None;
            }
            Action::SetScopeMode(mode) => {
                self.scopes.mode = mode;
                self.binned = None;
            }
            Action::SetScopeOverlay(on) => self.scopes.overlay = on,
            Action::ToggleCaptions | Action::NextCaptionTrack => {
                self.captions_on = !self.captions_on;
            }
            Action::ShowCaptions(on) => self.captions_on = on,
            Action::SelectCaptionTrack(_) => self.captions_on = true,
            Action::OpenCamera => {
                self.shell.view.settings_open = false;
                self.shell.view.source.show();
            }
            Action::OpenSource { id, mode, audio } => {
                self.open_source(&id, mode, audio.as_deref());
                self.notice = Some("The devices are made up. The demo opens no camera.");
            }
            Action::OpenStream(_) => self.notice = Some("The demo cannot open a stream."),
            Action::NewWindow | Action::OpenInNewWindow(_) => {
                self.notice = Some("The demo has one window.");
            }
            Action::Exit | Action::QuitAll => {
                self.notice = Some("The demo cannot close the browser window.");
            }
            Action::OpenHelp => self.notice = Some("The documentation is not in the demo."),
            Action::OpenCaptionsDialog => {
                self.notice = Some("The demo cannot open a caption file.");
            }
            Action::LoadLut | Action::LoadLutFile(_) => {
                self.notice = Some("The demo cannot open a LUT file. The factory LUTs work.");
            }
            Action::SetLutSlot(i) => self.lut.select(i),
            Action::LoadFactoryLut(i) => self.lut.load(i),
            Action::ReplaceLutSlot(i) => self.lut.replace(i),
            Action::ResetLutSlots => self.lut.reset(),
            Action::ClearLut => self.lut.clear(),
            Action::MakePortable => self.notice = Some("The demo cannot make a folder."),
            // The shell keeps its own part of these, and the rest saves a setting or reads a device.
            _ => {}
        }
    }

    /// Moves everything to `now`, in egui seconds.
    fn tick(&mut self, now: f64) {
        // A tab in the background gets no frames, and its file must not jump ahead.
        let dt = (now - self.last.unwrap_or(now)).clamp(0.0, 0.25);
        self.last = Some(now);
        if self.is_live() {
            self.live_s += dt;
            let at = camera::sound_position(self.live_s);
            self.meters.play(now, at, true);
            self.meters.limit(None, at);
            return;
        }
        self.transport.advance(dt);
        if self.transport.take_jump() {
            self.meters.seek(self.transport.audio_position());
        }
        if self.transport.playing() {
            let on = self.transport.audio_on();
            self.meters.play(now, self.transport.audio_position(), on);
        }
        let span = self
            .range
            .is_set()
            .then(|| (self.range.start(), self.range.end(DURATION)));
        self.meters.limit(span, self.transport.audio_position());
        if let Some(a) = &mut self.analyzing {
            a.done_s += dt;
            if a.done_s >= ANALYZE_S {
                self.results = Some(facts::analyze(a.range));
                self.analyzing = None;
            }
        }
    }

    fn captions(&self) -> CaptionsView {
        let text = |name, value: &str| CaptionRow::new(name, Field::Header(value.into()));
        let time = |c: Option<&anyplay_ui::model::Cue>| {
            c.map_or(Field::None, |c| {
                Field::Measured(timecode(frame_at(c.start)))
            })
        };
        let analyzed = self.results.as_ref().is_some_and(|r| r.range.is_none());
        let cue_rows = if analyzed {
            [
                Field::Measured(self.cues.len().to_string()),
                time(self.cues.first()),
                time(self.cues.last()),
            ]
        } else {
            [Field::NotInHeader, Field::NotInHeader, Field::NotInHeader]
        };
        CaptionsView {
            show: self.captions_on,
            tracks: vec![CaptionTrackView {
                id: CAPTION_TRACK,
                heading: labels::caption_track_head(1, "MOV TEXT"),
                rows: vec![
                    text(labels::FORMAT, "MOV TEXT"),
                    text(labels::LANGUAGE, "English"),
                    text(labels::DEFAULT, labels::ON),
                    text(labels::FORCED, labels::OFF),
                ],
                cue_rows: [labels::CUES, labels::FIRST_CUE, labels::LAST_CUE]
                    .into_iter()
                    .zip(cue_rows)
                    .map(|(name, value)| CaptionRow::new(name, value))
                    .collect(),
            }],
            selected: Some(CAPTION_TRACK),
            analyzed,
            enabled: true,
        }
    }

    pub fn view_model(&self) -> ViewModel {
        let mut vm = ViewModel {
            settings: self.settings.clone(),
            recent_files: vec![facts::NAME.into()],
            ..ViewModel::default()
        };
        // The place of the version, because this is not a build of the app.
        vm.top_bar.version = "DEMO".into();
        if self.shell.view.shortcuts_open {
            vm.shortcuts = keys::shortcut_rows();
        }
        vm.sources = self.sources.clone();
        vm.settings.lut = self.lut.view(self.open);
        if !self.open {
            return vm;
        }
        vm.fullscreen = self.fullscreen;
        vm.picture = Picture {
            guides: self.guides,
            aids: self.aids,
            ..Picture::default()
        };
        vm.scopes = self.scopes.clone();
        if let Some(in_use) = &self.sources.in_use {
            vm.session = Session::Live;
            camera::fill(&mut vm, in_use, self.live_s, &self.meters);
            self.fill_lut(&mut vm);
            apply_target(&mut vm, self.target());
            return vm;
        }
        let frame = self.transport.frame();
        let length = |s: f64| {
            let frames = (s * FPS).round() as u64;
            clock::hms_frames(frames / FPS as u64, ':', frames % FPS as u64)
        };
        vm.session = Session::File;
        vm.top_bar = TopBar {
            name: facts::NAME.into(),
            path: facts::NAME.into(),
            summary: Some(facts::summary()),
            file_length: Some(length(DURATION)),
            range_length: self
                .range
                .is_set()
                .then(|| length(self.range.end(DURATION) - self.range.start())),
            ..vm.top_bar
        };
        vm.fact_strip = facts::fact_strip();
        vm.transport = anyplay_ui::model::Transport {
            playing: self.transport.playing(),
            speed: self.transport.speed(),
            position: self.transport.position(),
            duration: DURATION,
            timecode: timecode(frame),
            frame_number: Some(frame),
            frame_rate: Some(FPS),
            ..Default::default()
        };
        vm.range = self.range;
        vm.audio = self.meters.audio();
        vm.loudness = self.meters.loudness();
        vm.tabs = facts::tabs(self.results.as_ref(), &self.cues);
        vm.tabs.video.captions = self.captions();
        self.fill_lut(&mut vm);
        vm.job = match (&self.analyzing, &self.results) {
            (Some(a), _) => Job::Running {
                percent: (a.done_s / ANALYZE_S * 100.0) as f32,
            },
            (None, Some(_)) => Job::Done,
            (None, None) => Job::Idle,
        };
        if let Some(r) = &self.results {
            vm.analyzed_range = r.range;
            vm.analyzed_track = Some(labels::track_short(1));
        }
        self.add_faults(&mut vm);
        apply_target(&mut vm, self.target());
        vm
    }

    fn fill_lut(&self, vm: &mut ViewModel) {
        vm.tabs.color.lut.clone_from(&vm.settings.lut.name);
        vm.tabs.color.lut_status.clone_from(&vm.settings.lut.status);
    }

    fn add_faults(&self, vm: &mut ViewModel) {
        vm.faults = vec![Fault::new(FaultKind::ColorAssumed)];
        for (i, c) in vm.audio.channels.iter().enumerate() {
            let meter = self.meters.model.channel(i);
            if let Some(t) = meter.and_then(|m| m.clip_pts) {
                vm.faults.push(Fault::at(FaultKind::ChClip(c.number), t));
            }
            if c.silent {
                vm.faults.push(Fault::new(FaultKind::ChNoSignal(c.number)));
            }
        }
        let mut events = self.meters.events();
        for e in self.results.iter().flat_map(|r| &r.scan.events) {
            // The meters heard this clip already.
            if !events.iter().any(|m| same_stretch(m, e)) {
                events.push(e.clone());
            }
        }
        for e in &events {
            if e.kind == EventKind::TruePeak {
                vm.faults.push(Fault::at(FaultKind::TruePeak, e.start));
            }
            vm.marks.push(Mark {
                seconds: e.start,
                level: e.level(),
            });
        }
        set_events(vm, events);
    }

    fn target(&self) -> Option<(LoudnessTargetKind, Target)> {
        let kind = self.settings.loudness_target;
        let c = self.settings.custom_target;
        let target = match kind {
            LoudnessTargetKind::None => return None,
            LoudnessTargetKind::R128 => Target::preset(Preset::R128),
            LoudnessTargetKind::Atsc => Target::preset(Preset::Atsc),
            LoudnessTargetKind::Streaming14 => Target::preset(Preset::Streaming14),
            LoudnessTargetKind::Streaming16 => Target::preset(Preset::Streaming16),
            LoudnessTargetKind::Custom => Target::custom(
                f64::from(c.integrated_tenths) / 10.0,
                f64::from(c.tolerance_tenths) / 10.0,
                f64::from(c.true_peak_tenths) / 10.0,
            ),
        };
        Some((kind, target))
    }

    /// Draws one frame and acts on it.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        for binding in keys::poll(&ctx) {
            match binding {
                Binding::Action(a) => self.act(&ctx, a),
                Binding::Transport(c) => self.send(c),
                Binding::Jump(n) => {
                    if let Some(c) = keys::jump_cmd(n, DURATION, false) {
                        self.send(c);
                    }
                }
                // The shell reads the other keys.
                _ => {}
            }
        }
        self.tick(ctx.input(|i| i.time));
        let vm = self.view_model();
        let shortcuts = self.shell.view.shortcuts_open;
        // The place of the picture, under what the shell paints in the same layer.
        let video = anyplay_ui::panels::picture::video_layer();
        if !ctx.memory(|m| m.layer_ids().any(|l| l == video)) {
            // First in its order: a floating panel is in the same canvas here, and goes over it.
            ctx.move_to_top(video);
        }
        let layer = ctx.layer_painter(video);
        let slot = layer.add(Shape::Noop);
        let out = self.shell.show(ui, &vm);
        self.layout = out.regions;
        if self.shell.view.shortcuts_open != shortcuts {
            ctx.request_repaint();
        }
        if self.open {
            let picture = self.picture_shape(&ctx, out.video_rect, out.framing);
            layer
                .with_clip_rect(out.picture_rect.intersect(out.video_rect))
                .set(slot, picture);
            if out.scopes_wanted {
                self.bin(&ctx);
            } else {
                self.scopes.data.clear();
                self.binned = None;
            }
        }
        if !out.actions.is_empty() || self.busy() {
            ctx.request_repaint();
        }
        for action in out.actions {
            self.act(&ctx, action);
        }
    }

    /// Something moves with no input.
    fn busy(&self) -> bool {
        self.transport.playing() || self.analyzing.is_some() || self.is_live()
    }

    fn picture_frame(&self) -> u64 {
        if self.is_live() {
            picture::live_frame(self.live_s)
        } else {
            self.transport.frame()
        }
    }

    /// The pixels of the picture on screen, with the LUT.
    fn load_pixels(&mut self) {
        let frame = self.picture_frame();
        let want = Some((frame, self.lut));
        if self.pixels.0 != want {
            let mut rgb = picture::frame(frame);
            self.lut.apply(&mut rgb);
            self.pixels = (want, rgb);
        }
    }

    fn bin(&mut self, ctx: &egui::Context) {
        self.load_pixels();
        if self.binned == self.pixels.0 {
            return;
        }
        self.binned = self.pixels.0;
        let rgb = &self.pixels.1;
        let s = &mut self.scopes;
        let grab = &mut || Frame::new(picture::WIDTH, picture::HEIGHT, rgb);
        let data =
            anyplay_scopes::analyze_all(true, s.matrix, &s.kinds, s.mode, SCOPE_COLUMNS, grab);
        s.data = data.into_iter().map(Arc::new).collect();
        ctx.request_repaint();
    }

    fn picture_shape(&mut self, ctx: &egui::Context, video: Rect, framing: Framing) -> Shape {
        self.load_pixels();
        let want = self.pixels.0.map(|(frame, lut)| (frame, lut, self.aids));
        if self.painted != want || self.texture.is_none() {
            self.painted = want;
            let size = [picture::WIDTH, picture::HEIGHT];
            let image = if self.aids.any() {
                let rgb = view::aided(&self.pixels.1, self.aids, self.scopes.matrix);
                egui::ColorImage::from_rgb(size, &rgb)
            } else {
                egui::ColorImage::from_rgb(size, &self.pixels.1)
            };
            match &mut self.texture {
                Some(t) => t.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture("picture", image, TextureOptions::LINEAR));
                }
            }
        }
        let Some(texture) = &self.texture else {
            return Shape::Noop;
        };
        let seen = framing.visible();
        let mut shapes = vec![Shape::image(texture.id(), video, seen, Color32::WHITE)];
        // From a place in the picture, 0 to 1, to the window.
        let place = |x: f32, y: f32| {
            pos2(
                video.left() + (x - seen.left()) / seen.width() * video.width(),
                video.top() + (y - seen.top()) / seen.height() * video.height(),
            )
        };
        let height = video.height() * framing.zoom;
        let mono = |share: f32| FontId::new(height * share, theme::TIMECODE.face.family());
        let burn = if self.is_live() {
            "SYNTHETIC LIVE PICTURE".to_owned()
        } else {
            let frame = self.transport.frame();
            format!("SYNTHETIC TEST PICTURE  {}", timecode(frame))
        };
        // Below the legend of false color.
        let burn_y = if self.aids.false_color { 0.13 } else { 0.05 };
        shapes.push(text_box(
            ctx,
            place(0.5, burn_y),
            Align2::CENTER_TOP,
            &burn,
            mono(0.045),
            theme::AP_CAPTION_WHITE,
            theme::AP_CAPTION_BOX,
        ));
        let now = self.transport.position();
        let live = self.is_live();
        let cue = self
            .cues
            .iter()
            .find(|c| self.captions_on && !live && (c.start..c.end).contains(&now));
        if let Some(cue) = cue {
            let style = &self.settings.captions;
            let (at, align) = match style.position {
                CaptionPosition::Top => (place(0.5, 0.14), Align2::CENTER_TOP),
                _ => (place(0.5, 0.94), Align2::CENTER_BOTTOM),
            };
            let [r, g, b, _] = theme::AP_CAPTION_BOX.to_array();
            shapes.push(text_box(
                ctx,
                at,
                align,
                &cue.text,
                FontId::new(
                    height * 0.055 * style.size.scale() as f32,
                    theme::BUTTON.face.family(),
                ),
                style.text_color(),
                Color32::from_rgba_unmultiplied(r, g, b, style.box_alpha()),
            ));
        }
        Shape::Vec(shapes)
    }
}

fn text_box(
    ctx: &egui::Context,
    at: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    fill: Color32,
) -> Shape {
    let pad = vec2(font.size * 0.4, font.size * 0.2);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, f32::INFINITY);
    job.halign = egui::Align::Center;
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let rect = align.anchor_size(at, galley.size() + pad * 2.0);
    // A centered galley has its origin at the center of its lines.
    let origin = pos2(rect.center().x, rect.top() + pad.y);
    Shape::Vec(vec![
        Shape::rect_filled(rect, 0.0, fill),
        Shape::galley(origin, galley, color),
    ])
}

/// Timecode of the file: 25 frames a second, from 01:00:00:00.
fn timecode(frame: u64) -> String {
    let fps = FPS as u64;
    clock::hms_frames(facts::START_S + frame / fps, ':', frame % fps)
}

fn set_events(vm: &mut ViewModel, mut events: Vec<FaultEvent>) {
    events.sort_by(|a, b| a.start.total_cmp(&b.start));
    vm.occurrences = group_occurrences(&events);
    vm.events = events;
}

/// The loudness target, as `crates/app/src/faults.rs` applies it.
fn apply_target(vm: &mut ViewModel, target: Option<(LoudnessTargetKind, Target)>) {
    let Some((kind, target)) = target else {
        return;
    };
    vm.audio.true_peak_limit_dbtp = target.true_peak_dbtp as f32;
    let check = target.check(
        vm.loudness.integrated_lufs.map(f64::from),
        vm.loudness.true_peak_dbtp.map(f64::from),
    );
    let outside = check.integrated == Some(Status::Caution);
    vm.loudness_target = Some(LoudnessTargetView {
        name: kind.label().to_owned(),
        integrated_lufs: target.integrated_lufs as f32,
        tolerance_lu: target.tolerance_lu as f32,
        true_peak_dbtp: target.true_peak_dbtp as f32,
        integrated_caution: outside,
        true_peak_caution: check.true_peak == Some(Status::Caution),
    });
    if outside {
        let event = FaultEvent {
            kind: EventKind::OutOfTarget,
            data: EventData::default(),
            start: vm.loudness.counted_from.unwrap_or(0.0),
            end: Some(DURATION),
        };
        vm.marks.push(Mark {
            seconds: event.start,
            level: event.level(),
        });
        let mut events = std::mem::take(&mut vm.events);
        events.push(event);
        set_events(vm, events);
    }
}
