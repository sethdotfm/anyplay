//! The pictures of a backward play from the ring, on the app's own paint (SPEC 7.12): each one
//! is the picture that an exact seek to its time shows, with the LUT, captions, view aids and
//! scopes. The ring runs with `RingRule::always`, so the speed of the machine does not matter.
#![cfg(any(target_os = "macos", target_os = "linux"))]

#[path = "common/screen.rs"]
mod screen;

use anyplay_app::audio::AudioCmd;
use anyplay_app::session::Player;
use anyplay_app::transport::Cmd;
use anyplay_app::video::{ScopeFrame, Surface, alpha_parts};
use anyplay_player::options::RING_PICTURE_BYTES;
use anyplay_player::{AudioOut, LIBMPV_LINKED, Options, RingRule};
use anyplay_probe::ColorOverrides;
use anyplay_scopes::{Aids, Matrix};
use anyplay_ui::model::{AlphaBackground, AlphaView};
use eframe::egui;
use screen::{Open, Screen, lookup, offscreen, offscreen_of};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// One GL context at a time, and one user of the decoder.
fn lock() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("anyplay-ring-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    /// Six seconds at 25 fps, each frame with a level of its own over a ramp with an edge, and a
    /// tone. One keyframe in the middle, which the ring must cross.
    fn clip(&self, name: &str, codec: &str) -> PathBuf {
        let file = self.0.join(name);
        let level = "mod(N*37\\,200)";
        let luma =
            format!("if(lt(Y\\,H/3)\\,{level}\\,if(lt(Y\\,2*H/3)\\,X*255/W\\,gt(X\\,W/2)*128))");
        let picture = format!(
            "color=black:s=160x90:r=25:d=6,format=yuv444p,geq=lum='{luma}':cb=128+X/4:cr=128-Y/4"
        );
        let mut args = vec![
            "-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &picture,
        ];
        args.extend(["-f", "lavfi", "-i", "sine=1000:r=48000:d=6"]);
        args.extend(codec.split_whitespace());
        args.extend(["-g", "75", "-c:a", "pcm_s16le"]);
        let tool = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let made = std::process::Command::new(tool)
            .args(args)
            .arg(&file)
            .status();
        assert!(made.unwrap().success(), "{name}");
        file
    }

    /// 20 seconds at 25 fps with one keyframe in 250 frames, as `scrub_hd_gop250.mp4`.
    fn long_gop(&self, (w, h): (u32, u32)) -> PathBuf {
        let file = self.0.join(format!("{w}.mp4"));
        let picture = format!("testsrc2=size={w}x{h}:rate=25:duration=20");
        let codec = "-c:v libx264 -preset veryfast -g 250 -keyint_min 250 -sc_threshold 0 -bf 2";
        let tool = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let made = std::process::Command::new(tool)
            .args([
                "-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &picture,
            ])
            .args(codec.split_whitespace())
            .args(["-pix_fmt", "yuv420p"])
            .arg(&file)
            .status();
        assert!(made.unwrap().success());
        file
    }

    /// Red and blue change places, which no other part of the picture path does.
    fn cube(&self) -> PathBuf {
        let mut text = String::from("LUT_3D_SIZE 2\n");
        for i in 0..8 {
            text += &format!("{} {} {}\n", i >> 2 & 1, i >> 1 & 1, i & 1);
        }
        let file = self.0.join("swap.cube");
        std::fs::write(&file, text).unwrap();
        file
    }

    /// A cue of its own for each 120 ms, so three frames next to each other never share all.
    fn captions(&self) -> PathBuf {
        let at = |ms: u32| format!("00:00:{:02},{:03}", ms / 1000, ms % 1000);
        let text: String = (0..50)
            .map(|i| {
                let bar = "#".repeat(1 + i as usize % 7);
                format!(
                    "{}\n{} --> {}\n{bar}\n\n",
                    i + 1,
                    at(i * 120),
                    at(i * 120 + 119)
                )
            })
            .collect();
        let file = self.0.join("cues.srt");
        std::fs::write(&file, text).unwrap();
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A place on an edge of the ramp can round one level up or down in two draws of one frame. The
/// frames of the clips are 37 levels or more apart.
fn differ(a: &[u8], b: &[u8]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 1)
}

/// How the test paints: the plain picture, or both views of a track with alpha.
type Paint = fn(&mut Screen, &Open);

fn plain(screen: &mut Screen, open: &Open) {
    screen.paint(open);
}

fn split(screen: &mut Screen, open: &Open) {
    screen.paint_with(|area| {
        let parts = alpha_parts(
            area,
            16.0 / 9.0,
            AlphaView::Split,
            AlphaBackground::White,
            1.0,
        );
        open.surface.alpha_callback(area, parts)
    });
}

struct Play {
    screen: Screen,
    open: Open,
    t0: Instant,
    paint: Paint,
}

/// The seconds of the readout, and what was on screen then.
struct Shown {
    at: f64,
    picture: Vec<u8>,
}

impl Play {
    fn new(file: &Path, lut: Option<&Path>, paint: Paint) -> Option<Play> {
        if !LIBMPV_LINKED {
            return None;
        }
        let Some((gl, fbo)) = offscreen() else {
            eprintln!("skipped: no GL context");
            return None;
        };
        let mut screen = Screen::new(gl, fbo);
        let mut open = screen.open(file, lut);
        open.player.set_ring_rule(RingRule::always());
        Some(Play {
            screen,
            open,
            t0: Instant::now(),
            paint,
        })
    }

    /// The clock of the window starts before that of the player, as in the app.
    fn now(&self) -> f64 {
        100.0 + self.t0.elapsed().as_secs_f64()
    }

    fn command(&mut self, cmd: Cmd) {
        let now = self.now();
        self.open.player.command(cmd, now);
    }

    /// One update as the app does it.
    fn update(&mut self) {
        self.open.player.poll();
        self.open.player.tick(self.now());
        (self.paint)(&mut self.screen, &self.open);
        std::thread::sleep(Duration::from_millis(3));
    }

    fn update_until(&mut self, what: &str, done: impl Fn(&Play) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < end, "{what}: not in 20 s");
            self.update();
        }
    }

    fn at(&self) -> f64 {
        self.open.player.transport().position
    }

    /// The number of the frame on screen. mpv names the target of a seek, a quarter frame early,
    /// until it has the frame.
    fn frame(&self) -> i64 {
        (self.at() * 25.0).round() as i64
    }

    /// The picture of an exact seek, once it stands still.
    fn seek(&mut self, at: f64) -> Vec<u8> {
        self.command(Cmd::SeekTo(at));
        let end = Instant::now() + Duration::from_secs(20);
        let (mut last, mut since) = (Vec::new(), Instant::now());
        while since.elapsed() < Duration::from_millis(120) {
            assert!(Instant::now() < end, "the seek to {at} did not end");
            self.update();
            let now = self.screen.read();
            if now != last || (self.at() - at).abs() > 0.02 {
                (last, since) = (now, Instant::now());
            }
        }
        last
    }

    fn start_ring(&mut self, from: f64) {
        self.seek(from);
        self.command(Cmd::PlayBackward);
        self.update_until("the ring", |p| p.open.player.ring_play());
    }

    /// Plays backward from the ring down to `to` seconds and gives each new picture on screen.
    fn backward(&mut self, from: f64, to: f64) -> Vec<Shown> {
        self.start_ring(from);
        let mut shown: Vec<Shown> = Vec::new();
        let end = Instant::now() + Duration::from_secs(40);
        while self.at() > to {
            assert!(Instant::now() < end, "stands at {}", self.at());
            assert!(
                self.open.player.ring_play(),
                "left the ring at {}",
                self.at()
            );
            self.update();
            let at = self.at();
            let bytes = self.open.surface.ring_bytes();
            assert!(bytes > 0 && bytes <= RING_PICTURE_BYTES, "{bytes}");
            if shown.last().is_none_or(|s| s.at != at) {
                shown.push(Shown {
                    at,
                    picture: self.screen.read(),
                });
            }
        }
        self.command(Cmd::Pause);
        shown
    }

    /// Each picture of the ring is the one of an exact seek, and no frame is left out.
    fn check(&mut self, name: &str, from: f64, to: f64) {
        let shown = self.backward(from, to);
        let frame = |at: f64| (at * 25.0).round() as i64;
        let frames: Vec<i64> = shown.iter().map(|s| frame(s.at)).collect();
        assert!(
            frames.windows(2).all(|w| w[1] == w[0] - 1),
            "{name}: {frames:?}"
        );
        assert!(frames.len() > 20, "{name}: {frames:?}");
        let wrong: Vec<i64> = shown
            .iter()
            .filter(|s| differ(&self.seek(s.at), &s.picture))
            .map(|s| frame(s.at))
            .collect();
        assert!(
            wrong.is_empty(),
            "{name}: frames with another picture: {wrong:?}"
        );
        let other = shown
            .windows(2)
            .filter(|w| differ(&w[0].picture, &w[1].picture))
            .count();
        assert_eq!(
            other,
            shown.len() - 1,
            "{name}: the clip changes on each frame"
        );
    }

    fn close(mut self) {
        self.screen.close(self.open);
    }
}

