//! The LUT on each format that AnyPlay opens: the app's player on an offscreen GL context, with
//! the picture read back. No window opens.
#![cfg(target_os = "macos")]

mod common;

use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, PlayerEvent};
use anyplay_app::video::Surface;
use anyplay_player::{AudioOut, LIBMPV_LINKED, Options};
use anyplay_ui::model::LutStatus;
use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const W: u32 = 160;
const H: u32 = 90;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut *mut c_void, n: *mut i32) -> i32;
    fn CGLCreateContext(pix: *mut c_void, share: *mut c_void, ctx: *mut *mut c_void) -> i32;
    fn CGLDestroyPixelFormat(pix: *mut c_void) -> i32;
    fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
}

fn lookup(name: &CStr) -> *const c_void {
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void }
}

/// A current offscreen 3.2 core context with an FBO that stands in for the window.
fn offscreen() -> Option<(Arc<glow::Context>, glow::NativeFramebuffer)> {
    let attribs: [i32; 4] = [99, 0x3200, 73, 0]; // OpenGLProfile 3.2 core, Accelerated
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
        let tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            W as i32,
            H as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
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
        Some((Arc::new(gl), fbo))
    }
}

struct Screen {
    gl: Arc<glow::Context>,
    fbo: glow::NativeFramebuffer,
    painter: egui_glow::Painter,
}

struct Open {
    player: Box<MpvPlayer>,
    surface: Surface,
    first_frame: bool,
}

impl Screen {
    fn open(&mut self, file: &Path, lut: Option<&Path>) -> Open {
        let surface = Surface::new(egui::Context::default(), Arc::new(lookup));
        let options = Options {
            audio_out: AudioOut::Null,
            lut: lut.map(Path::to_path_buf),
            ..Options::default()
        };
        let player = MpvPlayer::windowed(&options, &surface, &egui::Context::default()).unwrap();
        let mut open = Open {
            player: Box::new(player),
            surface,
            first_frame: false,
        };
        self.paint(&open);
        open.player.load(file).unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        while !open.first_frame {
            assert!(Instant::now() < end, "{}: no first frame", file.display());
            self.step(&mut open);
        }
        self.settle(&mut open);
        open
    }

    fn paint(&mut self, open: &Open) {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W as f32, H as f32));
        let callback = open.surface.paint_callback(rect);
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo)) };
        self.painter.paint_primitives(
            [W, H],
            1.0,
            &[egui::ClippedPrimitive {
                clip_rect: rect,
                primitive: egui::epaint::Primitive::Callback(callback),
            }],
        );
    }

    fn step(&mut self, open: &mut Open) {
        for e in open.player.poll() {
            match e {
                PlayerEvent::FirstFrame => open.first_frame = true,
                PlayerEvent::LoadFailed(e) => panic!("load failed: {e}"),
                _ => {}
            }
        }
        self.paint(open);
        std::thread::sleep(Duration::from_millis(5));
    }

    /// Time for a LUT change, its redraw and mpv's log lines.
    fn settle(&mut self, open: &mut Open) {
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end {
            self.step(open);
        }
    }

    fn read(&self) -> Vec<u8> {
        let mut buf = vec![0u8; (W * H * 4) as usize];
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            self.gl.read_pixels(
                0,
                0,
                W as i32,
                H as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
        }
        buf.chunks(4).flat_map(|p| p[..3].to_vec()).collect()
    }

    fn close(&mut self, open: Open) {
        let _ack = open.surface.detach();
        open.surface.flush(&self.gl);
        drop(open.player);
    }
}

fn mean(a: &[u8], b: &[u8]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / a.len() as f64
}

/// A LUT that inverts the picture, so what it must show follows from the plain picture.
fn invert_cube(dir: &Path) -> PathBuf {
    let p = dir.join("invert.cube");
    let n = 17;
    let v = |i: usize| 1.0 - i as f32 / (n - 1) as f32;
    let mut text = format!("LUT_3D_SIZE {n}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                text += &format!("{} {} {}\n", v(r), v(g), v(b));
            }
        }
    }
    std::fs::write(&p, text).unwrap();
    p
}

