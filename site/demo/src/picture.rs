//! The synthetic pictures. Each frame is a function of its number, so a seek shows the same
//! picture as a play. The scopes read the same pixels that the window shows.

use crate::transport::FPS;

pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 360;
/// Seconds of each of the three pictures.
const SCENE_S: f64 = 20.0;

type Rgb = [u8; 3];

/// Color bars at 75%, in the order of SMPTE.
const BARS: [Rgb; 7] = [
    [191, 191, 191],
    [191, 191, 0],
    [0, 191, 191],
    [0, 191, 0],
    [191, 0, 191],
    [191, 0, 0],
    [0, 0, 191],
];
const BLACK: Rgb = [0; 3];
const WHITE: Rgb = [255; 3];

/// RGB, 3 bytes for each pixel, row by row.
pub fn frame(number: u64) -> Vec<u8> {
    let t = number as f64 / FPS;
    let pixel: &dyn Fn(usize, usize) -> Rgb = match (t / SCENE_S) as u64 {
        0 => &|x, y| bars(x, y, t),
        1 => &|x, y| ball(x, y, t),
        _ => &|x, y| ramps(x, y, t),
    };
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            out.extend_from_slice(&pixel(x, y));
        }
    }
    out
}

/// The picture of a live input, `seconds` after its open: the ball, again and again.
pub fn live_frame(seconds: f64) -> u64 {
    ((SCENE_S + seconds % SCENE_S) * FPS) as u64
}

/// Color bars over a row of grey steps, with a white block that crosses the picture in 4 s.
fn bars(x: usize, y: usize, t: f64) -> Rgb {
    let column = x * BARS.len() / WIDTH;
    if y < HEIGHT * 2 / 3 {
        return BARS[column];
    }
    if y < HEIGHT * 3 / 4 {
        let block = (t / 4.0).fract() * WIDTH as f64;
        return if (x as f64 - block).abs() < 12.0 {
            WHITE
        } else {
            BLACK
        };
    }
    [(x * 11 / WIDTH * 255 / 10) as u8; 3]
}

/// A ball on a color field. The field turns slowly, so every scope moves.
fn ball(x: usize, y: usize, t: f64) -> Rgb {
    let (u, v) = (x as f64 / WIDTH as f64, y as f64 / HEIGHT as f64);
    let (dx, dy) = (
        x as f64 - WIDTH as f64 * (0.5 + 0.35 * (t * 0.9).sin()),
        y as f64 - HEIGHT as f64 * (0.72 - 0.42 * (t * 2.2).sin().abs()),
    );
    let r = (dx * dx + dy * dy).sqrt() / 52.0;
    if r < 1.0 {
        let light = (1.0 - 0.6 * ((dx + 20.0).hypot(dy + 20.0) / 72.0)).max(0.2);
        return [232.0, 160.0, 118.0].map(|c| (c * light) as u8);
    }
    let wave = |phase: f64| {
        let w = (u * 3.0 + v * 2.0 + t * 0.35 + phase).sin();
        (92.0 + 62.0 * w * (1.0 - 0.5 * v)) as u8
    };
    [wave(0.0), wave(2.1), wave(4.2)]
}

/// One ramp each for grey, red, green and blue, with a line that moves down.
fn ramps(x: usize, y: usize, t: f64) -> Rgb {
    let line = ((t * 30.0) as usize) % HEIGHT;
    if y.abs_diff(line) < 2 {
        return WHITE;
    }
    let v = (x * 255 / (WIDTH - 1)) as u8;
    match y * 4 / HEIGHT {
        0 => [v; 3],
        1 => [v, 0, 0],
        2 => [0, v, 0],
        _ => [0, 0, v],
    }
}
