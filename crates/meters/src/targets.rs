//! Delivery loudness targets: the published presets, a custom target, and the check of a reading
//! against one. Pure, so the UI and the app share one rule.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    R128,
    Atsc,
    Streaming14,
    Streaming16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub integrated_lufs: f64,
    /// Allowed distance from the integrated target, in LU.
    pub tolerance_lu: f64,
    /// The highest true peak that the delivery allows.
    pub true_peak_dbtp: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Caution,
}

/// The two cautions of a target. Each has a text label, so color is not the only sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caution {
    OutOfTarget,
    TruePeakAboveLimit,
}

impl Caution {
    /// The same words as `labels::OUT_OF_TARGET` and `labels::PEAK_ABOVE_LIMIT` in the UI.
    pub fn label(self) -> &'static str {
        match self {
            Caution::OutOfTarget => "NOT IN TARGET",
            Caution::TruePeakAboveLimit => "PEAK ABOVE LIMIT",
        }
    }
}

/// What the check found. `None` is a value that has no reading yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub integrated: Option<Status>,
    pub true_peak: Option<Status>,
}

impl Check {
    /// The cautions in order: integrated, then true peak.
    pub fn cautions(&self) -> Vec<Caution> {
        let mut out = Vec::new();
        if self.integrated == Some(Status::Caution) {
            out.push(Caution::OutOfTarget);
        }
        if self.true_peak == Some(Status::Caution) {
            out.push(Caution::TruePeakAboveLimit);
        }
        out
    }
}

/// The meters show one decimal, so the check compares what the operator reads.
fn shown(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Slack for the float error of a sum such as -23.0 + 1.0.
const EPS: f64 = 1e-9;

impl Target {
    pub fn preset(p: Preset) -> Self {
        let (integrated_lufs, tolerance_lu, true_peak_dbtp) = match p {
            Preset::R128 => (-23.0, 1.0, -1.0),
            Preset::Atsc => (-24.0, 2.0, -2.0),
            Preset::Streaming14 => (-14.0, 1.0, -1.0),
            Preset::Streaming16 => (-16.0, 1.0, -1.0),
        };
        Self {
            integrated_lufs,
            tolerance_lu,
            true_peak_dbtp,
        }
    }

    /// A value that is not a number keeps the R128 value, and a tolerance below zero is zero, so a
    /// damaged setting cannot make a target that every file fails.
    pub fn custom(integrated_lufs: f64, tolerance_lu: f64, true_peak_dbtp: f64) -> Self {
        let base = Self::preset(Preset::R128);
        let pick = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
        Self {
            integrated_lufs: pick(integrated_lufs, base.integrated_lufs),
            tolerance_lu: pick(tolerance_lu, base.tolerance_lu).max(0.0),
            true_peak_dbtp: pick(true_peak_dbtp, base.true_peak_dbtp),
        }
    }

    pub fn check(&self, integrated_lufs: Option<f64>, true_peak_dbtp: Option<f64>) -> Check {
        let reading = |v: Option<f64>| v.filter(|v| v.is_finite()).map(shown);
        Check {
            integrated: reading(integrated_lufs).map(|v| {
                if (v - self.integrated_lufs).abs() <= self.tolerance_lu + EPS {
                    Status::Ok
                } else {
                    Status::Caution
                }
            }),
            true_peak: reading(true_peak_dbtp).map(|v| {
                if v > self.true_peak_dbtp + EPS {
                    Status::Caution
                } else {
                    Status::Ok
                }
            }),
        }
    }
}