/// How the result must relate to the plain picture.
#[derive(Clone, Copy, PartialEq)]
enum Check {
    /// The LUT's output goes to the screen as it is: the inverse of the plain picture.
    Inverse,
    /// Color management comes after the LUT (HDR, wide or linear color), or the picture has
    /// alpha: the picture changes, the same way at open and late.
    Changes,
}

struct Case {
    file: &'static str,
    /// FFmpeg arguments after the input. `None` is a file that `cargo xtask gen-media` made.
    make: Option<&'static str>,
    check: Check,
}

fn case(file: &'static str, make: &'static str) -> Case {
    Case {
        file,
        make: Some(make),
        check: Check::Inverse,
    }
}

fn changes(file: &'static str, make: &'static str) -> Case {
    Case {
        check: Check::Changes,
        ..case(file, make)
    }
}

fn gen_media(file: &'static str) -> Case {
    Case {
        file,
        make: None,
        check: Check::Inverse,
    }
}

fn cases() -> Vec<Case> {
    let y = "-pix_fmt yuv420p";
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let tagged = |m: &str| {
        leak(format!(
            "-c:v ffv1 -vf format=yuv444p,setparams=colorspace={m}"
        ))
    };
    vec![
        case("h264.mov", leak(format!("-c:v libx264 {y}"))),
        case("h264.mp4", leak(format!("-c:v libx264 {y}"))),
        case("h264.m4v", leak(format!("-c:v libx264 {y} -f mp4"))),
        case("h264.mkv", leak(format!("-c:v libx264 {y}"))),
        case("h264.avi", leak(format!("-c:v libx264 {y}"))),
        case("h264.ts", leak(format!("-c:v libx264 {y}"))),
        case("h264.m2ts", leak(format!("-c:v libx264 {y}"))),
        case("h264.mts", leak(format!("-c:v libx264 {y} -f mpegts"))),
        case("sound.mp4", "-c:v libx264 -pix_fmt yuv420p -c:a aac"),
        case("hevc10.mp4", "-c:v libx265 -pix_fmt yuv420p10"),
        case("prores422.mov", "-c:v prores_ks -profile:v 3"),
        changes(
            "prores4444a.mov",
            "-c:v prores_ks -profile:v 4444 -pix_fmt yuva444p10",
        ),
        case(
            "dnxhr.mxf",
            "-c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -s 256x144",
        ),
        case("mpeg2.mpg", "-c:v mpeg2video"),
        case("mpeg2.mpeg", "-c:v mpeg2video -f mpeg"),
        case("mpeg2.vob", "-c:v mpeg2video -f vob"),
        case("mpeg1.m2v", "-c:v mpeg1video -f mpeg1video"),
        case("mpeg1.mpv", "-c:v mpeg1video -f mpeg1video"),
        case("mpeg4.avi", "-c:v mpeg4"),
        case("mjpeg.avi", "-c:v mjpeg"),
        case("dv.avi", "-c:v dvvideo -s 720x576 -pix_fmt yuv420p -r 25"),
        case("vp9.webm", "-c:v libvpx-vp9"),
        case("vp8.webm", "-c:v libvpx"),
        case("av1.ivf", "-c:v libsvtav1"),
        case("wmv.asf", "-c:v wmv2"),
        case("wmv.wmv", "-c:v wmv2"),
        case("theora.ogv", "-c:v libtheora"),
        case("hap.mov", "-c:v hap -s 160x88"),
        case("cineform.mov", "-c:v cfhd -pix_fmt yuv422p10"),
        case("qtrle.mov", "-c:v qtrle -pix_fmt rgb24"),
        case("j2k.mxf", "-c:v jpeg2000 -pix_fmt yuv422p10"),
        case("v210.mov", "-c:v v210"),
        case("uyvy.avi", "-c:v rawvideo -pix_fmt uyvy422"),
        case("r210.mov", "-c:v r210"),
        case("ffv1gray.mkv", "-c:v ffv1 -pix_fmt gray"),
        case("utvideo.mkv", "-c:v utvideo -pix_fmt yuv422p"),
        case("huffyuv.avi", "-c:v huffyuv -pix_fmt yuv422p"),
        // The matrices of the filter, then those that need the shader. NotchLC decodes to 12-bit
        // 4:4:4 YCgCo with alpha.
        // mpv takes a BT.2020 matrix as a sign of BT.2020 primaries.
        changes("m_bt2020nc.mkv", tagged("bt2020nc")),
        case("m_smpte240m.mkv", tagged("smpte240m")),
        case("m_ycgco.mkv", tagged("ycgco")),
        changes("m_bt2020c.mkv", tagged("bt2020c")),
        case("m_ictcp.mkv", tagged("ictcp")),
        changes(
            "notch_shape.mkv",
            "-c:v ffv1 -vf format=rgba,colorchannelmixer=aa=0.5,format=yuva444p12,setparams=colorspace=ycgco",
        ),
        changes(
            "hdr_pq.mp4",
            "-c:v libx265 -pix_fmt yuv420p10 -x265-params colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc",
        ),
        changes(
            "hlg.mov",
            "-c:v libx265 -pix_fmt yuv420p10 -x265-params colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc",
        ),
        case("still.png", "-frames:v 1"),
        case("still.jpg", "-frames:v 1"),
        case("still.jpeg", "-frames:v 1"),
        case("still.tif", "-frames:v 1"),
        case("still.tiff", "-frames:v 1"),
        case("still.apng", "-frames:v 1 -f apng"),
        case("still.dpx", "-frames:v 1 -pix_fmt rgb48be"),
        changes("still.exr", "-frames:v 1 -pix_fmt gbrpf32le"),
        gen_media("photo.dng"),
        gen_media("photo.heic"),
        Case {
            file: "photo.avif",
            make: None,
            check: Check::Changes,
        },
    ]
}

