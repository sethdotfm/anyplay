//! Integrated loudness and true peak over the IN to OUT range (SPEC 6.2).
//!
//! `ebur128` counts from the last restart of its graph and has no way to drop old blocks. This
//! type decides when the cells must clear and when the graph must restart, and what the cells show.

/// The range in seconds of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

/// The two values that the range limits. `None` is no value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gated {
    pub integrated_lufs: Option<f32>,
    pub true_peak_dbtp: Option<f32>,
}

impl Gated {
    pub const NONE: Gated = Gated {
        integrated_lufs: None,
        true_peak_dbtp: None,
    };
}

/// What the caller does after `step`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// The cells drop their values.
    pub clear: bool,
    /// The caller restarts the loudness stages. A seek restarts them already, so a pass through
    /// IN by a loop wrap or a seek does not ask for it.
    pub restart_graph: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Before,
    Inside,
    After,
}

/// A step back by more than this is a seek or a loop wrap. Positions arrive every UI frame.
const BACKWARD_TOLERANCE: f64 = 0.05;
/// A step forward by more than this is a seek, not play. Speeds go to 8x, and a frame is far under a second.
const FORWARD_JUMP: f64 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct RangeLoudness {
    range: Option<Span>,
    last: Option<f64>,
    from: Option<f64>,
    phase: Option<Phase>,
    held: Gated,
    /// This frame cleared, and the graph may still report the old pass.
    cleared: bool,
}

impl RangeLoudness {
    /// Call on each UI frame, before `gate`.
    pub fn step(&mut self, range: Option<Span>, position: f64) -> Step {
        let step = self.advance(range, position);
        self.cleared = step.clear;
        step
    }

    fn advance(&mut self, range: Option<Span>, position: f64) -> Step {
        let last = self.last.replace(position);
        let jump =
            last.is_some_and(|l| position < l - BACKWARD_TOLERANCE || position > l + FORWARD_JUMP);
        let phase = match range {
            Some(s) if position < s.start => Phase::Before,
            Some(s) if position > s.end => Phase::After,
            _ => Phase::Inside,
        };
        let was = self.phase.replace(phase);
        let changed = range != self.range;
        self.range = range;

        if changed {
            self.from = Some(position);
            self.held = Gated::NONE;
            // First call with no range has nothing to restart.
            let first_plain = last.is_none() && range.is_none();
            return Step {
                clear: !first_plain,
                restart_graph: !first_plain,
            };
        }
        let entered = phase == Phase::Inside && was != Some(Phase::Inside);
        let wrapped = phase == Phase::Inside && jump;
        if self.from.is_none() || (range.is_none() && jump) {
            self.from = Some(position);
        }
        if range.is_none() {
            return Step::default();
        }
        if entered || wrapped {
            self.held = Gated::NONE;
            self.from = Some(if jump {
                position
            } else {
                range.map_or(position, |s| s.start)
            });
            return Step {
                clear: true,
                restart_graph: entered && !jump,
            };
        }
        Step::default()
    }

    /// The values the cells show for the raw values of the graph.
    pub fn gate(&mut self, raw: Gated) -> Gated {
        match (self.range, self.phase) {
            (None, _) => raw,
            (Some(_), Some(Phase::Inside)) => {
                if self.cleared {
                    return Gated::NONE;
                }
                self.held = raw;
                raw
            }
            (Some(_), Some(Phase::After)) => self.held,
            _ => Gated::NONE,
        }
    }

    /// Where the shown value starts counting, in seconds.
    pub fn from(&self) -> Option<f64> {
        self.from
    }
}
