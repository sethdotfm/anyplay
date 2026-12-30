//! Draws the shapes of a harness into pixels on the CPU, for images of a panel without a window
//! or a GPU. egui makes the triangles and this fills them, so no renderer comes into the tree.

use egui::epaint::Primitive;
use egui::{Color32, ColorImage, Rect};
use egui_kittest::Harness;
use std::path::PathBuf;

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color32>,
}

/// The part `area` (points) of the last frame, at `scale` pixels for each point.
pub fn draw<S>(h: &Harness<S>, area: Rect, scale: f32) -> Image {
    let (width, height) = (
        (area.width() * scale).round() as usize,
        (area.height() * scale).round() as usize,
    );
    let mut out = Image {
        width,
        height,
        pixels: vec![Color32::BLACK; width * height],
    };
    let atlas = h.ctx.fonts(|f| f.image());
    for p in h.ctx.tessellate(h.output().shapes.clone(), scale) {
        let Primitive::Mesh(mesh) = &p.primitive else {
            continue;
        };
        let clip = p.clip_rect.intersect(area);
        for t in mesh.indices.as_chunks::<3>().0 {
            let v = t.map(|i| {
                let v = mesh.vertices[i as usize];
                let at = (v.pos - area.min) * scale;
                ([at.x, at.y], [v.uv.x, v.uv.y], v.color)
            });
            let clip = [
                (clip.left() - area.left()) * scale,
                (clip.top() - area.top()) * scale,
                (clip.right() - area.left()) * scale,
                (clip.bottom() - area.top()) * scale,
            ];
            triangle(&mut out, &atlas, v, clip);
        }
    }
    out
}

type Vertex = ([f32; 2], [f32; 2], Color32);

fn triangle(out: &mut Image, atlas: &ColorImage, v: [Vertex; 3], clip: [f32; 4]) {
    let [a, b, c] = v.map(|v| v.0);
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area == 0.0 {
        return;
    }
    let bound = |axis: usize, lo: f32, hi: f32, size: usize| {
        let p = [a[axis], b[axis], c[axis]];
        let from = p.iter().copied().fold(f32::MAX, f32::min).max(lo).floor();
        let to = p.iter().copied().fold(f32::MIN, f32::max).min(hi).ceil();
        (from.max(0.0) as usize)..((to.max(0.0) as usize).min(size))
    };
    for y in bound(1, clip[1], clip[3], out.height) {
        for x in bound(0, clip[0], clip[2], out.width) {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            if p[0] < clip[0] || p[0] >= clip[2] || p[1] < clip[1] || p[1] >= clip[3] {
                continue;
            }
            let edge = |m: [f32; 2], n: [f32; 2]| {
                ((n[0] - m[0]) * (p[1] - m[1]) - (n[1] - m[1]) * (p[0] - m[0])) / area
            };
            let w = [edge(b, c), edge(c, a), edge(a, b)];
            // Shared edges belong to one triangle: the top-left rule, close enough for text.
            if w.iter().any(|w| *w < 0.0) {
                continue;
            }
            let mix = |f: &dyn Fn(&Vertex) -> f32| (0..3).map(|i| w[i] * f(&v[i])).sum::<f32>();
            let tex = sample(atlas, mix(&|v| v.1[0]), mix(&|v| v.1[1]));
            let at = &mut out.pixels[y * out.width + x];
            // Premultiplied, in gamma space, as egui's own renderers blend.
            let src: [f32; 4] =
                std::array::from_fn(|i| mix(&|v| f32::from(v.2.to_array()[i])) * tex[i] / 255.0);
            let dst = at.to_array();
            let px: [u8; 4] = std::array::from_fn(|i| {
                (src[i] + f32::from(dst[i]) * (1.0 - src[3] / 255.0))
                    .round()
                    .clamp(0.0, 255.0) as u8
            });
            *at = Color32::from_rgba_premultiplied(px[0], px[1], px[2], 255);
        }
    }
}

fn sample(atlas: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = atlas.resolution();
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: f32, dy: f32| {
        let x = (x.floor() + dx).clamp(0.0, (w - 1) as f32) as usize;
        let y = (y.floor() + dy).clamp(0.0, (h - 1) as f32) as usize;
        atlas.pixels()[y * w + x].to_array().map(f32::from)
    };
    let (p, q, r, s) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0));
    std::array::from_fn(|i| {
        (p[i] * (1.0 - fx) + q[i] * fx) * (1.0 - fy) + (r[i] * (1.0 - fx) + s[i] * fx) * fy
    })
}

impl Image {
    /// A pixel is close to `color`. The strokes of small text rarely fill a pixel.
    pub fn has(&self, color: Color32) -> bool {
        self.pixels
            .iter()
            .any(|p| (0..3).all(|i| p.to_array()[i].abs_diff(color.to_array()[i]) <= 24))
    }

    /// Writes `target/ui-images/<name>.png` and gives its path.
    pub fn save(&self, name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-images");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.png"));
        std::fs::write(&path, self.png()).unwrap();
        path
    }

    /// A PNG with stored (not compressed) data, so it needs no crate.
    fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.width * 3 + 1) * self.height);
        for row in self.pixels.chunks(self.width) {
            raw.push(0);
            raw.extend(row.iter().flat_map(|c| [c.r(), c.g(), c.b()]));
        }
        let mut z = vec![0x78, 0x01];
        let mut blocks = raw.chunks(0xffff).peekable();
        while let Some(b) = blocks.next() {
            z.push(u8::from(blocks.peek().is_none()));
            let n = b.len() as u16;
            z.extend(n.to_le_bytes());
            z.extend((!n).to_le_bytes());
            z.extend(b);
        }
        let (mut s1, mut s2) = (1u32, 0u32);
        for b in &raw {
            s1 = (s1 + u32::from(*b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        z.extend(((s2 << 16) | s1).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut head = Vec::new();
        head.extend((self.width as u32).to_be_bytes());
        head.extend((self.height as u32).to_be_bytes());
        head.extend([8, 2, 0, 0, 0]);
        for (kind, data) in [
            (b"IHDR", head.as_slice()),
            (b"IDAT", z.as_slice()),
            (b"IEND", &[]),
        ] {
            out.extend((data.len() as u32).to_be_bytes());
            let from = out.len();
            out.extend(kind);
            out.extend(data);
            let crc = crc32(&out[from..]);
            out.extend(crc.to_be_bytes());
        }
        out
    }
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            if c & 1 == 1 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        })
    })
}