fn ffmpeg(args: &[&str]) -> bool {
    std::process::Command::new(
        std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
    )
    .args(["-nostdin", "-v", "error", "-y"])
    .args(args)
    .stderr(std::process::Stdio::null())
    .status()
    .is_ok_and(|s| s.success())
}

fn source(case: &Case, dir: &Path) -> Option<PathBuf> {
    let Some(make) = case.make else {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-media")
            .join(case.file);
        return p.exists().then_some(p);
    };
    let out = dir.join(case.file);
    let sound = make.contains("-c:a");
    let mut args = vec![
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=25:duration=1",
    ];
    if sound {
        args.extend(["-f", "lavfi", "-i", "sine=duration=1"]);
    }
    args.extend(make.split_whitespace());
    let path = out.to_str().unwrap().to_owned();
    args.push(&path);
    ffmpeg(&args).then_some(out)
}

/// One row: what the LUT did on this file, set at open and set late.
fn run(screen: &mut Screen, case: &Case, file: &Path, cube: &Path) -> Result<String, String> {
    let mut plain = screen.open(file, None);
    let before = screen.read();
    let report = plain.player.video_report();
    let matrix = report.map_or_else(String::new, |r| {
        format!(
            "{} {}",
            r.pixel_format.unwrap_or_default(),
            r.color.matrix.unwrap_or_default()
        )
    });
    plain.player.set_lut(Some(cube));
    screen.settle(&mut plain);
    let late = screen.read();
    let late_status = plain.player.lut_status();
    plain.player.set_lut(None);
    screen.settle(&mut plain);
    let off = screen.read();
    screen.close(plain);

    let mut open = screen.open(file, Some(cube));
    let at_open = screen.read();
    let open_status = open.player.lut_status();
    open.player.set_lut(None);
    screen.settle(&mut open);
    let cleared = screen.read();
    screen.close(open);

    let inverse: Vec<u8> = before.iter().map(|v| 255 - v).collect();
    let row = format!(
        "{matrix:<28} changed {:5.1}  from inverse {:5.1}  late/open {:4.1}  off {:4.1}",
        mean(&at_open, &before),
        mean(&at_open, &inverse),
        mean(&at_open, &late),
        mean(&off, &before).max(mean(&cleared, &before)),
    );
    let mut bad = Vec::new();
    for (when, status) in [("open", open_status), ("late", late_status)] {
        if status != Some(LutStatus::Applied) {
            bad.push(format!("status at {when}: {status:?}"));
        }
    }
    if mean(&at_open, &before) < 8.0 {
        bad.push("no change at open".into());
    }
    if mean(&late, &before) < 8.0 {
        bad.push("no change late".into());
    }
    if mean(&at_open, &late) > 2.0 {
        bad.push("open and late differ".into());
    }
    if mean(&off, &before) > 1.0 || mean(&cleared, &before) > 1.0 {
        bad.push("CLEAR does not give the plain picture".into());
    }
    // Chroma scaling of the filter differs a little from mpv's at sharp edges.
    if case.check == Check::Inverse && mean(&at_open, &inverse) > 6.0 {
        bad.push("not the inverse".into());
    }
    if bad.is_empty() {
        Ok(row)
    } else {
        Err(format!("{row}  {}", bad.join(", ")))
    }
}