const H264: &str = "-c:v libx264 -preset veryfast -pix_fmt yuv420p -sc_threshold 0";

#[test]
#[ignore = "long"]
fn ring_pictures_are_those_of_exact_seeks() {
    let _g = lock();
    let dir = Folder::new("plain");
    let Some(mut play) = Play::new(&dir.clip("plain.mov", H264), None, plain) else {
        return;
    };
    // Across the keyframe at 3 s.
    play.check("plain", 3.6, 2.5);
    play.close();
}

#[test]
#[ignore = "long"]
fn ring_pictures_have_the_lut_as_a_filter_and_as_a_shader() {
    let _g = lock();
    let dir = Folder::new("lut");
    let cube = dir.cube();
    // The filter cannot take YCgCo, so that clip gets the shader (ADR 0012).
    let ycgco = "-c:v ffv1 -vf format=yuv444p,setparams=colorspace=ycgco";
    for (name, codec) in [("filter.mov", H264), ("shader.mkv", ycgco)] {
        let clip = dir.clip(name, codec);
        let Some(mut play) = Play::new(&clip, None, plain) else {
            return;
        };
        let before = play.seek(3.2);
        play.open.player.set_lut(Some(&cube));
        play.open.surface.request_redraw();
        play.update();
        assert!(
            play.seek(3.2) != before,
            "{name}: the LUT changes the picture"
        );
        play.check(name, 3.6, 2.6);
        // A LUT that comes during the ring shows at once, and no old copy shows after it.
        play.open.player.set_lut(None);
        play.open.surface.request_redraw();
        play.start_ring(3.6);
        play.open.player.set_lut(Some(&cube));
        play.open.surface.request_redraw();
        play.update();
        assert!(
            !play.open.player.ring_play(),
            "{name}: the copies are stale"
        );
        play.update_until("the ring again", |p| p.open.player.ring_play());
        play.command(Cmd::Pause);
        play.check(name, 3.6, 2.6);
        play.close();
    }
}

