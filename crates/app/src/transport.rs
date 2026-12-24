//! Transport commands, the transport state that the view model shows, and the timecode and
//! frame number readout of SPEC 4.4.

use anyplay_player::{Backend, Error, ScrubMode, Transport};
use anyplay_probe::{Rational, Timecode, TimecodeRate, frame_number_at, frame_number_from_time};
use anyplay_ui::action::Action;
use std::sync::Arc;

/// What the operator asked for, from a button, a key or the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Space.
    Toggle,
    /// PLAY: forward at 1x. Does nothing while a forward play runs.
    Play,
    /// L: forward, one speed step faster with each press.
    ShuttleForward,
    /// J: backward, one speed step faster with each press.
    PlayBackward,
    /// The PAUSE button: pause, and a press while paused goes to the first frame.
    Stop,
    /// K: pause only. A press while paused does nothing.
    Pause,
    StepForward,
    StepBack,
    GoToStart,
    GoToEnd,
    /// Return: the first frame of the file, with the play state and speed kept.
    Restart,
    /// Seconds. A press on the timeline, a fault, the end of a drag.
    SeekTo(f64),
    /// Seconds. The pointer drags on the timeline: the seeks are rate limited.
    Scrub(f64),
    /// The SCRUB setting. Sent before each scrub step, so it needs no state to restore.
    SetScrub(ScrubMode),
    /// The speed button. Negative is backward. While stopped it is the speed of the next PLAY.
    SetSpeed(f32),
    /// Seconds, IN and OUT. `None` plays through OUT with no loop.
    SetLoop(Option<(f64, f64)>),
}

/// The player's scrub mode for the setting in the UI.
pub fn scrub_mode(m: anyplay_ui::model::ScrubMode) -> ScrubMode {
    match m {
        anyplay_ui::model::ScrubMode::Speed => ScrubMode::Speed,
        anyplay_ui::model::ScrubMode::Quality => ScrubMode::Quality,
    }
}

/// The command that a transport button sends. A key sends the same command, so the buttons and
/// the keys cannot differ in the speed rule.
pub fn cmd_for(action: &Action) -> Option<Cmd> {
    Some(match action {
        Action::Pause => Cmd::Stop,
        Action::PlayPause => Cmd::Toggle,
        Action::PlayBackward => Cmd::PlayBackward,
        Action::ShuttleForward => Cmd::ShuttleForward,
        Action::StepForward => Cmd::StepForward,
        Action::StepBack => Cmd::StepBack,
        Action::GoToStart => Cmd::GoToStart,
        Action::GoToEnd => Cmd::GoToEnd,
        _ => return None,
    })
}

/// Sends one command to the transport of a file. A camera takes none: the caller checks.
pub fn apply(t: &mut Transport, b: &impl Backend, cmd: Cmd, now: f64) -> Result<(), Error> {
    match cmd {
        Cmd::Toggle => t.toggle(b, now),
        Cmd::Play => t.play(b, now),
        Cmd::ShuttleForward => t.press_l(b, now),
        Cmd::PlayBackward => t.press_j(b, now),
        Cmd::Stop => t.stop(b, now),
        Cmd::Pause => t.pause(b, now),
        Cmd::StepForward => t.step_forward(b, now),
        Cmd::StepBack => t.step_back(b, now),
        Cmd::GoToStart => t.go_to_start(b, now),
        Cmd::GoToEnd => t.go_to_end(b, now),
        Cmd::Restart => t.restart(b, now),
        Cmd::SeekTo(s) => t.seek(b, s, now),
        Cmd::Scrub(s) => t.scrub(b, s, now),
        Cmd::SetScrub(m) => {
            t.set_scrub_mode(m);
            Ok(())
        }
        Cmd::SetSpeed(s) => t.set_speed(b, s, now),
        Cmd::SetLoop(range) => t.set_loop(b, range),
    }
}