#[test]
#[ignore = "long"]
fn lut_reaches_every_format() {
    let name = "lut_reaches_every_format";
    if !LIBMPV_LINKED {
        return;
    }
    let Some((gl, fbo)) = offscreen() else {
        common::skip(name, "no offscreen GL context");
        return;
    };
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cube = invert_cube(&dir);
    let mut screen = Screen {
        painter: egui_glow::Painter::new(gl.clone(), "", None, false).unwrap(),
        gl,
        fbo,
    };
    let only = std::env::var("ANYPLAY_LUT_CASE").ok();
    let (mut failed, mut missing) = (Vec::new(), Vec::new());
    for case in cases() {
        if only.as_deref().is_some_and(|o| !case.file.contains(o)) {
            continue;
        }
        let Some(file) = source(&case, &dir) else {
            missing.push(case.file);
            continue;
        };
        match run(&mut screen, &case, &file, &cube) {
            Ok(row) => eprintln!("ok   {:<18} {row}", case.file),
            Err(row) => {
                eprintln!("FAIL {:<18} {row}", case.file);
                failed.push(case.file);
            }
        }
    }
    let made: Vec<&str> = cases()
        .iter()
        .filter_map(|c| c.file.rsplit('.').next())
        .collect();
    let unsampled: Vec<_> = anyplay_app::open_with::extensions()
        .into_iter()
        .filter(|e| !made.contains(e))
        .collect();
    eprintln!("no sample: {missing:?}");
    eprintln!("extensions with no case (sound only or camera RAW): {unsampled:?}");
    screen.painter.destroy();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
#[ignore = "long"]
fn lut_is_not_available_with_no_picture() {
    let name = "lut_is_not_available_with_no_picture";
    if !LIBMPV_LINKED {
        return;
    }
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cube = invert_cube(&dir);
    let sound = dir.join("tone.wav");
    assert!(ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=duration=1",
        sound.to_str().unwrap()
    ]));
    let options = Options {
        lut: Some(cube),
        ..Options::null()
    };
    let mut player = MpvPlayer::headless(&options).unwrap();
    player.load(&sound).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while player.lut_status().is_none() {
        assert!(Instant::now() < end, "no status");
        player.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(player.lut_status(), Some(LutStatus::NotAvailable));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "long"]
fn a_lut_that_mpv_cannot_take_shows_a_fault() {
    let name = "a_lut_that_mpv_cannot_take_shows_a_fault";
    if !LIBMPV_LINKED {
        return;
    }
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("clip.mkv");
    assert!(ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=64x64:duration=1",
        "-c:v",
        "ffv1",
        clip.to_str().unwrap()
    ]));
    let bad = dir.join("bad.cube");
    std::fs::write(&bad, "LUT_3D_SIZE 2\nnot a table\n").unwrap();
    let mut player = MpvPlayer::headless(&Options::null()).unwrap();
    player.load(&clip).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let mut first = false;
    while !first {
        assert!(Instant::now() < end, "no first frame");
        first = player.poll().contains(&PlayerEvent::FirstFrame);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(player.lut_status(), None, "no LUT, no status");
    player.set_lut(Some(&bad));
    let end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < end {
        player.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        matches!(player.lut_status(), Some(LutStatus::Fault(_))),
        "{:?}",
        player.lut_status()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