#[test]
#[ignore = "long"]
fn ring_pictures_have_the_color_override() {
    let _g = lock();
    let dir = Folder::new("color");
    let clip = dir.clip("color.mov", H264);
    let Some(mut play) = Play::new(&clip, None, plain) else {
        return;
    };
    let before = play.seek(3.2);
    let full = ColorOverrides {
        range: Some("full"),
        ..ColorOverrides::default()
    };
    play.start_ring(3.6);
    // An override that comes during the ring shows at once, and no old copy shows after it.
    play.open.player.set_color(&full);
    play.open.surface.request_redraw();
    play.update();
    assert!(!play.open.player.ring_play(), "the copies are stale");
    play.update_until("the ring again", |p| p.open.player.ring_play());
    play.command(Cmd::Pause);
    assert!(play.seek(3.2) != before, "the override changes the picture");
    play.check("override", 3.6, 2.6);
    play.close();
}

#[test]
#[ignore = "long"]
fn ring_pictures_have_the_caption_of_their_time() {
    let _g = lock();
    let dir = Folder::new("captions");
    let Some(mut play) = Play::new(&dir.clip("captions.mov", H264), None, plain) else {
        return;
    };
    let before = play.seek(3.2);
    play.open.player.add_captions(&dir.captions()).unwrap();
    let track = play.open.player.caption_tracks().last().unwrap().id;
    play.open.player.set_captions(Some(track), true);
    assert!(play.seek(3.2) != before, "a cue shows");
    play.check("captions", 3.6, 2.5);
    play.close();
}

