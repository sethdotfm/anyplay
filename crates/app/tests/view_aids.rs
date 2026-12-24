//! False color and peaking on the app's own paint, against the math of `anyplay-scopes`.
#![cfg(target_os = "macos")]

mod common;
#[path = "common/screen.rs"]
mod screen;

use anyplay_player::LIBMPV_LINKED;
use anyplay_scopes::{Aids, Band, Matrix, PeakColor, Sensitivity};
use anyplay_ui::panels::view_aids::{false_color, peak_color};
use screen::{H, Open, Screen, W, offscreen};

fn ffmpeg(args: &[&str]) -> bool {
    let tool = std::env::var_os("ANYPLAY_REF_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let mut cmd = std::process::Command::new(tool);
    cmd.args(["-nostdin", "-v", "error", "-y"]).args(args);
    cmd.status().is_ok_and(|s| s.success())
}

/// The read picture is `W` x `H` RGB. Both rows of a clip are the same along y.
fn pixel(buf: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * W as usize + x) * 3;
    [buf[i], buf[i + 1], buf[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
}

fn color(c: eframe::egui::Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

fn show(screen: &mut Screen, open: &mut Open, aids: Aids) -> Vec<u8> {
    open.surface.set_aids(aids, Matrix::Bt709, 1.0);
    screen.paint(open);
    screen.read()
}

fn scope(screen: &mut Screen, open: &mut Open) -> Vec<u8> {
    open.surface.set_scopes_wanted(false);
    open.surface.set_scopes_wanted(true);
    for _ in 0..200 {
        screen.step(open);
        if let Some(frame) = open.surface.take_scope_frame() {
            return frame.rgb;
        }
    }
    panic!("no frame for the scopes");
}

#[test]
#[ignore = "long"]
fn view_aids_change_the_picture_and_not_the_scope_frame() {
    let name = "view_aids_change_the_picture_and_not_the_scope_frame";
    if !LIBMPV_LINKED {
        return;
    }
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A gray ramp, and in its bottom half a hard step from black to gray in the middle.
    let clip = dir.join("ramp.mkv");
    let v = "if(lt(Y,H/2),X*255/(W-1),if(lt(X,W/2),0,128))";
    assert!(ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("color=black:size={W}x{H}:duration=2,format=rgb24"),
        "-vf",
        &format!("format=gbrp,geq=r='{v}':g='{v}':b='{v}'"),
        "-c:v",
        "ffv1",
        clip.to_str().unwrap(),
    ]));
    let Some((gl, fbo)) = offscreen() else {
        return;
    };
    let mut screen = Screen::new(gl, fbo);
    let mut open = screen.open(&clip, None);
    let plain = show(&mut screen, &mut open, Aids::default());
    let scope_plain = scope(&mut screen, &mut open);
    // The read is from the bottom, so the ramp is in the upper rows of the buffer.
    let (ramp_y, step_y) = (H as usize * 3 / 4, H as usize / 4);
    assert!(pixel(&plain, 0, ramp_y)[0] < 3 && pixel(&plain, W as usize - 1, ramp_y)[0] > 250);

    let aids = Aids {
        false_color: true,
        ..Aids::default()
    };
    let shown = show(&mut screen, &mut open, aids);
    for x in 0..W as usize {
        let level = pixel(&plain, x, ramp_y)[1];
        let ire = f32::from(level) / 255.0 * 100.0;
        // A level next to a band edge can round to either side.
        if Band::of(ire - 0.6) != Band::of(ire + 0.6) {
            continue;
        }
        let want = Band::of(ire).map_or([level; 3], |b| color(false_color(b)));
        let got = pixel(&shown, x, ramp_y);
        assert!(
            near(got, want),
            "x {x} level {level}: {got:?}, not {want:?}"
        );
    }
    assert_eq!(scope(&mut screen, &mut open), scope_plain, "false color");

    let aids = Aids {
        peaking: true,
        color: PeakColor::Green,
        sensitivity: Sensitivity::Mid,
        ..Aids::default()
    };
    let shown = show(&mut screen, &mut open, aids);
    let green = color(peak_color(PeakColor::Green));
    let edge = W as usize / 2;
    assert!(near(pixel(&shown, edge - 1, step_y), green));
    assert!(near(pixel(&shown, edge, step_y), green));
    for x in [edge / 2, edge + edge / 2] {
        assert_eq!(pixel(&shown, x, step_y), pixel(&plain, x, step_y), "flat");
    }
    // The ramp steps by less than any limit.
    assert_eq!(
        pixel(&shown, edge / 2, ramp_y),
        pixel(&plain, edge / 2, ramp_y)
    );
    assert_eq!(scope(&mut screen, &mut open), scope_plain, "peaking");

    assert_eq!(show(&mut screen, &mut open, Aids::default()), plain, "off");
    screen.close(open);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "long"]
fn peaking_marks_an_edge_of_an_upscaled_picture() {
    let name = "peaking_marks_an_edge_of_an_upscaled_picture";
    if !LIBMPV_LINKED {
        return;
    }
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A fifth of the screen's size, so one source pixel is five pixels on the screen.
    let clip = dir.join("small.mkv");
    let v = "if(lt(X,W/2),0,80)";
    assert!(ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=black:size=32x18:duration=2,format=rgb24",
        "-vf",
        &format!("format=gbrp,geq=r='{v}':g='{v}':b='{v}'"),
        "-c:v",
        "ffv1",
        clip.to_str().unwrap(),
    ]));
    let Some((gl, fbo)) = offscreen() else {
        return;
    };
    let mut screen = Screen::new(gl, fbo);
    let mut open = screen.open(&clip, None);
    open.surface.set_native_size(32, 18);
    let aids = Aids {
        peaking: true,
        color: PeakColor::Green,
        ..Aids::default()
    };
    let shown = show(&mut screen, &mut open, aids);
    let green = color(peak_color(PeakColor::Green));
    let y = H as usize / 2;
    let marked = (70..90)
        .filter(|x| near(pixel(&shown, *x, y), green))
        .count();
    assert!(marked > 0, "the edge is not marked");
    assert!(marked <= 12, "{marked} pixels for one edge");
    screen.close(open);
    let _ = std::fs::remove_dir_all(&dir);
}