/// The transport state of a file for the view model.
pub fn state_of(t: &Transport, position: f64, duration: f64) -> TransportState {
    TransportState {
        playing: t.shuttle().is_playing(),
        speed: t.speed(),
        position,
        duration,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransportState {
    pub playing: bool,
    /// Negative is backward.
    pub speed: f32,
    /// Seconds. 0 until mpv has a position.
    pub position: f64,
    pub duration: f64,
}

impl Default for TransportState {
    fn default() -> Self {
        Self {
            playing: false,
            speed: 1.0,
            position: 0.0,
            duration: 0.0,
        }
    }
}

/// What the readout needs to know about the open file. The header probe fills the start
/// timecode and the VFR fact, mpv fills the rate, and a packet scan fills the frame times.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeBase {
    pub start: Option<Timecode>,
    pub rate: Option<Rational>,
    /// Header probe marked the file as variable frame rate, or the scan found it so.
    pub vfr: bool,
    /// Seconds of the first frame.
    pub first_frame_secs: f64,
    /// Presentation times of the video frames from the packet scan, sorted.
    pub scan_times: Option<Arc<Vec<f64>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Readout {
    pub timecode: String,
    pub drop_frame: bool,
    pub frame_number: Option<u64>,
    pub frame_approximate: bool,
    pub frame_rate: Option<f64>,
}

/// mpv reports the rate as a float. Snaps it to the fraction that the file means, so that
/// 29.97 is 30000/1001 and the timecode math does not drift.
pub fn snap_rate(fps: f64) -> Option<Rational> {
    if !fps.is_finite() || fps < 1.0 || fps > 1000.0 {
        return None;
    }
    for n in [24u32, 30, 60, 120] {
        let ntsc = f64::from(n) * 1000.0 / 1001.0;
        if (fps - ntsc).abs() < 0.005 {
            return Some(Rational {
                num: n * 1000,
                den: 1001,
            });
        }
    }
    if (fps - fps.round()).abs() < 0.001 {
        return Some(Rational {
            num: fps.round() as u32,
            den: 1,
        });
    }
    Some(Rational {
        num: (fps * 1000.0).round() as u32,
        den: 1000,
    })
}

/// The rate of the file: mpv's average, or the header's base rate when lost frames or a coarse
/// clock moved the average away from it by less than 1%.
pub fn file_rate(fps: f64, base: Option<Rational>) -> Option<Rational> {
    let snapped = snap_rate(fps)?;
    if snapped.den != 1000 {
        return Some(snapped);
    }
    base.filter(|b| b.den > 0)
        .map(rate_f64)
        .filter(|b| (fps / b - 1.0).abs() < 0.01)
        .and_then(snap_rate)
        .or(Some(snapped))
}

fn rate_f64(r: Rational) -> f64 {
    f64::from(r.num) / f64::from(r.den)
}

/// The timecode and frame number for a playhead.
///
/// With a packet scan the frame number is the index of the frame on screen, exact, and the
/// timecode counts from it. Without a scan the number is `round((playhead - first) x rate)`,
/// approximate (SPEC 4.4), and a variable frame rate file marks the timecode too.
pub fn readout(tb: &TimeBase, playhead: f64) -> Readout {
    let Some(rate) = tb.rate else {
        return Readout {
            timecode: String::new(),
            drop_frame: false,
            frame_number: None,
            frame_approximate: false,
            frame_rate: None,
        };
    };
    let tcr = TimecodeRate::new(rate);
    let scan = tb.scan_times.as_deref().filter(|t| !t.is_empty());
    // `aim()` seeks a quarter frame early, so mpv reports a time just before the frame.
    let lead = 0.25 / rate_f64(rate).max(1.0);
    let (frame, approximate) = match scan.and_then(|t| frame_number_at(t, playhead + lead)) {
        Some(i) => (i as i64, false),
        None => (
            frame_number_from_time(playhead, tb.first_frame_secs, rate).max(0),
            true,
        ),
    };
    let start = tb.start;
    let drop_frame =
        start.is_some_and(|s| s.drop_frame) && tcr.is_some_and(|r| r.supports_drop_frame());
    let timecode = tcr
        .map(|tcr| {
            let offset = start.and_then(|s| tcr.timecode_to_frame(s)).unwrap_or(0);
            let tc = tcr.frame_to_timecode(offset + frame as u64, drop_frame);
            // A scanned file has an exact frame, so the mark goes away with the scan.
            let mark = if tb.vfr && approximate { "~" } else { "" };
            format!("{mark}{tc}")
        })
        .unwrap_or_default();
    Readout {
        timecode,
        drop_frame,
        frame_number: Some(frame as u64),
        frame_approximate: approximate,
        frame_rate: Some(rate_f64(rate)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_lost_frames_keeps_drop_frame() {
        let r = |num, den| Some(Rational { num, den });
        let ntsc = r(30000, 1001);
        // 5 lost frames in 130 s give an average of 29.93158.
        assert_eq!(file_rate(29.93158, ntsc), ntsc);
        // A short clip with a coarse clock, and a header that rounds its own rate.
        assert_eq!(file_rate(18000.0 / 601.0, ntsc), ntsc);
        assert_eq!(file_rate(29.93158, r(2997, 100)), ntsc);
        // A rate that needs no help stays, whatever the header says.
        assert_eq!(file_rate(30.0, ntsc), r(30, 1));
        assert_eq!(file_rate(30000.0 / 1001.0, r(30, 1)), ntsc);
        // The header's rate is another one: a variable rate, or fields.
        assert_eq!(file_rate(12.5, r(25, 1)), r(12500, 1000));
        assert_eq!(file_rate(29.93158, r(60000, 1001)), r(29932, 1000));
        assert_eq!(file_rate(29.93158, r(0, 0)), r(29932, 1000));
        assert_eq!(file_rate(29.93158, None), r(29932, 1000));
        assert_eq!(file_rate(0.0, ntsc), None);
    }

    #[test]
    fn snaps_ntsc_and_integer_rates() {
        assert_eq!(
            snap_rate(29.97),
            Some(Rational {
                num: 30000,
                den: 1001
            })
        );
        assert_eq!(
            snap_rate(29.970029970029973),
            Some(Rational {
                num: 30000,
                den: 1001
            })
        );
        assert_eq!(
            snap_rate(23.976),
            Some(Rational {
                num: 24000,
                den: 1001
            })
        );
        assert_eq!(
            snap_rate(59.94),
            Some(Rational {
                num: 60000,
                den: 1001
            })
        );
        assert_eq!(snap_rate(25.0), Some(Rational { num: 25, den: 1 }));
        assert_eq!(
            snap_rate(12.5),
            Some(Rational {
                num: 12500,
                den: 1000
            })
        );
        assert_eq!(snap_rate(0.0), None);
        assert_eq!(snap_rate(f64::NAN), None);
    }
}
