//! Clock text with fixed-width fields. Timecode math is in `anyplay-probe`; these only print.

/// `HH:MM:SS`.
pub fn hms(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// `HH:MM:SS.mmm` from milliseconds.
pub fn hms_millis(millis: u64) -> String {
    format!("{}.{:03}", hms(millis / 1000), millis % 1000)
}

/// `HH:MM:SS` and a frame field joined by `separator` (":" or ";" for drop frame).
pub fn hms_frames(seconds: u64, separator: char, frame: u64) -> String {
    format!("{}{separator}{frame:02}", hms(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text_pads_every_field() {
        assert_eq!(hms(0), "00:00:00");
        assert_eq!(hms(3 * 3600 + 7 * 60 + 9), "03:07:09");
        assert_eq!(hms_millis(61_005), "00:01:01.005");
        assert_eq!(hms_frames(3661, ';', 4), "01:01:01;04");
    }
}
