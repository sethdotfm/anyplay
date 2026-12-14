//! The fault list of SPEC 9 that does not come from the meters: what the header probe, mpv and
//! the jobs say. The meters' own faults come from `audio.rs`. A state with no annunciator (the
//! level above the true-peak limit, HDR tone mapping, VFR) is not in this list.

use anyplay_meters::scan::LoudnessScan;
use anyplay_ui::model::{Fault, FaultKind, Level, Mark};

/// A fault that mpv logged during playback.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFault {
    pub kind: PlayerFaultKind,
    /// Playhead seconds when it was seen.
    pub time: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerFaultKind {
    /// The demuxer lost data: the file is damaged, or the share went away.
    Read,
    Decode,
}

/// What `build` reads. One value for each row of SPEC 9 that has a source outside the meters.
#[derive(Default)]
pub struct FaultInputs<'a> {
    /// The header probe failed or timed out.
    pub probe_failed: bool,
    pub color_assumed: bool,
    /// Frames dropped since the last reset, and the playhead when the first one was seen.
    pub dropped_frames: u64,
    pub dropped_first_time: Option<f64>,
    pub player_faults: &'a [PlayerFault],
    /// A job exited with an error: its last error line. The line goes to the FILE tab.
    pub measurement_failed: bool,
}

pub fn build(i: &FaultInputs) -> Vec<Fault> {
    let mut out = Vec::new();
    if i.probe_failed {
        out.push(Fault::new(FaultKind::StatsNotAvailable));
    }
    if i.color_assumed {
        out.push(Fault::new(FaultKind::ColorAssumed));
    }
    if i.dropped_frames > 0 {
        out.push(match i.dropped_first_time {
            Some(t) => Fault::at(FaultKind::DroppedFrames, t),
            None => Fault::new(FaultKind::DroppedFrames),
        });
    }
    let first = |kind| {
        i.player_faults
            .iter()
            .filter(|f| f.kind == kind)
            .map(|f| f.time)
            .min_by(f64::total_cmp)
    };
    if let Some(t) = first(PlayerFaultKind::Decode) {
        out.push(Fault::at(FaultKind::DecodeError, t));
    }
    if i.player_faults
        .iter()
        .any(|f| f.kind == PlayerFaultKind::Read)
    {
        out.push(Fault::new(FaultKind::CannotReadFile));
    }
    if i.measurement_failed {
        out.push(Fault::new(FaultKind::MeasurementFailed));
    }
    out
}

/// Timeline marks (SPEC 7.7): every fault that has a time, and each clip run of the loudness scan.
pub fn marks(faults: &[Fault], scan: Option<&LoudnessScan>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = faults
        .iter()
        .filter_map(|f| {
            f.first_time.map(|t| Mark {
                seconds: t,
                level: f.level(),
            })
        })
        .collect();
    if let Some(s) = scan {
        marks.extend(s.clips.iter().map(|c| Mark {
            seconds: c.start_s,
            level: Level::Warning,
        }));
    }
    marks.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    marks.dedup_by(|a, b| a.seconds == b.seconds && a.level == b.level);
    marks
}
