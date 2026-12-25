//! Timecode, frame number and playhead time. Frame and timecode conversions are integer-only.

use std::fmt;

use crate::model::{MediaInfo, Rational, TrackKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timecode {
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub frames: u32,
    /// Shown as `;` before the frames.
    pub drop_frame: bool,
}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sep = if self.drop_frame { ';' } else { ':' };
        write!(
            f,
            "{:02}:{:02}:{:02}{sep}{:02}",
            self.hours, self.minutes, self.seconds, self.frames
        )
    }
}

/// Parses `HH:MM:SS:FF`. A `;` or `.` before the frames means drop-frame, a `:` means non-drop.
pub fn parse_timecode(text: &str) -> Option<Timecode> {
    let text = text.trim();
    let (head, frames) = text.rsplit_once([':', ';', '.'])?;
    let sep = text.as_bytes()[head.len()];
    let mut parts = head.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let field = |s: &str, max_digits: usize| -> Option<u32> {
        (!s.is_empty() && s.len() <= max_digits && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())?
    };
    let (hours, minutes, seconds, frames) =
        (field(h, 2)?, field(m, 2)?, field(s, 2)?, field(frames, 3)?);
    if minutes > 59 || seconds > 59 {
        return None;
    }
    Some(Timecode {
        hours,
        minutes,
        seconds,
        frames,
        drop_frame: sep != b':',
    })
}

/// A frame rate with the counting rules of its timecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimecodeRate {
    rate: Rational,
    /// Frames counted per second in the timecode (30 for 29.97).
    nominal: u32,
    /// Timecode numbers skipped at each minute that is not a multiple of 10, when drop-frame is on.
    drop_per_minute: u32,
}

impl TimecodeRate {
    /// `None` for a rate below 1 fps or with a zero part.
    pub fn new(rate: Rational) -> Option<Self> {
        if rate.num == 0 || rate.den == 0 {
            return None;
        }
        let nominal =
            u32::try_from((u64::from(rate.num) + u64::from(rate.den) / 2) / u64::from(rate.den))
                .ok()?;
        if nominal == 0 {
            return None;
        }
        let ntsc = u64::from(rate.den) == 1001 && matches!(rate.num, 30000 | 60000);
        Some(Self {
            rate,
            nominal,
            drop_per_minute: if ntsc { nominal / 15 } else { 0 },
        })
    }

    pub fn rate(&self) -> Rational {
        self.rate
    }

    /// Drop-frame exists only at 29.97 and 59.94.
    pub fn supports_drop_frame(&self) -> bool {
        self.drop_per_minute > 0
    }

    fn drop(&self, drop_frame: bool) -> u64 {
        if drop_frame {
            u64::from(self.drop_per_minute)
        } else {
            0
        }
    }

    fn frames_per_10_min(&self, drop: u64) -> u64 {
        u64::from(self.nominal) * 600 - 9 * drop
    }

    /// Frames in 24 hours of timecode, where the timecode wraps.
    pub fn frames_per_day(&self, drop_frame: bool) -> u64 {
        self.frames_per_10_min(self.drop(drop_frame)) * 144
    }

    /// Timecode for a frame count. Wraps at 24 hours. Drop-frame applies only when the rate supports it.
    pub fn frame_to_timecode(&self, frame: u64, drop_frame: bool) -> Timecode {
        let drop_frame = drop_frame && self.supports_drop_frame();
        let drop = self.drop(drop_frame);
        let nominal = u64::from(self.nominal);
        let mut frame = frame % self.frames_per_day(drop_frame);

        if drop > 0 {
            let per_10 = self.frames_per_10_min(drop);
            let per_min = nominal * 60 - drop;
            let tens = frame / per_10;
            let rem = frame % per_10;
            // The first minute of each ten keeps all its numbers.
            frame += 9 * drop * tens;
            if rem >= drop {
                frame += drop * ((rem - drop) / per_min);
            }
        }

        let frames = frame % nominal;
        let total_secs = frame / nominal;
        Timecode {
            hours: (total_secs / 3600 % 24) as u32,
            minutes: (total_secs / 60 % 60) as u32,
            seconds: (total_secs % 60) as u32,
            frames: frames as u32,
            drop_frame,
        }
    }

