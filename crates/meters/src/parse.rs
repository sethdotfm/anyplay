//! Parser for the `ametadata=mode=print` text that the audio tap writes (ADR 0004).
//!
//! The reader feeds raw datagram bytes in any split. The parser works line by line and keeps no
//! per-frame allocation after warm-up: `TapFrame` is `Copy` and fixed size.

/// The channel limit of the meters (SPEC section 6.1).
pub const MAX_CHANNELS: usize = 32;

/// A line longer than this is damaged. It bounds memory when the stream has no newlines.
const MAX_LINE: usize = 4096;

/// The mark after the last value of a record. Over UDP it completes the record at once.
pub(crate) const END_KEY: &str = "anyplay.end";
/// Text after the mark that only fills a datagram.
pub(crate) const FILL_KEY: &str = "anyplay.fill";

/// Which `ebur128` stage a record came from. The text has no marker, so the reader that owns the
/// socket knows the source and gives it to the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoudnessSource {
    /// A whole stereo or surround track, by index in the file's audio track list.
    Track(u8),
    /// The monitor mix: the routed channels, without solo and mute.
    Pair,
}

/// Levels of one channel from `astats`. Dropped or missing values stay at silence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelLevel {
    /// Sample peak in dBFS. `f32::NEG_INFINITY` for digital silence.
    pub peak_db: f32,
    /// RMS over the 1024-sample `astats` frame in dBFS. `f32::NEG_INFINITY` for silence.
    pub rms_db: f32,
    /// `Flat_factor` of the frame. Clipped signals have a high value.
    pub flat_factor: f32,
    /// `Peak_count` of the frame.
    pub peak_count: f32,
}

impl ChannelLevel {
    pub const SILENT: ChannelLevel = ChannelLevel {
        peak_db: f32::NEG_INFINITY,
        rms_db: f32::NEG_INFINITY,
        flat_factor: 0.0,
        peak_count: 0.0,
    };
}

/// EBU R 128 values of one source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub integrated_lufs: f32,
    pub range_lu: f32,
    /// True peak in dBTP, the maximum over the source's channels.
    pub true_peak_dbtp: f32,
}

/// What `ebur128` reports for momentary and short-term loudness while its window has no energy
/// (-120.691), and what it reports for integrated loudness before any block passes the gate
/// (-70). These are not readings.
pub const WINDOW_FLOOR_LUFS: f32 = -120.0;
pub const GATED_FLOOR_LUFS: f32 = -70.0;

/// A momentary or short-term value, or `None` for the empty-window floor.
pub fn window_reading(v: f32) -> Option<f32> {
    (v.is_finite() && v > WINDOW_FLOOR_LUFS).then_some(v)
}

/// An integrated value, or `None` while no block has passed the gate.
pub fn integrated_reading(v: f32) -> Option<f32> {
    (v.is_finite() && v > GATED_FLOOR_LUFS).then_some(v)
}

impl Loudness {
    const EMPTY: Loudness = Loudness {
        momentary_lufs: f32::NEG_INFINITY,
        short_term_lufs: f32::NEG_INFINITY,
        integrated_lufs: f32::NEG_INFINITY,
        range_lu: 0.0,
        true_peak_dbtp: f32::NEG_INFINITY,
    };
}

/// One record of the tap: one `astats` frame or one `ebur128` frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapFrame {
    /// The `frame` counter of the filter. A gap means datagrams were lost.
    pub frame: u64,
    /// Seconds from the start of the stream, as in `pts_time`.
    pub pts_time: f64,
    channel_count: u8,
    channels: [ChannelLevel; MAX_CHANNELS],
    /// Present when the record has loudness keys.
    pub loudness: Option<Loudness>,
    /// Set by `TapParser::for_source`.
    pub source: Option<LoudnessSource>,
}

impl TapFrame {
    fn new(frame: u64, pts_time: f64, source: Option<LoudnessSource>) -> Self {
        TapFrame {
            frame,
            pts_time,
            channel_count: 0,
            channels: [ChannelLevel::SILENT; MAX_CHANNELS],
            loudness: None,
            source,
        }
    }

    /// Builds a frame from levels, for tests and for callers that do not parse text. Levels past
    /// `MAX_CHANNELS` are dropped.
    pub fn from_levels(frame: u64, pts_time: f64, levels: &[ChannelLevel]) -> Self {
        let mut f = TapFrame::new(frame, pts_time, None);
        let n = levels.len().min(MAX_CHANNELS);
        f.channels[..n].copy_from_slice(&levels[..n]);
        f.channel_count = n as u8;
        f
    }

