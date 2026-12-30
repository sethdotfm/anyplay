//! The color overrides on the real player and on an offscreen GL context: the picture that the
//! operator sees, and the frame that the scopes and the view aids read. No window opens.
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod common;
#[path = "common/screen.rs"]
mod screen;

use anyplay_app::app::{bin_scopes, scopes_view};
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::transport::Cmd;
use anyplay_app::video::Surface;
use anyplay_player::live::LiveError;
use anyplay_player::{AudioOut, LIBMPV_LINKED, Options, VideoReport};
use anyplay_probe::{ColorField, ColorOverrides};
use anyplay_scopes::{Aids, Matrix, ScopeData, ScopeKind, SignalRange, TraceMode};
use anyplay_stream::StreamSpec;
use anyplay_ui::model::LutStatus;
use screen::{H, Screen, W, lookup, offscreen};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The 8-bit samples of each test picture. Not gray, so each matrix gives other colors.
const YUV: [f64; 3] = [120.0, 100.0, 160.0];

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }

    /// A lossless picture of `YUV` with these tags. The samples are the same in each file, so
    /// only the tags make two files look different.
    fn clip(&self, name: &str, tags: &str) -> PathBuf {
        let [y, u, v] = YUV;
        let vf = format!("format=yuv444p,geq=lum={y}:cb={u}:cr={v},setparams={tags}");
        // FFmpeg 7 and later convert the samples to limited range when the output names no range.
        let range = if tags.contains("range=pc") {
            "pc"
        } else {
            "tv"
        };
        self.make(name, &vf, &["-c:v", "ffv1", "-color_range", range])
    }

    fn make(&self, name: &str, vf: &str, codec: &[&str]) -> PathBuf {
        let out = self.0.join(name);
        let tool = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let source = format!("color=black:size={W}x{H}:rate=25:duration=2");
        let ok = std::process::Command::new(tool)
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
            .args([&source, "-vf", vf])
            .args(codec)
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "ffmpeg did not make {name}");
        out
    }

    fn invert_cube(&self) -> PathBuf {
        let p = self.0.join("invert.cube");
        let mut text = "LUT_3D_SIZE 2\n".to_owned();
        for i in 0..8 {
            text += &format!("{} {} {}\n", 1 - (i & 1), 1 - (i >> 1 & 1), 1 - (i >> 2));
        }
        std::fs::write(&p, text).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const BT709: &str = "colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv";

/// The app's session with the real player, painted as the window paints it.
struct App<'a> {
    screen: &'a mut Screen,
    session: Session,
    surface: Rc<RefCell<Option<Surface>>>,
}

fn player(surface: &Surface, lut: Option<&Path>) -> Result<Box<dyn Player>, String> {
    let options = Options {
        audio_out: AudioOut::Null,
        lut: lut.map(Path::to_path_buf),
        ..Options::default()
    };
    let p =
        MpvPlayer::windowed(&options, surface, &Default::default()).map_err(|e| e.to_string())?;
    Ok(Box::new(p))
}

impl<'a> App<'a> {
    fn open(screen: &'a mut Screen, file: &Path) -> Self {
        let surface = Rc::new(RefCell::new(None));
        let slot = surface.clone();
        let make = Box::new(move || {
            let s = Surface::new(Default::default(), Arc::new(lookup));
            let p = player(&s, None);
            *slot.borrow_mut() = Some(s);
            p
        });
        let mut app = App {
            screen,
            session: Session::new(make),
            surface,
        };
        app.load(file);
        app
    }

    fn load(&mut self, file: &Path) {
        self.session.open(file);
        self.wait_for_picture();
    }

    fn wait_for_picture(&mut self) {
        let end = Instant::now() + Duration::from_secs(15);
        while self.session.first_frame_time().is_none() {
            assert!(
                Instant::now() < end,
                "no picture: {:?}",
                self.session.state()
            );
            self.step();
        }
        self.settle();
    }