    /// Frame count for a timecode. `None` when a field is out of range for this rate, or when the
    /// timecode names one of the numbers that drop-frame skips. A drop-frame timecode at a rate
    /// without drop-frame counts as non-drop.
    pub fn timecode_to_frame(&self, tc: Timecode) -> Option<u64> {
        let drop_frame = tc.drop_frame && self.supports_drop_frame();
        let drop = self.drop(drop_frame);
        let nominal = u64::from(self.nominal);
        let (h, m, s, f) = (
            u64::from(tc.hours),
            u64::from(tc.minutes),
            u64::from(tc.seconds),
            u64::from(tc.frames),
        );
        if h > 23 || m > 59 || s > 59 || f >= nominal {
            return None;
        }
        if drop > 0 && s == 0 && m % 10 != 0 && f < drop {
            return None;
        }
        let total_min = h * 60 + m;
        let frames = (total_min * 60 + s) * nominal + f;
        Some(frames - drop * (total_min - total_min / 10))
    }
}

/// The start timecode in the file: the timecode track, then the video track, then the container.
/// `None` when the file has none, which is normal. The readout then starts at 00:00:00:00.
pub fn start_timecode(info: &MediaInfo) -> Option<Timecode> {
    let from_track = |wanted: fn(&crate::Track) -> bool| {
        info.tracks
            .iter()
            .filter(|t| wanted(t))
            .find_map(|t| parse_timecode(t.tags.get("timecode")?))
    };
    from_track(|t| t.is_timecode_track())
        .or_else(|| from_track(|t| t.kind == TrackKind::Video))
        .or_else(|| parse_timecode(info.container.tags.get("timecode")?))
}

/// `round((t - first) x rate)`. Times are seconds, so the input is a float. The rate stays a fraction,
/// and the product is divided once, so 1001-based rates do not drift.
pub fn frame_number_from_time(t_secs: f64, first_frame_secs: f64, rate: Rational) -> i64 {
    ((t_secs - first_frame_secs) * f64::from(rate.num) / f64::from(rate.den)).round() as i64
}

/// Time in seconds of a frame number. The inverse of `frame_number_from_time`.
pub fn time_from_frame_number(frame: i64, first_frame_secs: f64, rate: Rational) -> f64 {
    first_frame_secs + frame as f64 * f64::from(rate.den) / f64::from(rate.num)
}

#[cfg(test)]
mod tests {
    use super::frame_number_from_time as time_to_frame;
    use super::*;
    use crate::parse_ffprobe;

    const fn r(num: u32, den: u32) -> Rational {
        Rational { num, den }
    }

    fn rate(num: u32, den: u32) -> TimecodeRate {
        TimecodeRate::new(r(num, den)).unwrap()
    }

    fn tc(h: u32, m: u32, s: u32, f: u32, drop_frame: bool) -> Timecode {
        Timecode {
            hours: h,
            minutes: m,
            seconds: s,
            frames: f,
            drop_frame,
        }
    }

    #[test]
    fn tc_ndf_round_trip() {
        let rates = [
            r(24000, 1001),
            r(24, 1),
            r(25, 1),
            r(30, 1),
            r(50, 1),
            r(60, 1),
        ];
        for rt in rates {
            let rate = TimecodeRate::new(rt).unwrap();
            let day = rate.frames_per_day(false);
            assert_eq!(day, u64::from(rate.nominal) * 86400);
            // A stride that is coprime with every frames-per-second hits all digit positions.
            for frame in (0..day).step_by(997) {
                let t = rate.frame_to_timecode(frame, false);
                assert!(!t.drop_frame);
                assert_eq!(
                    rate.timecode_to_frame(t),
                    Some(frame),
                    "{rt:?} frame {frame}"
                );
            }
            let last = rate.frame_to_timecode(day - 1, false);
            assert_eq!(
                last.to_string(),
                format!("23:59:59:{:02}", rate.nominal - 1)
            );
        }
    }

    #[test]
    fn tc_df_round_trip_every_frame_near_drops() {
        for (num, per_min_drop) in [(30000, 2), (60000, 4)] {
            let rate = rate(num, 1001);
            assert_eq!(rate.drop_per_minute, per_min_drop);
            let day = rate.frames_per_day(true);
            for frame in (0..22 * 600 * rate.nominal as u64).chain(day - 5000..day) {
                let t = rate.frame_to_timecode(frame, true);
                assert!(t.drop_frame);
                assert_eq!(rate.timecode_to_frame(t), Some(frame));
            }
            for frame in (0..day).step_by(991) {
                let t = rate.frame_to_timecode(frame, true);
                assert_eq!(rate.timecode_to_frame(t), Some(frame));
            }
        }
    }

