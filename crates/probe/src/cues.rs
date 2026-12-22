//! Cue text of one text caption track, for the CAPTIONS tab. ffprobe dumps the packets of the
//! track (the pinned FFmpeg has no subtitle encoder to convert with), so embedded tracks and
//! sidecar files read one way and have the times the player's demuxer gives them.

use std::ffi::OsString;
use std::path::Path;

use anyplay_jobs::{CancelToken, JobSpec, run_job};

use crate::captions::CaptionFormat;
use crate::cea608::Decoder608;
use crate::run::ProbeError;

/// One timed caption. Times are seconds in the file that was read, from its own zero.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    /// Lines are split with `\n`. No markup.
    pub text: String,
}

/// Bitmap tracks are images, embedded 608/708 sits in the video frames: neither has cue packets.
pub fn has_cue_text(format: CaptionFormat) -> bool {
    matches!(
        format,
        CaptionFormat::Srt
            | CaptionFormat::WebVtt
            | CaptionFormat::MovText
            | CaptionFormat::Ass
            | CaptionFormat::Scc
    )
}

#[derive(Debug, Default)]
struct Packet {
    pts: Option<f64>,
    duration: Option<f64>,
    data: Vec<u8>,
}

/// The `data=` hex dump of ffprobe: an offset, ": ", up to 8 groups of 4 digits in 40 columns,
/// then the bytes as text. Only fixed columns are safe, since the text can hold anything.
fn hex_line(line: &str, out: &mut Vec<u8>) -> bool {
    let b = line.as_bytes();
    let Some(colon) = b.iter().position(|c| *c == b':') else {
        return false;
    };
    if colon < 8 || !b[..colon].iter().all(u8::is_ascii_hexdigit) {
        return false;
    }
    let from = colon + 2;
    let mut high = None;
    for &c in b.iter().skip(from).take(40) {
        let Some(v) = (c as char).to_digit(16) else {
            continue;
        };
        match high.take() {
            Some(h) => out.push((h * 16 + v) as u8),
            None => high = Some(v),
        }
    }
    true
}

/// Turns the packet dump, line by line, into cues.
pub struct CueReader {
    format: CaptionFormat,
    packet: Option<Packet>,
    cea608: Decoder608,
    cues: Vec<Cue>,
}

impl CueReader {
    pub fn new(format: CaptionFormat) -> Self {
        Self {
            format,
            packet: None,
            cea608: Decoder608::default(),
            cues: Vec::new(),
        }
    }

    pub fn push_line(&mut self, line: &str) {
        if line == "[PACKET]" {
            self.packet = Some(Packet::default());
            return;
        }
        if line == "[/PACKET]" {
            if let Some(p) = self.packet.take() {
                self.packet_done(p);
            }
            return;
        }
        let Some(p) = self.packet.as_mut() else {
            return;
        };
        if let Some(v) = line.strip_prefix("pts_time=") {
            p.pts = v.parse().ok().filter(|t: &f64| t.is_finite());
        } else if let Some(v) = line.strip_prefix("duration_time=") {
            p.duration = v.parse().ok().filter(|t: &f64| t.is_finite() && *t >= 0.0);
        } else {
            hex_line(line, &mut p.data);
        }
    }

    fn packet_done(&mut self, p: Packet) {
        let Some(start) = p.pts else {
            return;
        };
        let end = p.duration.filter(|d| *d > 0.0).map(|d| start + d);
        if self.format == CaptionFormat::Scc {
            self.cea608.push(start, end, &p.data, &mut self.cues);
            return;
        }
        let text = match self.format {
            CaptionFormat::Ass => ass_text(&String::from_utf8_lossy(&p.data)),
            CaptionFormat::MovText => mov_text(&p.data),
            _ => plain_text(
                &String::from_utf8_lossy(&p.data),
                self.format == CaptionFormat::WebVtt,
            ),
        };
        let text = tidy(&text);
        if !text.is_empty() {
            self.cues.push(Cue {
                start,
                end: end.unwrap_or(f64::INFINITY),
                text,
            });
        }
    }

    /// The cues in time order.
    pub fn finish(mut self) -> Vec<Cue> {
        self.cea608.finish(&mut self.cues);
        self.cues.sort_by(|a, b| a.start.total_cmp(&b.start));
        // A packet with no duration lasts until the next cue.
        for i in 0..self.cues.len() {
            if self.cues[i].end.is_infinite()
                && let Some(next) = self.cues[i + 1..]
                    .iter()
                    .find(|c| c.start > self.cues[i].start)
                    .map(|c| c.start)
            {
                self.cues[i].end = next;
            }
        }
        self.cues
    }
}

