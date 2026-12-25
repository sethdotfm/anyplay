//! Scope math: waveform, parade, vectorscope and histogram bins of one RGB frame. No libmpv.
//! The frame is the picture the operator sees, so a LUT or a color transform is already in it.

pub const LEVELS: usize = 256;
pub const VECTOR_SIZE: usize = 256;
pub const VECTOR_CENTER: usize = 128;

mod aids;
pub use aids::{Aids, Band, PeakColor, Sensitivity, is_edge, luma as aid_luma};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Matrix {
    Bt601,
    #[default]
    Bt709,
    Bt2020,
}

impl Matrix {
    /// From a probe tag, in the names of FFmpeg (mpv has other names). Case, dots and dashes do
    /// not matter. An unknown or missing tag is BT.709, which is what the player assumes.
    pub fn from_tag(tag: &str) -> Self {
        let key: String = tag
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match key.as_str() {
            "smpte170m" | "bt470bg" | "bt601" => Matrix::Bt601,
            "bt2020nc" | "bt2020c" | "bt2020ncl" | "bt2020cl" | "bt2020" => Matrix::Bt2020,
            _ => Matrix::Bt709,
        }
    }

    /// Luma weights of red, green and blue.
    pub fn weights(self) -> [f32; 3] {
        let (kr, kb) = self.kr_kb();
        [kr, 1.0 - kr - kb, kb]
    }