    #[test]
    fn tc_df_2997_known_values() {
        let rate = rate(30000, 1001);
        let at = |f| rate.frame_to_timecode(f, true).to_string();
        assert_eq!(at(0), "00:00:00;00");
        assert_eq!(at(1799), "00:00:59;29");
        assert_eq!(at(1800), "00:01:00;02");
        assert_eq!(at(3598), "00:02:00;02");
        assert_eq!(at(17982), "00:10:00;00");
        assert_eq!(at(107892), "01:00:00;00");
        assert_eq!(rate.frames_per_day(true), 2_589_408);
        // Frames 00 and 01 of a non-tenth minute do not exist.
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 0, true)), None);
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 1, true)), None);
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 2, true)), Some(1800));
        assert_eq!(rate.timecode_to_frame(tc(0, 10, 0, 0, true)), Some(17982));
        assert_eq!(rate.timecode_to_frame(tc(1, 0, 0, 0, true)), Some(107892));
    }

    #[test]
    fn tc_df_5994_known_values() {
        let rate = rate(60000, 1001);
        let at = |f| rate.frame_to_timecode(f, true).to_string();
        assert_eq!(at(3599), "00:00:59;59");
        assert_eq!(at(3600), "00:01:00;04");
        assert_eq!(at(35964), "00:10:00;00");
        assert_eq!(at(215784), "01:00:00;00");
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 3, true)), None);
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 4, true)), Some(3600));
    }

    #[test]
    fn tc_df_flag_ignored_where_drop_frame_does_not_exist() {
        let r25 = rate(25, 1);
        assert!(!r25.supports_drop_frame());
        let t = r25.frame_to_timecode(1800, true);
        assert_eq!(t.to_string(), "00:01:12:00");
        assert_eq!(r25.timecode_to_frame(tc(0, 1, 0, 0, true)), Some(1500));
        // 23.976 and 24 never drop.
        assert!(!rate(24000, 1001).supports_drop_frame());
        // 30 fps exact is not 29.97.
        assert!(!rate(30, 1).supports_drop_frame());
    }

    #[test]
    fn tc_parse_separator() {
        assert_eq!(parse_timecode("01:02:03;04"), Some(tc(1, 2, 3, 4, true)));
        assert_eq!(parse_timecode("01:02:03.04"), Some(tc(1, 2, 3, 4, true)));
        assert_eq!(parse_timecode("01:02:03:04"), Some(tc(1, 2, 3, 4, false)));
        assert_eq!(
            parse_timecode(" 10:00:00:00 "),
            Some(tc(10, 0, 0, 0, false))
        );
        assert_eq!(
            parse_timecode("00:00:00;00").unwrap().to_string(),
            "00:00:00;00"
        );
    }

    #[test]
    fn tc_parse_takes_the_last_second_of_an_hour() {
        assert_eq!(
            parse_timecode("23:59:59:24"),
            Some(tc(23, 59, 59, 24, false))
        );
        assert_eq!(parse_timecode("00:59:59;29"), Some(tc(0, 59, 59, 29, true)));
    }

    #[test]
    fn tc_non_drop_at_2997_counts_30_frames_every_second() {
        let rate = rate(30000, 1001);
        let at = |f| rate.frame_to_timecode(f, false).to_string();
        // No number is skipped, so one hour of frames reads 3.6 s short of an hour.
        assert_eq!(at(1800), "00:01:00:00");
        assert_eq!(at(107892), "00:59:56:12");
        assert_eq!(rate.timecode_to_frame(tc(0, 1, 0, 0, false)), Some(1800));
    }

    #[test]
    fn tc_parse_rejects_bad_text() {
        for bad in [
            "",
            "1",
            "01:02:03",
            "01:02",
            "aa:bb:cc:dd",
            "01:60:00:00",
            "01:00:60:00",
            "01;02;03;04",
            "01:02:03:",
            "01:02:03:-1",
            "001:02:03:04",
            "01:02:03:0004",
            "01:02:03:04:05",
            ":::",
            "01:02:03;+4",
        ] {
            assert_eq!(parse_timecode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn tc_wraps_at_24h() {
        let ndf = rate(25, 1);
        let day = ndf.frames_per_day(false);
        assert_eq!(ndf.frame_to_timecode(day, false).to_string(), "00:00:00:00");
        assert_eq!(
            ndf.frame_to_timecode(day + 26, false).to_string(),
            "00:00:01:01"
        );
        let df = rate(30000, 1001);
        let day = df.frames_per_day(true);
        assert_eq!(
            df.frame_to_timecode(day - 1, true).to_string(),
            "23:59:59;29"
        );
        assert_eq!(df.frame_to_timecode(day, true).to_string(), "00:00:00;00");
        assert_eq!(
            df.frame_to_timecode(day + 1800, true).to_string(),
            "00:01:00;02"
        );
        // Hours above 23 are not a valid timecode.
        assert_eq!(ndf.timecode_to_frame(tc(24, 0, 0, 0, false)), None);
    }

    #[test]
    fn tc_rate_edge_cases() {
        assert!(TimecodeRate::new(r(0, 1)).is_none());
        assert!(TimecodeRate::new(r(30, 0)).is_none());
        // Below 0.5 fps there is no frame count per second.
        assert!(TimecodeRate::new(r(1, 3)).is_none());
        assert_eq!(rate(120, 1).nominal, 120);
        // The frame field is out of range for the rate.
        assert_eq!(rate(25, 1).timecode_to_frame(tc(0, 0, 0, 25, false)), None);
        // So is minute or second 60.
        assert_eq!(rate(25, 1).timecode_to_frame(tc(0, 60, 0, 0, false)), None);
        assert_eq!(rate(25, 1).timecode_to_frame(tc(0, 0, 60, 0, false)), None);
    }

    #[test]
    fn tc_start_lookup_order() {
        let json = |container: Option<&str>, video: Option<&str>, tmcd: Option<&str>| {
            let tag = |v: Option<&str>| {
                v.map(|v| format!(r#","tags":{{"timecode":"{v}"}}"#))
                    .unwrap_or_default()
            };
            let data = if tmcd.is_some() {
                format!(
                    r#",{{"index":2,"codec_type":"data","codec_tag_string":"tmcd"{}}}"#,
                    tag(tmcd)
                )
            } else {
                String::new()
            };
            let c = container
                .map(|v| format!(r#","tags":{{"TIMECODE":"{v}"}}"#))
                .unwrap_or_default();
            format!(
                r#"{{"streams":[{{"index":0,"codec_type":"video"{}}},{{"index":1,"codec_type":"audio","channels":2}}{data}],"format":{{"format_name":"mov"{c}}}}}"#,
                tag(video)
            )
        };
        let start = |c, v, t| start_timecode(&parse_ffprobe(&json(c, v, t)).unwrap());

        let all = start(
            Some("03:00:00:00"),
            Some("02:00:00:00"),
            Some("01:00:00:00"),
        );
        assert_eq!(all, Some(tc(1, 0, 0, 0, false)));
        let no_track = start(Some("03:00:00:00"), Some("02:00:00:00"), None);
        assert_eq!(no_track, Some(tc(2, 0, 0, 0, false)));
        let container_only = start(Some("03:00:00;00"), None, None);
        assert_eq!(container_only, Some(tc(3, 0, 0, 0, true)));
        assert_eq!(start(None, None, None), None);
        // A tag that is not a timecode does not hide a good one further down.
        let bad_first = start(Some("03:00:00:00"), Some("nonsense"), Some("junk"));
        assert_eq!(bad_first, Some(tc(3, 0, 0, 0, false)));
    }

    #[test]
    fn tc_start_from_fixtures() {
        let fx = |name: &str| {
            let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
            parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        assert_eq!(start_timecode(&fx("df")), Some(tc(1, 0, 0, 0, true)));
        assert_eq!(
            start_timecode(&fx("mov_prores_16ch")),
            Some(tc(1, 0, 0, 0, false))
        );
        assert_eq!(
            start_timecode(&fx("mxf_16_mono")),
            Some(tc(10, 0, 0, 0, false))
        );
        assert_eq!(start_timecode(&fx("mkv_basic")), None);
    }

    #[test]
    fn frame_number_from_time() {
        let ten_hours = 10 * 3600;
        for rt in [
            r(30000, 1001),
            r(24000, 1001),
            r(60000, 1001),
            r(25, 1),
            r(50, 1),
        ] {
            let frames = ten_hours * i64::from(rt.num) / i64::from(rt.den);
            for first in [0.0, 0.033, 3600.0] {
                for n in (0..=frames).step_by(101).chain(frames - 100..=frames) {
                    let t = time_from_frame_number(n, first, rt);
                    assert_eq!(time_to_frame(t, first, rt), n, "{rt:?} first {first} n {n}");
                    // Half a frame either side stays on the same frame.
                    let half = f64::from(rt.den) / f64::from(rt.num) * 0.49;
                    assert_eq!(time_to_frame(t + half, first, rt), n);
                    assert_eq!(time_to_frame(t - half, first, rt), n);
                }
            }
        }
        // Before the first frame the number is negative.
        assert_eq!(time_to_frame(0.0, 1.0, r(25, 1)), -25);
        // 600 s is just past frame 17982 at 30000/1001, so it rounds to it.
        let t = time_from_frame_number(17982, 0.0, r(30000, 1001));
        assert_eq!(time_to_frame(t, 0.0, r(30000, 1001)), 17982);
        assert_eq!(time_to_frame(600.0, 0.0, r(30000, 1001)), 17982);
    }
}