    fn step(&mut self) {
        self.session.poll();
        self.session.file_view();
        if let Some(s) = self.surface.borrow().as_ref() {
            self.screen.paint_with(|area| s.paint_callback(area));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    /// Time for a change of the filters and its redraw.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_millis(300);
        while Instant::now() < end {
            self.step();
        }
    }

    fn set(&mut self, field: ColorField, value: &'static str) {
        self.session.override_color(field, Some(value));
        self.settle();
    }

    fn auto(&mut self) {
        self.session.color_auto();
        self.settle();
    }

    fn picture(&mut self) -> Vec<u8> {
        self.settle();
        self.screen.read()
    }

    /// The middle pixel on the screen.
    fn color(&mut self) -> [u8; 3] {
        middle(&self.picture())
    }

    /// The middle pixel of the frame that the scopes read, and the level of its waveform trace.
    /// This is the path of the app: the read of the surface, then the bins with the matrix of
    /// the session.
    fn scope(&mut self) -> ([u8; 3], usize) {
        let surface = self.surface.borrow().clone().unwrap();
        surface.set_scopes_wanted(true);
        surface.read_scope_again();
        // The first read can still be of the frame before a change.
        let _ = surface.take_scope_frame();
        for _ in 0..200 {
            self.step();
            if let Some(f) = surface.take_scope_frame() {
                let (matrix, range) = self.session.signal();
                let view = scopes_view(&Default::default(), matrix, range);
                let kinds = [ScopeKind::Waveform];
                let data = bin_scopes(&f, &kinds, TraceMode::Mono, view.matrix);
                let Some(ScopeData::Waveform(w)) = data.first() else {
                    panic!("no waveform");
                };
                let level = (0..256).max_by_key(|l| w.count(w.columns / 2, *l)).unwrap();
                let i = (f.height / 2 * f.width + f.width / 2) * 3;
                return ([f.rgb[i], f.rgb[i + 1], f.rgb[i + 2]], level);
            }
        }
        panic!("no frame for the scopes");
    }

    fn end(mut self) {
        let surface = self.surface.borrow_mut().take();
        let ack = surface.as_ref().map(Surface::detach);
        if let Some(s) = &surface {
            s.flush(&self.screen.gl);
        }
        self.session.close();
        drop(ack);
    }
}

fn middle(rgb: &[u8]) -> [u8; 3] {
    let i = ((H / 2 * W + W / 2) * 3) as usize;
    [rgb[i], rgb[i + 1], rgb[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}

/// What `YUV` is in RGB with this matrix and range. The arithmetic of the standards, not mpv's.
fn expected(matrix: &str, full: bool) -> [u8; 3] {
    let (y, u, v) = if full {
        (
            YUV[0] / 255.0,
            (YUV[1] - 128.0) / 255.0,
            (YUV[2] - 128.0) / 255.0,
        )
    } else {
        (
            (YUV[0] - 16.0) / 219.0,
            (YUV[1] - 128.0) / 224.0,
            (YUV[2] - 128.0) / 224.0,
        )
    };
    let rgb = if matrix == "ycgco" {
        // U is Cg and V is Co.
        [y - u + v, y + u, y - u - v]
    } else {
        let (kr, kb) = match matrix {
            "bt.601" => (0.299, 0.114),
            "bt.2020-ncl" => (0.2627, 0.0593),
            _ => (0.2126, 0.0722),
        };
        let r = y + 2.0 * (1.0 - kr) * v;
        let b = y + 2.0 * (1.0 - kb) * u;
        [r, (y - kr * r - kb * b) / (1.0 - kr - kb), b]
    };
    rgb.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn luma(rgb: [u8; 3], matrix: Matrix) -> f32 {
    let w = matrix.weights();
    (0..3).map(|i| f32::from(rgb[i]) * w[i]).sum()
}

fn screen(test: &str) -> Option<Screen> {
    if !LIBMPV_LINKED {
        return None;
    }
    let Some((gl, fbo)) = offscreen() else {
        common::skip(test, "no offscreen GL context");
        return None;
    };
    Some(Screen::new(gl, fbo))
}

/// Each matrix with each range over each kind of file, on a paused frame: the picture is the
/// standard's, and the scope frame and the waveform follow it.
#[test]
#[ignore = "long"]
fn matrix_and_range_change_the_picture_and_the_scope() {
    let name = "matrix_and_range_change_the_picture_and_the_scope";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let files = [
        ("limited.mkv", BT709, "bt.709", false),
        (
            "full.mkv",
            "colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=pc",
            "bt.709",
            true,
        ),
        (
            "ycgco.mkv",
            "colorspace=ycgco:color_primaries=bt709:color_trc=bt709:range=tv",
            "ycgco",
            false,
        ),
    ];
    for (file, tags, own_matrix, own_full) in files {
        let clip = dir.clip(file, tags);
        let bytes = std::fs::read(&clip).unwrap();
        let mut app = App::open(&mut screen, &clip);
        let own = expected(own_matrix, own_full);
        assert!(near(app.color(), own, 2), "{file}: AUTO, not {own:?}");
        assert!(!app.session.transport().playing, "{file} is paused");
        for matrix in ColorField::Matrix.choices() {
            for range in ColorField::Range.choices() {
                app.session.override_color(ColorField::Matrix, Some(matrix));
                app.set(ColorField::Range, range);
                let want = expected(matrix, *range == "full");
                let got = app.color();
                let what = format!("{file} as {matrix} {range}");
                assert!(near(got, want, 2), "{what}: {got:?}, not {want:?}");
                let (frame, level) = app.scope();
                assert!(near(frame, want, 2), "{what}, scope: {frame:?}, {want:?}");
                let trace = luma(want, Matrix::from_tag(matrix));
                assert!(
                    (level as f32 - trace).abs() <= 3.0,
                    "{what}, waveform at {level}, not {trace}"
                );
            }
        }
        app.auto();
        let got = app.color();
        assert!(near(got, own, 2), "{file}: AUTO again {got:?}, not {own:?}");
        app.end();
        assert_eq!(std::fs::read(&clip).unwrap(), bytes, "{file} changed");
    }
}

/// An override gives the same picture as a file that has the value as its tag.
#[test]
#[ignore = "long"]
fn an_override_looks_like_a_file_with_that_tag() {
    let name = "an_override_looks_like_a_file_with_that_tag";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let tags = |primaries: &str, transfer: &str| {
        format!("colorspace=bt709:color_primaries={primaries}:color_trc={transfer}:range=tv")
    };
    let sdr = dir.clip("sdr.mkv", &tags("bt709", "bt709"));
    let pq = dir.clip("pq.mkv", &tags("bt2020", "smpte2084"));
    let same = |screen: &mut Screen, file: &Path| {
        let mut app = App::open(screen, file);
        let c = app.color();
        app.end();
        c
    };
    // Values of a wide or HDR file on an SDR file.
    for (field, value, primaries, transfer) in [
        (ColorField::Primaries, "bt.2020", "bt2020", "bt709"),
        (ColorField::Primaries, "display-p3", "smpte432", "bt709"),
        (ColorField::Primaries, "dci-p3", "smpte431", "bt709"),
        (ColorField::Transfer, "pq", "bt709", "smpte2084"),
        (ColorField::Transfer, "hlg", "bt709", "arib-std-b67"),
    ] {
        let tagged = dir.clip("tagged.mkv", &tags(primaries, transfer));
        let want = same(&mut screen, &tagged);
        let mut app = App::open(&mut screen, &sdr);
        let plain = app.color();
        assert!(!near(plain, want, 3), "{value} has nothing to show");
        app.set(field, value);
        let got = app.color();
        assert!(near(got, want, 2), "{value}: {got:?}, not {want:?}");
        let (frame, _) = app.scope();
        assert!(near(frame, want, 2), "{value}, scope: {frame:?}");
        app.auto();
        assert!(near(app.color(), plain, 1), "{value}: AUTO again");
        app.end();
    }
    // An HDR file read as SDR: no tone mapping is left.
    let want = same(&mut screen, &sdr);
    let mut app = App::open(&mut screen, &pq);
    let hdr = app.color();
    assert!(!near(hdr, want, 3));
    app.session
        .override_color(ColorField::Primaries, Some("bt.709"));
    app.set(ColorField::Transfer, "bt.1886");
    let got = app.color();
    assert!(near(got, want, 2), "HDR as SDR: {got:?}, not {want:?}");
    assert!(near(app.scope().0, want, 2));
    app.auto();
    assert!(near(app.color(), hdr, 1), "HDR again");
    app.end();
}

/// The LUT meets the picture after the override, in the filter and in the shader, and the
/// change between the two forms loses neither.
#[test]
#[ignore = "long"]
fn the_lut_follows_an_override() {
    let name = "the_lut_follows_an_override";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let cube = dir.invert_cube();
    let ycgco = "colorspace=ycgco:color_primaries=bt709:color_trc=bt709:range=tv";
    for (file, tags) in [("filter.mkv", BT709), ("shader.mkv", ycgco)] {
        let clip = dir.clip(file, tags);
        let mut app = App::open(&mut screen, &clip);
        app.session.set_lut(Some(&cube));
        for (matrix, range) in [
            ("ycgco", "limited"),
            ("bt.601", "limited"),
            ("ycgco", "full"),
            ("bt.709", "full"),
            ("bt.2020-ncl", "limited"),
        ] {
            app.session.override_color(ColorField::Matrix, Some(matrix));
            // BT.2020 as matrix makes mpv assume BT.2020 primaries, which would map after the LUT.
            app.session
                .override_color(ColorField::Primaries, Some("bt.709"));
            app.set(ColorField::Range, range);
            let want = expected(matrix, range == "full").map(|c| 255 - c);
            let got = app.color();
            let what = format!("{file} as {matrix} {range}");
            assert!(near(got, want, 3), "{what}: {got:?}, not {want:?}");
            assert_eq!(app.session.lut_status(), Some(LutStatus::Applied), "{what}");
            assert!(near(app.scope().0, want, 3), "{what}, scope");
        }
        // The LUT goes and the override stays.
        app.session.set_lut(None);
        let want = expected("bt.2020-ncl", false);
        let got = app.color();
        assert!(near(got, want, 2), "{file}, no LUT: {got:?}, not {want:?}");
        app.end();
    }
}

/// A still from FFmpeg takes the overrides that it has tags for. RGB has no matrix.
#[test]
#[ignore = "long"]
fn a_still_takes_an_override() {
    let name = "a_still_takes_an_override";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let one = |codec: &'static str| ["-frames:v", "1", "-c:v", codec, "-qmin", "1", "-q:v", "1"];
    let [y, u, v] = YUV;
    let jpg = dir.make(
        "still.jpg",
        &format!("format=yuv444p,geq=lum={y}:cb={u}:cr={v},setparams=range=pc,format=yuvj444p"),
        &one("mjpeg"),
    );
    let mut app = App::open(&mut screen, &jpg);
    let plain = app.color();
    assert!(near(plain, expected("bt.601", true), 4), "{plain:?}");
    app.set(ColorField::Matrix, "bt.709");
    let got = app.color();
    assert!(near(got, expected("bt.709", true), 4), "{got:?}");
    assert!(near(app.scope().0, got, 2));
    app.auto();
    assert!(near(app.color(), plain, 1));
    app.end();

    let png = dir.make(
        "still.png",
        "format=rgb24,geq=r=180:g=120:b=60",
        &one("png"),
    );
    let mut app = App::open(&mut screen, &png);
    let plain = app.color();
    app.session
        .override_color(ColorField::Matrix, Some("bt.601"));
    app.set(ColorField::Range, "limited");
    assert_eq!(app.color(), plain, "RGB has no matrix and no limited range");
    assert_eq!(app.session.signal().1, Some("full"));
    app.set(ColorField::Transfer, "pq");
    assert!(!near(app.color(), plain, 5), "the transfer applies");
    app.end();
}

/// A picture with an edge, moving: the position and the play state stay, and the next file
/// starts with its own tags.
#[test]
#[ignore = "long"]
fn an_override_keeps_the_place_and_ends_with_the_file() {
    let name = "an_override_keeps_the_place_and_ends_with_the_file";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let clip = dir.clip("first.mkv", BT709);
    let next = dir.clip("next.mkv", BT709);
    let mut app = App::open(&mut screen, &clip);
    app.session.command(Cmd::SeekTo(1.0), 0.0);
    app.settle();
    let at = app.session.transport().position;
    assert!((at - 1.0).abs() < 0.05, "{at}");
    app.set(ColorField::Matrix, "ycgco");
    assert!(near(app.color(), expected("ycgco", false), 2));
    let after = app.session.transport();
    assert!(!after.playing && (after.position - at).abs() < 0.021);
    app.load(&next);
    let got = app.color();
    assert!(
        near(got, expected("bt.709", false), 2),
        "next file: {got:?}"
    );
    app.end();
}

/// The real player, and a connection that a test can cut.
struct Cut {
    player: Box<dyn Player>,
    lost: Rc<Cell<bool>>,
}

impl Player for Cut {
    fn load(&mut self, path: &Path) -> Result<(), String> {
        self.player.load(path)
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        let mut events = self.player.poll();
        if self.lost.take() {
            events.push(PlayerEvent::LiveFailed(LiveError::Other(
                "the source is gone".into(),
            )));
        }
        events
    }
    fn picture(&self) -> Option<PictureInfo> {
        self.player.picture()
    }
    fn video_report(&mut self) -> Option<VideoReport> {
        self.player.video_report()
    }
    fn set_color(&mut self, o: &ColorOverrides) {
        self.player.set_color(o);
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.player.release()
    }
}

/// The live path with a file as the source: the override shows on the next frames, and a
/// connection that comes back has it again. A camera and a network are not in this test.
#[test]
#[ignore = "long"]
fn a_live_source_keeps_an_override_over_a_reconnect() {
    let name = "a_live_source_keeps_an_override_over_a_reconnect";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let clip = dir.clip("source.mkv", BT709);
    let surface = Rc::new(RefCell::new(None));
    let (slot, count) = (surface.clone(), Rc::new(RefCell::new(0)));
    let opened = count.clone();
    let lost = Rc::new(Cell::new(false));
    let cut = lost.clone();
    let session = Session::new(Box::new(|| Err("no file".into()))).with_streams(Box::new(
        move |_: &StreamSpec| {
            let s = Surface::new(Default::default(), Arc::new(lookup));
            let mut p = player(&s, None)?;
            p.load(&clip)?;
            *slot.borrow_mut() = Some(s);
            *opened.borrow_mut() += 1;
            Ok(Box::new(Cut {
                player: p,
                lost: cut.clone(),
            }) as Box<dyn Player>)
        },
    ));
    let mut app = App {
        screen: &mut screen,
        session,
        surface,
    };
    app.session
        .open_stream(StreamSpec::parse("rtsp://192.0.2.3/live").unwrap());
    let until = |app: &mut App, what: &str, done: &dyn Fn(&App) -> bool| {
        let end = Instant::now() + Duration::from_secs(15);
        while !done(app) {
            assert!(Instant::now() < end, "{what}: {:?}", app.session.state());
            app.session.poll_stream(Instant::now());
            app.step();
        }
    };
    until(&mut app, "a picture", &|a| {
        a.session.video_report().is_some()
    });
    assert!(matches!(app.session.state(), State::Live(_)));
    app.set(ColorField::Matrix, "bt.601");
    assert!(near(app.color(), expected("bt.601", false), 2));
    assert!(near(app.scope().0, expected("bt.601", false), 2));
    lost.set(true);
    until(&mut app, "a reconnect", &|a| {
        *count.borrow() >= 2 && a.session.video_report().is_some()
    });
    let got = app.color();
    assert!(near(got, expected("bt.601", false), 2), "{got:?}");
    assert_eq!(app.session.signal().0, Some("bt.601"));
    app.end();
}

/// A developed photo has its color from the develop. The player leaves it alone.
#[test]
#[ignore = "long"]
fn a_photo_keeps_its_own_color() {
    let name = "a_photo_keeps_its_own_color";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/photo.dng");
    assert!(photo.exists(), "run `cargo xtask gen-media` first");
    let mut app = App::open(&mut screen, &photo);
    let plain = app.picture();
    assert_eq!(app.session.color_overrides(), None);
    app.session.override_color(ColorField::Range, Some("full"));
    // Past the session's rule, the player holds the same one.
    let set = ColorOverrides {
        transfer: Some("pq"),
        ..Default::default()
    };
    app.session.player_mut().unwrap().set_color(&set);
    assert_eq!(app.picture(), plain);
    app.end();
}

/// False color takes its luma from the matrix in use.
#[test]
#[ignore = "long"]
fn false_color_follows_the_matrix_in_use() {
    let name = "false_color_follows_the_matrix_in_use";
    let Some(mut screen) = screen(name) else {
        return;
    };
    let dir = Dir::new(name);
    let clip = dir.clip("aids.mkv", BT709);
    let mut app = App::open(&mut screen, &clip);
    let aids = Aids {
        false_color: true,
        ..Aids::default()
    };
    for (matrix, range) in [("bt.709", "limited"), ("bt.601", "full"), ("ycgco", "full")] {
        app.session.override_color(ColorField::Matrix, Some(matrix));
        app.set(ColorField::Range, range);
        let (m, r) = app.session.signal();
        let view = scopes_view(&Default::default(), m, r);
        assert_eq!(view.matrix, Matrix::from_tag(matrix));
        assert_eq!(view.range, SignalRange::from_tag(range));
        let shown = expected(matrix, range == "full");
        let ire = luma(shown, view.matrix) / 2.55;
        let surface = app.surface.borrow().clone().unwrap();
        surface.set_aids(aids, view.matrix, 1.0);
        let got = app.color();
        surface.set_aids(Aids::default(), view.matrix, 1.0);
        let want = anyplay_scopes::Band::of(ire).map_or([(ire * 2.55).round() as u8; 3], |b| {
            let c = anyplay_ui::panels::view_aids::false_color(b);
            [c.r(), c.g(), c.b()]
        });
        assert!(
            near(got, want, 4),
            "{matrix} {range}: {got:?}, not {want:?} ({ire} IRE)"
        );
    }
    app.end();
}