#[test]
#[ignore = "long"]
fn ring_pictures_go_through_the_view_aids_and_the_scopes() {
    let _g = lock();
    let dir = Folder::new("aids");
    let Some(mut play) = Play::new(&dir.clip("aids.mov", H264), None, plain) else {
        return;
    };
    for (name, false_color, peaking) in [("false color", true, false), ("peaking", false, true)] {
        let before = play.seek(3.2);
        let aids = Aids {
            false_color,
            peaking,
            ..Aids::default()
        };
        play.open.surface.set_aids(aids, Matrix::Bt709, 1.0);
        assert!(play.seek(3.2) != before, "{name}");
        play.check(name, 3.6, 2.6);
        play.open
            .surface
            .set_aids(Aids::default(), Matrix::Bt709, 1.0);
    }
    // The scopes read 20 times a second at most: each frame they got is one that was on screen,
    // and the last one is the picture of the stop.
    play.open.surface.set_scopes_wanted(true);
    play.start_ring(3.6);
    let mut read: Vec<ScopeFrame> = Vec::new();
    while play.at() > 2.8 {
        play.update();
        read.extend(play.open.surface.take_scope_frame());
    }
    assert!(play.open.player.ring_play());
    assert!(read.len() > 3, "{} scope frames", read.len());
    play.command(Cmd::Pause);
    let end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < end {
        play.update();
        read.extend(play.open.surface.take_scope_frame());
    }
    let stopped = play.at();
    let mut levels = Vec::new();
    for f in &read {
        // The top third has one level, that of the frame.
        let i = (f.width * (f.height / 6) + f.width / 2) * 3;
        levels.push(f.rgb[i + 1]);
    }
    let mut known = Vec::new();
    for n in (stopped * 25.0).round() as i64..=90 {
        play.seek(n as f64 / 25.0);
        play.open.surface.take_scope_frame();
        play.open.surface.read_scope_again();
        play.update_until("a scope frame", |_| true);
        let f = loop {
            play.update();
            if let Some(f) = play.open.surface.take_scope_frame() {
                break f;
            }
        };
        known.push(f.rgb[(f.width * (f.height / 6) + f.width / 2) * 3 + 1]);
    }
    let mut from = known.len();
    for level in &levels {
        // Downwards in time: each read is at or below the one before.
        let at = known[..from].iter().rposition(|k| k == level);
        from = at.unwrap_or_else(|| panic!("level {level} of {levels:?} not in {known:?}")) + 1;
    }
    assert_eq!(levels.last(), known.first(), "the frame of the stop");
    play.close();
}

#[test]
#[ignore = "long"]
fn ring_pictures_have_their_alpha() {
    let _g = lock();
    let dir = Folder::new("alpha");
    let codec = "-c:v prores_ks -profile:v 4444 -pix_fmt yuva444p10 -vf \
                 format=yuva444p,geq=lum='lum(X\\,Y)':cb='cb(X\\,Y)':cr='cr(X\\,Y)':a='mod(X*3+N*11\\,256)'";
    let Some(mut play) = Play::new(&dir.clip("alpha.mov", codec), None, split) else {
        return;
    };
    play.check("alpha", 3.6, 2.6);
    play.close();
}

/// The picture keeps its place in time and is never black while the window changes its size.
#[test]
#[ignore = "long"]
fn a_new_size_keeps_the_picture_of_the_ring() {
    let _g = lock();
    let dir = Folder::new("size");
    let Some(mut play) = Play::new(&dir.clip("size.mov", H264), None, plain) else {
        return;
    };
    play.start_ring(5.6);
    let mut last = play.frame();
    for size in [(120, 68), (160, 90), (64, 36), (150, 84), (160, 90)] {
        play.screen.size = size;
        for _ in 0..25 {
            play.update();
            let picture = play.screen.read();
            // The ramp in the middle is bright on its right end in each frame.
            let i = ((size.1 / 2 * size.0 + size.0 * 9 / 10) * 3 + 1) as usize;
            assert!(picture[i] > 150, "{size:?}: {}", picture[i]);
            assert!(play.frame() <= last, "from {last} to {}", play.frame());
            last = play.frame();
        }
    }
    play.update_until("the ring at the last size", |p| p.open.player.ring_play());
    play.close();
}