    /// Channel levels in channel order, from channel 1.
    pub fn channels(&self) -> &[ChannelLevel] {
        &self.channels[..self.channel_count as usize]
    }
}

/// What the parser did with the text so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseStats {
    pub frames: u64,
    /// Damaged lines and keys that the parser does not know.
    pub skipped: u64,
    /// Frames missing between two records, from gaps in the `frame` counter.
    pub frames_lost: u64,
}

#[derive(Debug)]
pub struct TapParser {
    line: Vec<u8>,
    /// True while the rest of an oversize line is thrown away.
    discarding: bool,
    current: Option<TapFrame>,
    last_frame: Option<u64>,
    source: Option<LoudnessSource>,
    stats: ParseStats,
}

impl Default for TapParser {
    fn default() -> Self {
        Self::new()
    }
}

impl TapParser {
    pub fn new() -> Self {
        TapParser {
            line: Vec::with_capacity(256),
            discarding: false,
            current: None,
            last_frame: None,
            source: None,
            stats: ParseStats::default(),
        }
    }

    /// A parser whose frames carry `source`.
    pub fn for_source(source: LoudnessSource) -> Self {
        TapParser {
            source: Some(source),
            ..Self::new()
        }
    }

    pub fn stats(&self) -> ParseStats {
        self.stats
    }

    /// Feeds bytes. `sink` runs for each frame that its end mark or a later header has completed,
    /// so without a mark the newest frame waits for the next header or for `finish`.
    pub fn feed(&mut self, bytes: &[u8], mut sink: impl FnMut(&TapFrame)) {
        for &b in bytes {
            if b != b'\n' {
                if self.discarding {
                    continue;
                }
                if self.line.len() >= MAX_LINE {
                    self.discarding = true;
                    self.line.clear();
                    self.stats.skipped += 1;
                    continue;
                }
                self.line.push(b);
                continue;
            }
            if self.discarding {
                self.discarding = false;
                continue;
            }
            // Take the buffer out so `handle_line` can borrow `self`.
            let line = std::mem::take(&mut self.line);
            self.handle_line(&line, &mut sink);
            self.line = line;
            self.line.clear();
        }
    }

    /// Ends the stream: handles an unterminated last line and emits the pending frame.
    pub fn finish(&mut self, mut sink: impl FnMut(&TapFrame)) {
        if !self.discarding && !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.handle_line(&line, &mut sink);
            self.line = line;
        }
        self.line.clear();
        self.discarding = false;
        if let Some(f) = self.current.take() {
            self.emit(f, &mut sink);
        }
    }

    fn emit(&mut self, frame: TapFrame, sink: &mut impl FnMut(&TapFrame)) {
        self.stats.frames += 1;
        sink(&frame);
    }

    fn handle_line(&mut self, raw: &[u8], sink: &mut impl FnMut(&TapFrame)) {
        let Ok(line) = std::str::from_utf8(raw) else {
            self.stats.skipped += 1;
            return;
        };
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            return;
        }
        if line.starts_with("frame:") {
            match parse_header(line) {
                Some((frame, pts_time)) => {
                    if let Some(prev) = self.current.take() {
                        self.emit(prev, sink);
                    }
                    if let Some(last) = self.last_frame
                        && frame > last + 1
                    {
                        self.stats.frames_lost += frame - last - 1;
                    }
                    self.last_frame = Some(frame);
                    self.current = Some(TapFrame::new(frame, pts_time, self.source));
                }
                None => {
                    // A damaged header makes the keys after it unusable.
                    if let Some(prev) = self.current.take() {
                        self.emit(prev, sink);
                    }
                    self.stats.skipped += 1;
                }
            }
            return;
        }
        match line.split_once('=') {
            Some((END_KEY, _)) => {
                if let Some(done) = self.current.take() {
                    self.emit(done, sink);
                }
                return;
            }
            Some((FILL_KEY, _)) => return,
            _ => {}
        }
        let Some(frame) = self.current.as_mut() else {
            self.stats.skipped += 1;
            return;
        };
        match apply_key(frame, line) {
            KeyResult::Used | KeyResult::Ignored => {}
            KeyResult::Unknown => self.stats.skipped += 1,
        }
    }
}

/// `frame:12   pts:57600   pts_time:1.2`
fn parse_header(line: &str) -> Option<(u64, f64)> {
    let mut frame = None;
    let mut pts_time = None;
    for tok in line.split_whitespace() {
        let (k, v) = tok.split_once(':')?;
        match k {
            "frame" => frame = v.parse::<u64>().ok(),
            "pts_time" => pts_time = v.parse::<f64>().ok().filter(|t| t.is_finite()),
            _ => {}
        }
    }
    Some((frame?, pts_time?))
}

