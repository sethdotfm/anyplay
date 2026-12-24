//! False color and focus peaking: the math of the two view aids on the picture (SPEC 7.20). The
//! GPU pass in `app` computes the same. Both read the displayed picture, with its LUT, as the
//! scopes do, so a level here is the level on the waveform: IRE is luma of full-range RGB.

use crate::Matrix;

/// Which aids are on. Both are off at each start and are not saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aids {
    pub false_color: bool,
    pub peaking: bool,
    pub color: PeakColor,
    pub sensitivity: Sensitivity,
}

impl Aids {
    pub fn any(&self) -> bool {
        self.false_color || self.peaking
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeakColor {
    #[default]
    Red,
    Green,
    Blue,
    Yellow,
}

impl PeakColor {
    pub const ALL: [PeakColor; 4] = [Self::Red, Self::Green, Self::Blue, Self::Yellow];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sensitivity {
    Low,
    #[default]
    Mid,
    High,
}

impl Sensitivity {
    pub const ALL: [Sensitivity; 3] = [Self::Low, Self::Mid, Self::High];

    /// The step of luma between two neighbor pixels, 0 to 1, above which there is an edge.
    pub fn threshold(self) -> f32 {
        match self {
            Self::Low => 0.20,
            Self::Mid => 0.12,
            Self::High => 0.06,
        }
    }
}

/// A band of the false color scale. A level outside each band shows as grey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Crushed,
    NearBlack,
    MidGray,
    Skin,
    NearClip,
    Clipped,
}

impl Band {
    pub const ALL: [Band; 6] = [
        Self::Crushed,
        Self::NearBlack,
        Self::MidGray,
        Self::Skin,
        Self::NearClip,
        Self::Clipped,
    ];

    /// The IRE from the first value up to, and not with, the second.
    pub fn ire(self) -> (f32, f32) {
        match self {
            Self::Crushed => (0.0, 2.5),
            Self::NearBlack => (2.5, 10.0),
            Self::MidGray => (38.0, 44.0),
            Self::Skin => (52.0, 60.0),
            Self::NearClip => (90.0, 99.0),
            Self::Clipped => (99.0, f32::INFINITY),
        }
    }

    pub fn of(ire: f32) -> Option<Band> {
        Self::ALL.into_iter().find(|b| {
            let (from, to) = b.ire();
            ire >= from && ire < to
        })
    }
}

/// Luma of a displayed pixel, 0 to 1.
pub fn luma(rgb: [f32; 3], m: Matrix) -> f32 {
    let (kr, kb) = m.kr_kb();
    kr * rgb[0] + (1.0 - kr - kb) * rgb[1] + kb * rgb[2]
}

/// True when a pixel of luma `center` is on an edge against its four neighbors.
pub fn is_edge(center: f32, neighbors: [f32; 4], sensitivity: Sensitivity) -> bool {
    neighbors
        .iter()
        .any(|n| (center - n).abs() > sensitivity.threshold())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn false_color_bands_follow_the_ire_scale() {
        let code = |c: u8| Band::of(f32::from(c) / 255.0 * 100.0);
        assert_eq!(code(0), Some(Band::Crushed));
        assert_eq!(code(12), Some(Band::NearBlack));
        assert_eq!(code(64), None);
        // 18% grey in Rec.709 is 41 IRE.
        assert_eq!(code(104), Some(Band::MidGray));
        assert_eq!(code(143), Some(Band::Skin));
        assert_eq!(code(240), Some(Band::NearClip));
        assert_eq!(code(255), Some(Band::Clipped));
        for pair in Band::ALL.windows(2) {
            assert!(pair[0].ire().1 <= pair[1].ire().0, "{pair:?} overlap");
        }
    }

    #[test]
    fn false_color_luma_takes_the_matrix() {
        let green = [0.0, 1.0, 0.0];
        assert!((luma(green, Matrix::Bt709) - 0.7152).abs() < 1e-4);
        assert!((luma(green, Matrix::Bt601) - 0.587).abs() < 1e-4);
        assert!((luma([1.0; 3], Matrix::Bt2020) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn peaking_marks_a_step_by_the_sensitivity() {
        let edge = |step: f32, s| is_edge(0.5, [0.5, 0.5, 0.5 + step, 0.5], s);
        assert!(edge(0.3, Sensitivity::Low));
        assert!(!edge(0.15, Sensitivity::Low));
        assert!(edge(0.15, Sensitivity::Mid));
        assert!(!edge(0.08, Sensitivity::Mid));
        assert!(edge(0.08, Sensitivity::High));
        assert!(!edge(0.02, Sensitivity::High));
    }
}
