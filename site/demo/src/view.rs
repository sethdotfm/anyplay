//! What changes the look of the picture and not the file: the factory LUTs, false color and
//! peaking. The app does this in mpv and on the GPU (`crates/player/src/aids.rs`), by the same rules.

use crate::lut::Transform;
use crate::picture::{HEIGHT, WIDTH};
use anyplay_scopes::{Aids, Band, Matrix, aid_luma, is_edge};
use anyplay_ui::labels;
use anyplay_ui::model::{LutStatus, LutView};
use anyplay_ui::panels::view_aids::{false_color, peak_color};

/// The LUT in use and the four LOG TO 709 buttons, as places in `Transform::ALL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lut {
    active: Option<usize>,
    slot: Option<usize>,
    slots: [usize; 4],
}

impl Default for Lut {
    fn default() -> Self {
        Self {
            active: None,
            slot: None,
            slots: [0, 1, 2, 3],
        }
    }
}

impl Lut {
    pub fn load(&mut self, factory: usize) {
        self.active = Some(factory);
        self.find_slot();
    }

    pub fn select(&mut self, slot: usize) {
        self.active = Some(self.slots[slot]);
        self.slot = Some(slot);
    }

    pub fn replace(&mut self, slot: usize) {
        if let Some(factory) = self.active {
            self.slots[slot] = factory;
            self.slot = Some(slot);
        }
    }

    pub fn reset(&mut self) {
        self.slots = Self::default().slots;
        self.find_slot();
    }

    pub fn clear(&mut self) {
        (self.active, self.slot) = (None, None);
    }

    /// The LUT takes its own button when that still holds it.
    fn find_slot(&mut self) {
        self.slot = self.active.and_then(|a| {
            let own = (self.slots[a] == a).then_some(a);
            own.or_else(|| self.slots.iter().position(|s| *s == a))
        });
    }

    /// `picture` is false with nothing open: the LUT then has no state.
    pub fn view(&self, picture: bool) -> LutView {
        LutView {
            name: self.active.map(|a| labels::TRANSFORMS[a].to_owned()),
            slot: self.slot,
            slots: std::array::from_fn(|i| {
                let held = self.slots[i];
                (held != i).then(|| labels::TRANSFORMS[held].to_owned())
            }),
            status: self.active.filter(|_| picture).map(|_| LutStatus::Applied),
            ..LutView::default()
        }
    }

    pub fn apply(&self, rgb: &mut [u8]) {
        let Some(t) = self.active.map(|a| Transform::ALL[a]) else {
            return;
        };
        let curve: [u8; 256] = std::array::from_fn(|code| {
            (t.apply(code as f32 / 255.0).clamp(0.0, 1.0) * 255.0).round() as u8
        });
        for v in rgb {
            *v = curve[usize::from(*v)];
        }
    }
}

/// The picture with the aids that are on.
pub fn aided(rgb: &[u8], aids: Aids, matrix: Matrix) -> Vec<u8> {
    let luma: Vec<f32> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| aid_luma(p.map(|c| f32::from(c) / 255.0), matrix))
        .collect();
    let mut out = rgb.to_vec();
    for (i, pixel) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let y = luma[i];
        if aids.false_color {
            *pixel = match Band::of(y * 100.0) {
                Some(band) => rgb_of(false_color(band)),
                None => [(y * 255.0).round() as u8; 3],
            };
        }
        if aids.peaking {
            let (column, row) = (i % WIDTH, i / WIDTH);
            let near = [
                luma[row * WIDTH + column.saturating_sub(1)],
                luma[row * WIDTH + (column + 1).min(WIDTH - 1)],
                luma[row.saturating_sub(1) * WIDTH + column],
                luma[(row + 1).min(HEIGHT - 1) * WIDTH + column],
            ];
            if is_edge(y, near, aids.sensitivity) {
                *pixel = rgb_of(peak_color(aids.color));
            }
        }
    }
    out
}

fn rgb_of(c: eframe::egui::Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}