enum KeyResult {
    Used,
    /// A key of a known family that the meters do not use.
    Ignored,
    Unknown,
}

/// Parses a level. `-inf` is silence. `nan` and text that is not a number are damage.
fn parse_level(v: &str) -> Option<f32> {
    v.parse::<f32>().ok().filter(|x| !x.is_nan())
}

fn apply_key(frame: &mut TapFrame, line: &str) -> KeyResult {
    let Some((key, value)) = line.split_once('=') else {
        return KeyResult::Unknown;
    };
    if let Some(rest) = key.strip_prefix("lavfi.astats.") {
        return apply_astats(frame, rest, value);
    }
    if let Some(rest) = key.strip_prefix("lavfi.r128.") {
        return apply_r128(frame, rest, value);
    }
    KeyResult::Unknown
}

fn apply_astats(frame: &mut TapFrame, rest: &str, value: &str) -> KeyResult {
    let Some((ch, what)) = rest.split_once('.') else {
        return KeyResult::Unknown;
    };
    // `Overall` and other non-numeric scopes are not channels.
    let Ok(ch) = ch.parse::<usize>() else {
        return KeyResult::Unknown;
    };
    if ch == 0 || ch > MAX_CHANNELS {
        return KeyResult::Unknown;
    }
    let Some(v) = parse_level(value) else {
        return KeyResult::Unknown;
    };
    let level = &mut frame.channels[ch - 1];
    match what {
        "Peak_level" => level.peak_db = v,
        "RMS_level" => level.rms_db = v,
        "Flat_factor" => level.flat_factor = v,
        "Peak_count" => level.peak_count = v,
        _ => return KeyResult::Unknown,
    }
    frame.channel_count = frame.channel_count.max(ch as u8);
    KeyResult::Used
}