/// Lines trimmed, blank lines dropped.
fn tidy(text: &str) -> String {
    text.split('\n')
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\0'))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// SRT and WebVTT: `<i>`, `<c.yellow>`, `<00:00:01.000>` and `{\an8}` go. A `<` that starts no
/// tag stays.
fn plain_text(raw: &str, vtt: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let close = match c {
            '<' if rest[1..].starts_with(|n: char| n.is_ascii_alphanumeric() || n == '/') => {
                Some('>')
            }
            '{' if rest[1..].starts_with('\\') => Some('}'),
            _ => None,
        };
        if let Some(end) = close.and_then(|e| rest.find(e)) {
            rest = &rest[end + 1..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if vtt {
        out = out
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&nbsp;", " ")
            .replace("&lrm;", "")
            .replace("&rlm;", "")
            .replace("&amp;", "&");
    }
    out.replace('\r', "")
}

/// An ASS event as demuxed: `ReadOrder,Layer,Style,Name,MarginL,MarginR,MarginV,Effect,Text`.
fn ass_text(raw: &str) -> String {
    let Some(text) = raw.splitn(9, ',').nth(8) else {
        return String::new();
    };
    let mut out = String::with_capacity(text.len());
    // `\p1` and above draws shapes: what follows is coordinates, not words.
    let mut drawing = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut tags = String::new();
                for t in chars.by_ref() {
                    if t == '}' {
                        break;
                    }
                    tags.push(t);
                }
                for tag in tags.split('\\') {
                    if let Some(n) = tag.strip_prefix('p')
                        && let Ok(n) = n.trim().parse::<u32>()
                    {
                        drawing = n > 0;
                    }
                }
            }
            '\\' if matches!(chars.peek(), Some('N' | 'n' | 'h')) => {
                let next = chars.next();
                if !drawing {
                    out.push(if next == Some('h') { ' ' } else { '\n' });
                }
            }
            _ if !drawing => out.push(c),
            _ => {}
        }
    }
    out
}

/// A 3GPP timed text sample: a big-endian length, the text, then style boxes.
fn mov_text(data: &[u8]) -> String {
    let [a, b, rest @ ..] = data else {
        return String::new();
    };
    let len = usize::from(u16::from_be_bytes([*a, *b])).min(rest.len());
    let text = &rest[..len];
    match text {
        [0xfe, 0xff, utf16 @ ..] => String::from_utf16_lossy(
            &utf16
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect::<Vec<_>>(),
        ),
        _ => String::from_utf8_lossy(text).into_owned(),
    }
    .replace('\r', "")
}

/// The ffprobe arguments. `stream` is a stream specifier: an index, or `s:0` for a sidecar.
pub fn cue_args(file: &Path, stream: Option<u32>) -> Vec<OsString> {
    let stream = stream.map_or_else(|| "s:0".to_owned(), |i| i.to_string());
    let mut args: Vec<OsString> = ["-v", "error", "-select_streams"].map(Into::into).into();
    args.push(stream.into());
    args.extend(
        [
            "-show_entries",
            "packet=pts_time,duration_time,data",
            "-show_data",
            "-of",
            "default",
        ]
        .map(OsString::from),
    );
    args.push("-i".into());
    args.push(file.into());
    args
}

/// Reads the cues of one track. It demuxes the whole file, so the caller runs it off the UI
/// thread and cancels it on close.
pub fn read_cues(
    ffprobe: &Path,
    file: &Path,
    stream: Option<u32>,
    format: CaptionFormat,
    cancel: &CancelToken,
) -> Result<Vec<Cue>, ProbeError> {
    if !file.is_file() {
        return Err(ProbeError::FileNotFound(file.to_path_buf()));
    }
    let spec = JobSpec::new(ffprobe, cue_args(file, stream));
    let mut reader = CueReader::new(format);
    let result = run_job(&spec, cancel, |line| reader.push_line(line))
        .map_err(|e| ProbeError::Spawn(e.to_string()))?;
    if result.cancelled {
        return Err(ProbeError::Cancelled);
    }
    if !result.status.success() {
        return Err(ProbeError::Failed {
            code: result.status.code(),
            stderr: result.last_stderr,
        });
    }
    Ok(reader.finish())
}