    /// Luma weights of red and blue. Green is the rest.
    fn kr_kb(self) -> (f32, f32) {
        match self {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SignalRange {
    #[default]
    Limited,
    Full,
}

impl SignalRange {
    /// An unknown or missing tag is limited, as the player assumes for video.
    pub fn from_tag(tag: &str) -> Self {
        match tag.to_ascii_lowercase().as_str() {
            "pc" | "full" | "jpeg" => SignalRange::Full,
            _ => SignalRange::Limited,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    pub rgb: &'a [u8],
}

#[derive(Clone, Debug, PartialEq)]
pub struct OwnedFrame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl<'a> Frame<'a> {
    /// `rgb` is 3 bytes per pixel, row by row. A size of zero or a wrong length gives `None`.
    pub fn new(width: usize, height: usize, rgb: &'a [u8]) -> Option<Self> {
        let len = width.checked_mul(height)?.checked_mul(3)?;
        (width > 0 && height > 0 && rgb.len() == len).then_some(Self { width, height, rgb })
    }

    fn pixels(&self) -> impl Iterator<Item = (usize, [u8; 3])> + '_ {
        self.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(i, p)| (i % self.width, *p))
    }

    /// Shrinks to fit in `max_w` x `max_h`, keeping the ratio, by taking every n-th pixel. The
    /// scopes cost the same at 4K as at HD, because only this small copy is binned.
    pub fn decimate(&self, max_w: usize, max_h: usize) -> OwnedFrame {
        let scale = (max_w as f64 / self.width as f64)
            .min(max_h as f64 / self.height as f64)
            .min(1.0);
        let w = ((self.width as f64 * scale).round() as usize).max(1);
        let h = ((self.height as f64 * scale).round() as usize).max(1);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            let sy = y * self.height / h;
            for x in 0..w {
                let sx = x * self.width / w;
                let i = (sy * self.width + sx) * 3;
                rgb.extend_from_slice(&self.rgb[i..i + 3]);
            }
        }
        OwnedFrame {
            width: w,
            height: h,
            rgb,
        }
    }

    pub fn from_owned(o: &'a OwnedFrame) -> Self {
        Self {
            width: o.width,
            height: o.height,
            rgb: &o.rgb,
        }
    }
}

fn luma(rgb: [u8; 3], m: Matrix) -> usize {
    let (kr, kb) = m.kr_kb();
    let y = kr * f32::from(rgb[0]) + (1.0 - kr - kb) * f32::from(rgb[1]) + kb * f32::from(rgb[2]);
    (y.round() as usize).min(LEVELS - 1)
}

/// Cb and Cr in -0.5..=0.5 for red, green and blue in 0..=1.
fn cbcr(r: f32, g: f32, b: f32, m: Matrix) -> (f32, f32) {
    let (kr, kb) = m.kr_kb();
    let y = kr * r + (1.0 - kr - kb) * g + kb * b;
    ((b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waveform {
    pub columns: usize,
    counts: Vec<u32>,
    /// Red, green and blue summed over the pixels of each bin. Empty in MONO.
    sums: Vec<[u32; 3]>,
}

impl Waveform {
    /// Pixels of `column` at `level` (0 to 255).
    pub fn count(&self, column: usize, level: usize) -> u32 {
        if column >= self.columns || level >= LEVELS {
            return 0;
        }
        self.counts[level * self.columns + column]
    }

    pub fn max_count(&self) -> u32 {
        self.counts.iter().copied().max().unwrap_or(0)
    }

    /// Mean color of the pixels in the bin. `None` for an empty bin, or one binned in MONO.
    pub fn mean_rgb(&self, column: usize, level: usize) -> Option<[u8; 3]> {
        let n = self.count(column, level);
        let sum = self.sums.get(level * self.columns + column)?;
        (n > 0).then(|| sum.map(|c| ((c + n / 2) / n) as u8))
    }

    fn bin(f: &Frame, columns: usize, level: impl Fn([u8; 3]) -> usize) -> Self {
        let columns = columns.max(1);
        let mut counts = vec![0; LEVELS * columns];
        for (x, p) in f.pixels() {
            counts[level(p) * columns + x * columns / f.width] += 1;
        }
        Self {
            columns,
            counts,
            sums: Vec::new(),
        }
    }

    /// As `bin`, and also sums the color of each bin. A u32 sum holds 16 million pixels of 255.
    fn bin_with_color(f: &Frame, columns: usize, level: impl Fn([u8; 3]) -> usize) -> Self {
        let columns = columns.max(1);
        let mut counts = vec![0; LEVELS * columns];
        let mut sums = vec![[0u32; 3]; LEVELS * columns];
        for (x, p) in f.pixels() {
            let i = level(p) * columns + x * columns / f.width;
            counts[i] += 1;
            let s = &mut sums[i];
            s[0] += u32::from(p[0]);
            s[1] += u32::from(p[1]);
            s[2] += u32::from(p[2]);
        }
        Self {
            columns,
            counts,
            sums,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parade {
    pub r: Waveform,
    pub g: Waveform,
    pub b: Waveform,
}

/// One column of the scope for each of `columns` slices of the picture width.
pub fn waveform_luma(f: &Frame, m: Matrix, columns: usize) -> Waveform {
    Waveform::bin(f, columns, |p| luma(p, m))
}

/// As `waveform_luma`, with the mean color of each bin for the COLOR trace.
pub fn waveform_luma_color(f: &Frame, m: Matrix, columns: usize) -> Waveform {
    Waveform::bin_with_color(f, columns, |p| luma(p, m))
}

/// Three waveforms of the whole width: one for each of red, green and blue.
pub fn waveform_parade(f: &Frame, columns: usize) -> Parade {
    Parade {
        r: Waveform::bin(f, columns, |p| p[0].into()),
        g: Waveform::bin(f, columns, |p| p[1].into()),
        b: Waveform::bin(f, columns, |p| p[2].into()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vectorscope {
    counts: Vec<u32>,
}

impl Vectorscope {
    /// `x` is Cb and `y` is Cr, both from 0 (-0.5) to 255 (+0.5). Larger `y` is more red.
    pub fn count(&self, x: usize, y: usize) -> u32 {
        if x >= VECTOR_SIZE || y >= VECTOR_SIZE {
            return 0;
        }
        self.counts[y * VECTOR_SIZE + x]
    }

    pub fn max_count(&self) -> u32 {
        self.counts.iter().copied().max().unwrap_or(0)
    }
}

fn bin_of(cb: f32, cr: f32) -> (usize, usize) {
    let at =
        |v: f32| (((v + 0.5) * (VECTOR_SIZE - 1) as f32).round() as usize).min(VECTOR_SIZE - 1);
    (at(cb), at(cr))
}

pub fn vectorscope(f: &Frame, m: Matrix) -> Vectorscope {
    let mut counts = vec![0; VECTOR_SIZE * VECTOR_SIZE];
    for (_, p) in f.pixels() {
        let (cb, cr) = cbcr(
            f32::from(p[0]) / 255.0,
            f32::from(p[1]) / 255.0,
            f32::from(p[2]) / 255.0,
            m,
        );
        let (x, y) = bin_of(cb, cr);
        counts[y * VECTOR_SIZE + x] += 1;
    }
    Vectorscope { counts }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Red,
    Yellow,
    Green,
    Cyan,
    Blue,
    Magenta,
}

impl Target {
    pub const ALL: [Target; 6] = [
        Target::Red,
        Target::Yellow,
        Target::Green,
        Target::Cyan,
        Target::Blue,
        Target::Magenta,
    ];

    fn rgb(self) -> (f32, f32, f32) {
        match self {
            Target::Red => (1.0, 0.0, 0.0),
            Target::Yellow => (1.0, 1.0, 0.0),
            Target::Green => (0.0, 1.0, 0.0),
            Target::Cyan => (0.0, 1.0, 1.0),
            Target::Blue => (0.0, 0.0, 1.0),
            Target::Magenta => (1.0, 0.0, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetMark {
    pub target: Target,
    pub percent: u8,
    pub cb: f32,
    pub cr: f32,
}

fn target_cbcr(m: Matrix, t: Target, percent: u8) -> (f32, f32) {
    let (r, g, b) = t.rgb();
    let (cb, cr) = cbcr(r, g, b, m);
    let k = f32::from(percent) / 100.0;
    (cb * k, cr * k)
}

/// The bin that a color at `percent` of the target's saturation falls in.
pub fn target_bin(m: Matrix, t: Target, percent: u8) -> (usize, usize) {
    let (cb, cr) = target_cbcr(m, t, percent);
    bin_of(cb, cr)
}

/// The six color targets at 75% and 100%, for the matrix of the picture.
pub fn graticule(m: Matrix) -> Vec<TargetMark> {
    let mut marks = Vec::new();
    for target in Target::ALL {
        for percent in [75, 100] {
            let (cb, cr) = target_cbcr(m, target, percent);
            marks.push(TargetMark {
                target,
                percent,
                cb,
                cr,
            });
        }
    }
    marks
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinLine {
    pub cb: f32,
    pub cr: f32,
}

/// The skin tone line from the center to the edge of the scope, at 123 degrees from +Cb.
pub fn skin_tone_line() -> SkinLine {
    let angle = 123.0_f32.to_radians();
    SkinLine {
        cb: 0.5 * angle.cos(),
        cr: 0.5 * angle.sin(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    pub r: [u32; LEVELS],
    pub g: [u32; LEVELS],
    pub b: [u32; LEVELS],
    pub luma: [u32; LEVELS],
}

pub fn histogram(f: &Frame, m: Matrix) -> Histogram {
    let mut h = Histogram {
        r: [0; LEVELS],
        g: [0; LEVELS],
        b: [0; LEVELS],
        luma: [0; LEVELS],
    };
    for (_, p) in f.pixels() {
        h.r[usize::from(p[0])] += 1;
        h.g[usize::from(p[1])] += 1;
        h.b[usize::from(p[2])] += 1;
        h.luma[luma(p, m)] += 1;
    }
    h
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    pub range: SignalRange,
}

impl Scale {
    pub fn new(range: SignalRange) -> Self {
        Self { range }
    }
    /// 8-bit code value at `ire` (0 to 100). Limited range puts black at 16 and white at 235.
    pub fn code_at_ire(&self, ire: f32) -> u32 {
        let ire = ire.clamp(0.0, 100.0);
        match self.range {
            SignalRange::Limited => (16.0 + ire * 2.19).round() as u32,
            SignalRange::Full => (ire * 2.55).round() as u32,
        }
    }

    /// Code value of a bin: the frame is full-range RGB, so bin 0 is black and bin 255 is white.
    pub fn code_at_level(&self, level: usize) -> u32 {
        self.code_at_ire(self.ire_at_level(level))
    }

    pub fn ire_at_level(&self, level: usize) -> f32 {
        level.min(LEVELS - 1) as f32 / 255.0 * 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum ScopeKind {
    #[default]
    Waveform,
    Parade,
    Vectorscope,
    Histogram,
}

impl ScopeKind {
    pub const ALL: [ScopeKind; 4] = [
        ScopeKind::Waveform,
        ScopeKind::Parade,
        ScopeKind::Vectorscope,
        ScopeKind::Histogram,
    ];
}

/// How a scope draws its trace: MONO is grey, COLOR takes the colors of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum TraceMode {
    #[default]
    Mono,
    Color,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScopeData {
    Waveform(Waveform),
    Parade(Parade),
    Vectorscope(Vectorscope),
    Histogram(Box<Histogram>),
}

impl ScopeData {
    pub fn kind(&self) -> ScopeKind {
        match self {
            ScopeData::Waveform(_) => ScopeKind::Waveform,
            ScopeData::Parade(_) => ScopeKind::Parade,
            ScopeData::Vectorscope(_) => ScopeKind::Vectorscope,
            ScopeData::Histogram(_) => ScopeKind::Histogram,
        }
    }
}

/// The data of one scope for the frame that `grab` gives. A hidden scope does not call `grab`, so
/// no frame is read for it.
/// Only the COLOR waveform needs more than counts: the other scopes color at paint time.
pub fn analyze<'a>(
    visible: bool,
    m: Matrix,
    kind: ScopeKind,
    mode: TraceMode,
    columns: usize,
    grab: &mut dyn FnMut() -> Option<Frame<'a>>,
) -> Option<ScopeData> {
    analyze_all(visible, m, &[kind], mode, columns, grab).pop()
}

fn bin_one(f: &Frame, m: Matrix, kind: ScopeKind, mode: TraceMode, columns: usize) -> ScopeData {
    match kind {
        ScopeKind::Waveform if mode == TraceMode::Color => {
            ScopeData::Waveform(waveform_luma_color(f, m, columns))
        }
        ScopeKind::Waveform => ScopeData::Waveform(waveform_luma(f, m, columns)),
        ScopeKind::Parade => ScopeData::Parade(waveform_parade(f, columns)),
        ScopeKind::Vectorscope => ScopeData::Vectorscope(vectorscope(f, m)),
        ScopeKind::Histogram => ScopeData::Histogram(Box::new(histogram(f, m))),
    }
}

/// The data of each scope in `kinds`, in that order, from one call of `grab`: every scope bins
/// the same reduced frame. With no scope visible, `grab` is not called.
pub fn analyze_all<'a>(
    visible: bool,
    m: Matrix,
    kinds: &[ScopeKind],
    mode: TraceMode,
    columns: usize,
    grab: &mut dyn FnMut() -> Option<Frame<'a>>,
) -> Vec<ScopeData> {
    if !visible || kinds.is_empty() {
        return Vec::new();
    }
    let Some(f) = grab() else {
        return Vec::new();
    };
    kinds
        .iter()
        .map(|k| bin_one(&f, m, *k, mode, columns))
        .collect()
}