fn apply_r128(frame: &mut TapFrame, rest: &str, value: &str) -> KeyResult {
    // Per-channel true peaks and the LRA bounds are not shown.
    if rest.starts_with("true_peaks_ch") || rest == "LRA.low" || rest == "LRA.high" {
        return KeyResult::Ignored;
    }
    let Some(v) = parse_level(value) else {
        return KeyResult::Unknown;
    };
    let known = matches!(rest, "M" | "S" | "I" | "LRA" | "true_peak");
    if !known {
        return KeyResult::Unknown;
    }
    let l = frame.loudness.get_or_insert(Loudness::EMPTY);
    match rest {
        "M" => l.momentary_lufs = v,
        "S" => l.short_term_lufs = v,
        "I" => l.integrated_lufs = v,
        "LRA" => l.range_lu = v,
        // Linear in the text, dBTP in the model.
        _ => {
            l.true_peak_dbtp = if v > 0.0 {
                20.0 * v.log10()
            } else {
                f32::NEG_INFINITY
            }
        }
    }
    KeyResult::Used
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTATS: &str = include_str!("../tests/fixtures/tap_astats_16ch.txt");
    const R128: &str = include_str!("../tests/fixtures/tap_r128_16ch.txt");

    fn parse_all(p: &mut TapParser, text: impl AsRef<[u8]>) -> Vec<TapFrame> {
        let mut out = vec![];
        p.feed(text.as_ref(), |f| out.push(*f));
        p.finish(|f| out.push(*f));
        out
    }

    #[test]
    fn tap_parse_16ch_frame() {
        let frames = parse_all(&mut TapParser::new(), ASTATS);
        assert_eq!(frames.len(), 6);
        let f = &frames[0];
        assert_eq!(f.frame, 0);
        assert_eq!(f.pts_time, 0.0);
        assert_eq!(f.channels().len(), 16);
        // The spike signal: channel n peaks at -(n+2) dBFS, channel 2 clips.
        for (i, c) in f.channels().iter().enumerate() {
            let n = i + 1;
            if n == 2 || n == 7 {
                continue;
            }
            assert!(
                (c.peak_db + (n as f32 + 2.0)).abs() < 0.01,
                "ch{n} {}",
                c.peak_db
            );
            assert!(
                (c.rms_db + (n as f32 + 5.0)).abs() < 0.01,
                "ch{n} rms {}",
                c.rms_db
            );
        }
        assert_eq!(f.channels()[1].peak_db, 0.0);
        assert!(f.channels()[1].flat_factor > 20.0);
        assert_eq!(f.channels()[1].peak_count, 556.0);
        assert!(frames[1].pts_time > 0.0 && frames[1].pts_time < 0.03);
        assert_eq!(frames[5].frame, 5);
    }

    #[test]
    fn tap_parse_minus_inf() {
        let frames = parse_all(&mut TapParser::new(), ASTATS);
        let c = frames[0].channels()[6];
        assert_eq!(c.peak_db, f32::NEG_INFINITY);
        assert_eq!(c.rms_db, f32::NEG_INFINITY);
        let mut p = TapParser::new();
        let f = parse_all(
            &mut p,
            "frame:3 pts:0 pts_time:0.5\nlavfi.astats.1.Peak_level=-inf\n",
        );
        assert_eq!(f[0].channels()[0].peak_db, f32::NEG_INFINITY);
        assert_eq!(p.stats().skipped, 0);
    }

    #[test]
    fn tap_parse_split_reads() {
        let whole = parse_all(&mut TapParser::new(), ASTATS);
        let mut p = TapParser::new();
        let mut split = vec![];
        for b in ASTATS.as_bytes() {
            p.feed(std::slice::from_ref(b), |f| split.push(*f));
        }
        p.finish(|f| split.push(*f));
        assert_eq!(whole, split);

        let whole = parse_all(&mut TapParser::new(), R128);
        let mut p = TapParser::new();
        let mut split = vec![];
        for chunk in R128.as_bytes().chunks(7) {
            p.feed(chunk, |f| split.push(*f));
        }
        p.finish(|f| split.push(*f));
        assert_eq!(whole, split);
    }

    #[test]
    fn tap_parse_r128_keys() {
        let mut p = TapParser::for_source(LoudnessSource::Track(2));
        let frames = parse_all(&mut p, R128);
        assert_eq!(frames.len(), 8);
        assert!(
            frames
                .iter()
                .all(|f| f.source == Some(LoudnessSource::Track(2)))
        );
        let first = frames[0].loudness.unwrap();
        assert_eq!(first.integrated_lufs, -70.0);
        assert!((first.momentary_lufs + 120.691).abs() < 1e-3);
        let last = frames[7].loudness.unwrap();
        assert!((last.momentary_lufs - 2.103).abs() < 1e-3);
        assert!((last.integrated_lufs - 2.1).abs() < 1e-3);
        assert!((last.short_term_lufs + 120.691).abs() < 1e-3);
        // true_peak=1.005 linear is +0.04 dBTP.
        assert!(
            (last.true_peak_dbtp - 0.0432).abs() < 0.001,
            "{}",
            last.true_peak_dbtp
        );
        // True peaks per channel and LRA bounds are known keys, so they are not counted.
        assert_eq!(p.stats().skipped, 0);

        let pair = parse_all(&mut TapParser::for_source(LoudnessSource::Pair), R128);
        assert_eq!(pair[0].source, Some(LoudnessSource::Pair));
        assert_eq!(parse_all(&mut TapParser::new(), R128)[0].source, None);
        // The astats frames have no loudness.
        assert!(
            parse_all(&mut TapParser::new(), ASTATS)
                .iter()
                .all(|f| f.loudness.is_none())
        );
    }

    #[test]
    fn tap_parse_skips_unknown_keys() {
        let text = b"frame:0 pts:0 pts_time:0\n\
                    lavfi.astats.1.Peak_level=-6.0\n\
                    lavfi.astats.1.Dynamic_range=3.0\n\
                    lavfi.astats.Overall.Peak_level=-6.0\n\
                    lavfi.astats.33.Peak_level=-1.0\n\
                    lavfi.astats.0.Peak_level=-1.0\n\
                    lavfi.astats.2.Peak_level=abc\n\
                    lavfi.astats.2.RMS_level=nan\n\
                    no equals sign\n\
                    other.key=1\n\
                    \xff\xfe=\n\
                    lavfi.astats.2.Peak_level=-9.0\n\
                    frame:1 pts:1024\n\
                    lavfi.astats.1.Peak_level=-99\n\
                    frame:2 pts:0 pts_time:0.042\n\
                    lavfi.astats.1.Peak_level=-3.0\n";
        let mut p = TapParser::new();
        let frames = parse_all(&mut p, text);
        // The damaged header ends frame 0 and drops the key line that follows it.
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].channels().len(), 2);
        assert_eq!(frames[0].channels()[0].peak_db, -6.0);
        assert_eq!(frames[0].channels()[1].peak_db, -9.0);
        assert_eq!(frames[1].frame, 2);
        assert_eq!(frames[1].channels()[0].peak_db, -3.0);
        // Dynamic_range, Overall, ch33, ch0, abc, nan, no-equals, other, bad utf8, bad header, orphan key.
        assert_eq!(p.stats().skipped, 11);
        // Frame 1 never completed, so frames 0 to 2 show one lost frame.
        assert_eq!(p.stats().frames_lost, 1);
    }

    #[test]
    fn tap_parse_orphan_and_long_lines() {
        let mut p = TapParser::new();
        let mut long = vec![b'x'; MAX_LINE * 3];
        long.extend_from_slice(b"\nframe:0 pts:0 pts_time:0\nlavfi.astats.1.Peak_level=-1\n");
        let mut out = vec![];
        p.feed(b"lavfi.astats.1.Peak_level=-5\n", |f| out.push(*f));
        p.feed(&long, |f| out.push(*f));
        p.finish(|f| out.push(*f));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].channels()[0].peak_db, -1.0);
        assert_eq!(p.stats().skipped, 2);
    }

    #[test]
    fn line_with_no_end_does_not_grow_the_buffer() {
        let mut p = TapParser::new();
        for _ in 0..256 {
            p.feed(&[b'x'; MAX_LINE], |_| {});
        }
        assert!(p.line.capacity() <= 2 * MAX_LINE, "{}", p.line.capacity());
        // An oversize line is dropped as a whole, even when its start is a good key.
        let mut p = TapParser::new();
        p.feed(
            b"frame:0 pts:0 pts_time:0\nlavfi.astats.1.Peak_level=-1",
            |_| {},
        );
        p.feed(&[b'0'; MAX_LINE], |_| {});
        let mut out = vec![];
        p.feed(b"\nlavfi.astats.2.Peak_level=-2\n", |f| out.push(*f));
        p.finish(|f| out.push(*f));
        assert_eq!(out[0].channels()[0].peak_db, f32::NEG_INFINITY);
        assert_eq!(out[0].channels()[1].peak_db, -2.0);
    }

    #[test]
    fn tap_parse_counts_lost_frames_and_handles_crlf() {
        let text = "frame:4 pts:0 pts_time:0.1\r\nlavfi.astats.1.Peak_level=-1\r\n\
                    frame:7 pts:0 pts_time:0.2\r\nlavfi.astats.1.Peak_level=-2\r\n";
        let mut p = TapParser::new();
        let frames = parse_all(&mut p, text);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].channels()[0].peak_db, -1.0);
        assert_eq!(p.stats().frames_lost, 2);
        assert_eq!(p.stats().frames, 2);
    }

    #[test]
    fn channel_32_is_read_and_channel_33_is_not() {
        let mut p = TapParser::new();
        let text = "frame:0 pts:0 pts_time:0\nlavfi.astats.32.Peak_level=-4\n\
                    lavfi.astats.33.Peak_level=-5\n";
        let frames = parse_all(&mut p, text);
        assert_eq!(frames[0].channels().len(), 32);
        assert_eq!(frames[0].channels()[31].peak_db, -4.0);
        assert_eq!(p.stats().skipped, 1);
    }

    #[test]
    fn the_end_mark_completes_a_record_at_once() {
        let mut p = TapParser::new();
        let mut out = vec![];
        p.feed(
            b"frame:0 pts:0 pts_time:0.5\nlavfi.astats.1.Peak_level=-1\nanyplay.end=1\nanyplay.fill=00",
            |f| out.push(*f),
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].channels()[0].peak_db, -1.0);
        p.feed(b"00\nframe:1 pts:9 pts_time:0.6\n", |f| out.push(*f));
        p.finish(|f| out.push(*f));
        assert_eq!(out.len(), 2);
        assert_eq!(p.stats().skipped, 0);
    }

    #[test]
    fn finish_handles_unterminated_last_line() {
        let mut p = TapParser::new();
        let frames = parse_all(
            &mut p,
            "frame:0 pts:0 pts_time:0\nlavfi.astats.1.Peak_level=-4",
        );
        assert_eq!(frames[0].channels()[0].peak_db, -4.0);
    }

    #[test]
    fn floors_are_not_readings() {
        // Momentary needs 400 ms and short-term 3 s: until then ebur128 prints the floor.
        assert_eq!(window_reading(-120.691), None);
        assert_eq!(window_reading(f32::NEG_INFINITY), None);
        assert_eq!(window_reading(f32::NAN), None);
        assert_eq!(window_reading(-70.0), Some(-70.0));
        assert_eq!(window_reading(-23.4), Some(-23.4));
        // Integrated counts gated blocks only, and prints -70 with none.
        assert_eq!(integrated_reading(-70.0), None);
        assert_eq!(integrated_reading(f32::NEG_INFINITY), None);
        assert_eq!(integrated_reading(-69.9), Some(-69.9));
        assert_eq!(integrated_reading(-120.691), None);
    }
}
