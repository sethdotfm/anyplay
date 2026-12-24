//! NDI timecode: a count of 100 ns ticks that the sender sets (often the time of day). AnyPlay
//! shows it as SMPTE timecode at the source's frame rate.

use anyplay_probe::{Rational, Timecode, TimecodeRate};

/// The SDK's "synthesize" value: the sender set no timecode.
pub const NO_TIMECODE: i64 = i64::MAX;

const TICKS_PER_SECOND: i128 = 10_000_000;

/// The timecode of `ticks` at `fps_num / fps_den`, drop frame at 29.97 and 59.94. `None` for
/// the no-timecode value, a negative count or a rate of zero.
pub fn to_smpte(ticks: i64, fps_num: u32, fps_den: u32) -> Option<Timecode> {
    if ticks == NO_TIMECODE || ticks < 0 || fps_den == 0 {
        return None;
    }
    let rate = TimecodeRate::new(Rational {
        num: fps_num,
        den: fps_den,
    })?;
    // Senders often count from 1970. Frames counted over years drift from the day at NTSC rates,
    // by about half an hour at 29.97, so only the time of day is converted.
    let day = i128::from(ticks) % (86_400 * TICKS_PER_SECOND);
    let frame = day * i128::from(fps_num) / (TICKS_PER_SECOND * i128::from(fps_den));
    let frame = u64::try_from(frame).ok()?;
    Some(rate.frame_to_timecode(frame, rate.supports_drop_frame()))
}
