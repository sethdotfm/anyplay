//! NDI timecode (100 ns ticks) as SMPTE timecode at the source's rate, and the live clock.

use anyplay_ndi_client::timecode::{NO_TIMECODE, to_smpte};
use anyplay_probe::Timecode;

const SECOND: i64 = 10_000_000;

fn tc(h: u32, m: u32, s: u32, f: u32, df: bool) -> Timecode {
    Timecode {
        hours: h,
        minutes: m,
        seconds: s,
        frames: f,
        drop_frame: df,
    }
}

#[test]
fn ndi_timecode_becomes_smpte_at_the_source_rate() {
    // 10:00:00 plus half a second at 25 fps is frame 12.
    let t = 10 * 3600 * SECOND + SECOND / 2;
    assert_eq!(to_smpte(t, 25, 1), Some(tc(10, 0, 0, 12, false)));
    assert_eq!(to_smpte(0, 25, 1), Some(tc(0, 0, 0, 0, false)));
    // A day and one second wraps to 00:00:01:00.
    assert_eq!(
        to_smpte(24 * 3600 * SECOND + SECOND, 50, 1),
        Some(tc(0, 0, 1, 0, false))
    );
    // 29.97 counts drop frame: frame 1800 (60.06 s) is the first of minute 1, label 00:01:00;02.
    let frame_1800 = 1800 * 1001 * SECOND / 30000;
    assert_eq!(
        to_smpte(frame_1800, 30000, 1001),
        Some(tc(0, 1, 0, 2, true))
    );
    // A large time of day as NDI senders use (100 ns since 1970) does not overflow.
    let now = 1_765_000_000 * SECOND;
    assert!(to_smpte(now, 60000, 1001).is_some());
}

#[test]
fn synthesized_ndi_timecode_keeps_the_live_clock() {
    assert_eq!(to_smpte(NO_TIMECODE, 25, 1), None);
    assert_eq!(to_smpte(-1, 25, 1), None, "no time before the epoch");
    assert_eq!(to_smpte(SECOND, 0, 1), None, "no rate, no frames");
}

#[test]
fn ndi_timecode_since_1970_is_the_time_of_day() {
    // 2026-12-24 10:00:00 UTC in ticks: a day boundary plus ten hours.
    let t = (20_811 * 86_400 + 10 * 3600) * SECOND;
    for (num, den) in [(30000, 1001), (60000, 1001), (24000, 1001), (25, 1)] {
        let tc = to_smpte(t, num, den).unwrap();
        // Drop frame and 23.976 labels stay within a minute of the clock.
        let seconds = tc.hours * 3600 + tc.minutes * 60 + tc.seconds;
        assert!(seconds.abs_diff(36_000) < 60, "{num}/{den}: {tc:?}");
    }
}