#[test]
#[ignore = "long"]
fn the_ring_frees_its_textures_when_it_ends() {
    let _g = lock();
    let dir = Folder::new("free");
    let clip = dir.clip("free.mov", H264);
    let Some(mut play) = Play::new(&clip, None, plain) else {
        return;
    };
    for cmd in [
        Cmd::Pause,
        Cmd::Play,
        Cmd::SeekTo(1.0),
        Cmd::Scrub(1.0),
        Cmd::GoToStart,
        Cmd::GoToEnd,
        Cmd::Restart,
        Cmd::StepBack,
        Cmd::SetSpeed(-4.0),
    ] {
        play.start_ring(4.5);
        assert!(play.open.surface.ring_bytes() > 0, "{cmd:?}");
        play.command(cmd);
        play.screen.paint(&play.open);
        assert_eq!(play.open.surface.ring_bytes(), 0, "{cmd:?}");
        play.command(Cmd::Pause);
    }
    // A hidden window has no paint, so it asks for one.
    play.start_ring(4.5);
    play.open.player.set_hidden(true);
    let now = play.now();
    play.open.player.tick(now);
    assert!(
        play.open.surface.has_pending(),
        "the textures wait for a paint"
    );
    play.screen.paint(&play.open);
    assert_eq!(play.open.surface.ring_bytes(), 0, "hidden");
    assert!(!play.open.surface.has_pending());
    play.open.player.set_hidden(false);
    play.command(Cmd::Pause);
    // Another file opens over it, on the same surface.
    play.start_ring(4.5);
    let surface = play.open.surface.clone();
    let old = play.open.player.release();
    play.screen.paint_with(|area| surface.paint_callback(area));
    assert_eq!(surface.ring_bytes(), 0, "a new file");
    let options = Options {
        audio_out: AudioOut::Null,
        ..Options::default()
    };
    let mut open = play.screen.open_with(&surface, &clip, &options);
    old.unwrap().join().unwrap();
    open.player.set_ring_rule(RingRule::always());
    let mut play = Play { open, ..play };
    play.start_ring(4.5);
    assert!(surface.ring_bytes() > 0);
    play.close();
    assert_eq!(surface.ring_bytes(), 0, "close");
}

/// The meters show no level in a backward play, and a stop measures the place on screen, not the
/// place that the ring decoded last.
#[test]
#[ignore = "long"]
fn the_meters_stay_off_and_come_back_at_the_place_on_screen() {
    let _g = lock();
    let dir = Folder::new("meters");
    let Some(mut play) = Play::new(&dir.clip("meters.mov", H264), None, plain) else {
        return;
    };
    let bars = |p: &Play| -> Vec<f32> {
        let audio = p.open.player.audio().unwrap();
        audio.channels.iter().map(|c| c.bar_db).collect()
    };
    play.update_until("a level", |p| bars(p).iter().any(|b| *b > -30.0));
    play.open.player.audio_command(AudioCmd::Reset);
    play.start_ring(5.5);
    // The bars of the place before fall first.
    let from = play.at();
    while play.at() > 1.5 {
        play.update();
        if play.at() < from - 2.5 {
            let now = bars(&play);
            assert!(now.iter().all(|b| *b < -50.0), "{now:?} at {}", play.at());
        }
    }
    assert!(play.open.player.ring_play());
    let audio = play.open.player.audio().unwrap();
    assert!(audio.events.is_empty(), "{:?}", audio.events);
    play.command(Cmd::Pause);
    let (stopped, frame) = (play.at(), play.frame());
    play.update_until("a level at the stop", |p| {
        bars(p).iter().any(|b| *b > -30.0)
    });
    assert_eq!(play.frame(), frame);
    // The sound measured is of the picture on screen.
    let heard = play.open.player.audio_pts().unwrap();
    assert!(
        (heard - stopped).abs() < 0.2,
        "sound of {heard} at {stopped}"
    );
    play.close();
}

/// By hand, on the machine to judge: how fast backward play of a long GOP is, as the app does it,
/// with HARDWARE DECODE on and off. It asserts nothing on speed.
/// `ANYPLAY_BY_HAND=1 cargo test --release -p anyplay --test ring_picture \
/// backward_play_by_hand -- --ignored --nocapture`
#[test]
#[ignore = "long"]
fn backward_play_by_hand() {
    // `cargo xtask test-long` runs every ignored test, and this one means nothing on a runner.
    if std::env::var_os("ANYPLAY_BY_HAND").is_none() {
        return;
    }
    let _g = lock();
    let dir = Folder::new("hand");
    for (label, size) in [("HD", (1920, 1080)), ("UHD", (3840, 2160))] {
        let clip = dir.long_gop(size);
        for hwdec in [true, false] {
            for speed in [1.0, 2.0] {
                measure(label, &clip, size, hwdec, speed);
            }
        }
    }
}

/// Four seconds of backward play from 15 s, with a paint at 120 Hz.
fn measure(label: &str, clip: &Path, size: (u32, u32), hwdec: bool, speed: f32) {
    let Some((gl, fbo)) = offscreen_of(size) else {
        panic!("no GL context");
    };
    let mut screen = Screen::new(gl, fbo);
    screen.size = size;
    let options = Options {
        audio_out: AudioOut::Null,
        hwdec,
        ..Options::default()
    };
    let surface = Surface::new(egui::Context::default(), Arc::new(lookup));
    let open = screen.open_with(&surface, clip, &options);
    let mut play = Play {
        screen,
        open,
        t0: Instant::now(),
        paint: plain,
    };
    play.command(Cmd::SeekTo(15.0));
    let landed = |p: &Play| (p.at() - 15.0).abs() < 0.02;
    play.update_until("the start", landed);
    for _ in 0..100 {
        play.update();
    }
    play.command(Cmd::SetSpeed(-speed));
    play.command(Cmd::PlayBackward);
    let start = Instant::now();
    let (mut shown, mut last, mut gap) = (0u32, play.frame(), 0.0f64);
    let (mut changed, mut ring_from, mut in_ring, mut most) = (0.0, None, 0u32, 0u64);
    let mut paints = 0u32;
    while start.elapsed() < Duration::from_secs(4) {
        play.open.player.poll();
        play.open.player.tick(play.now());
        (play.paint)(&mut play.screen, &play.open);
        play.screen.finish();
        let now = start.elapsed().as_secs_f64();
        let ring = play.open.player.ring_play();
        if ring && ring_from.is_none() {
            ring_from = Some(now);
        }
        most = most.max(play.open.surface.ring_bytes());
        let frame = play.frame();
        if frame != last {
            shown += 1;
            in_ring += u32::from(ring);
            gap = gap.max(now - changed);
            (last, changed) = (frame, now);
        }
        paints += 1;
        let next = Duration::from_secs_f64(f64::from(paints) / 120.0);
        std::thread::sleep(next.saturating_sub(start.elapsed()));
    }
    let ring_s = ring_from.map_or(0.0, |t| 4.0 - t);
    let (seek, picture) = play.open.player.ring_pace();
    println!(
        "{label} {speed}x, decode {}: {:.1} pictures/s, worst gap {:.0} ms, ring {}, \
         {:.1} pictures/s in it, at most {} MB; seek {:.1} ms, picture {:.1} ms, {paints} paints",
        if hwdec { "hardware" } else { "software" },
        f64::from(shown) / 4.0,
        gap * 1000.0,
        ring_from.map_or("never".into(), |t| format!("from {t:.2} s")),
        if ring_s > 0.0 {
            f64::from(in_ring) / ring_s
        } else {
            0.0
        },
        most >> 20,
        seek * 1000.0,
        picture * 1000.0,
    );
    play.close();
}
