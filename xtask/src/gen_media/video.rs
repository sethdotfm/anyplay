//! Picture side of the generator: frame-number burn-in, ffprobe measurements and the checks
//! that compare them with what the set file intended.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

/// 16 cells of luma, most significant bit first. Black is 0 and white is 1.
pub const BITS_X: u32 = 0;
pub const BITS_Y: u32 = 0;
pub const BITS_CELL: u32 = 16;
pub const BITS_COUNT: u32 = 16;
/// Five decimal seven-segment digits under the bit row.
pub const DIGITS_X: u32 = 0;
pub const DIGITS_Y: u32 = 16;
pub const DIGIT_W: u32 = 24;
pub const DIGIT_H: u32 = 40;
pub const DIGIT_COUNT: u32 = 5;
pub const LUMA_BLACK: u32 = 16;
pub const LUMA_WHITE: u32 = 235;
pub const MIN_BURN_WIDTH: u32 = BITS_CELL * BITS_COUNT;
pub const MIN_BURN_HEIGHT: u32 = DIGITS_Y + DIGIT_H;

/// Segment boxes a to g as inclusive (x0, x1, y0, y1) inside one digit cell.
pub const SEGMENTS: [(u32, u32, u32, u32); 7] = [
    (4, 19, 2, 5),
    (18, 21, 4, 19),
    (18, 21, 20, 35),
    (4, 19, 34, 37),
    (2, 5, 20, 35),
    (2, 5, 4, 19),
    (4, 19, 18, 21),
];
/// For each segment, bit d is set when digit d lights it.
pub const SEGMENT_MASKS: [u32; 7] = [1005, 927, 1019, 877, 325, 881, 892];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BurnIn {
    pub first_frame_number: u32,
    pub bits_x: u32,
    pub bits_y: u32,
    pub bits_cell: u32,
    pub bits_count: u32,
    pub msb_first: bool,
    pub luma_black: u32,
    pub luma_white: u32,
    pub digits_x: u32,
    pub digits_y: u32,
    pub digit_w: u32,
    pub digit_h: u32,
    pub digit_count: u32,
}

pub fn burn_in_layout() -> BurnIn {
    BurnIn {
        first_frame_number: 0,
        bits_x: BITS_X,
        bits_y: BITS_Y,
        bits_cell: BITS_CELL,
        bits_count: BITS_COUNT,
        msb_first: true,
        luma_black: LUMA_BLACK,
        luma_white: LUMA_WHITE,
        digits_x: DIGITS_X,
        digits_y: DIGITS_Y,
        digit_w: DIGIT_W,
        digit_h: DIGIT_H,
        digit_count: DIGIT_COUNT,
    }
}

fn gray_to_luma(on: &str) -> String {
    format!("{LUMA_BLACK}+{}*{on}", LUMA_WHITE - LUMA_BLACK)
}

/// geq luma expression for the bit row. `N` is the frame number from 0.
pub fn bits_expr() -> String {
    gray_to_luma(&format!(
        "mod(floor(N/pow(2,{}-floor(X/{BITS_CELL}))),2)",
        BITS_COUNT - 1
    ))
}

/// geq luma expression for the digit row.
pub fn digits_expr() -> String {
    let digit = format!(
        "mod(floor(N/pow(10,{}-floor(X/{DIGIT_W}))),10)",
        DIGIT_COUNT - 1
    );
    let terms: Vec<String> = SEGMENTS
        .iter()
        .zip(SEGMENT_MASKS)
        .map(|((x0, x1, y0, y1), mask)| {
            format!(
                "mod(floor({mask}/pow(2,{digit})),2)*between(mod(X,{DIGIT_W}),{x0},{x1})*between(Y,{y0},{y1})"
            )
        })
        .collect();
    gray_to_luma(&format!("min(1,{})", terms.join("+")))
}

/// Filter chains that burn the frame number onto `[base]` and end at `[vout]`.
pub fn burn_graph(base: &str, rate: &str, duration_s: f64) -> Vec<String> {
    let strip = |w: u32, h: u32, expr: String, label: &str| {
        format!(
            "color=c=black:s={w}x{h}:r={rate}:d={duration_s},format=yuv420p,\
             geq=lum='{expr}':cb=128:cr=128[{label}]"
        )
    };
    vec![
        strip(BITS_COUNT * BITS_CELL, BITS_CELL, bits_expr(), "burnbits"),
        strip(DIGIT_COUNT * DIGIT_W, DIGIT_H, digits_expr(), "burndigits"),
        format!("[{base}][burnbits]overlay={BITS_X}:{BITS_Y}[burn1]"),
        format!("[burn1][burndigits]overlay={DIGITS_X}:{DIGITS_Y}[vout]"),
    ]
}

/// Frame number read from a decoded luma plane, using the bit row.
#[cfg(test)]
pub fn read_bits(luma: &[u8], width: usize) -> u32 {
    let mut n = 0;
    for c in 0..BITS_COUNT {
        let x = (BITS_X + c * BITS_CELL + BITS_CELL / 2) as usize;
        let y = (BITS_Y + BITS_CELL / 2) as usize;
        n = n << 1 | u32::from(luma[y * width + x] > 127);
    }
    n
}

/// Frame number read from a decoded luma plane, using the seven-segment digits.
#[cfg(test)]
pub fn read_digits(luma: &[u8], width: usize) -> Option<u32> {
    let mut n = 0;
    for k in 0..DIGIT_COUNT {
        let lit = |seg: usize| {
            let (x0, x1, y0, y1) = SEGMENTS[seg];
            let x = (DIGITS_X + k * DIGIT_W + (x0 + x1) / 2) as usize;
            let y = (DIGITS_Y + (y0 + y1) / 2) as usize;
            luma[y * width + x] > 127
        };
        let d = (0..10u32).find(|d| (0..7).all(|s| lit(s) == (SEGMENT_MASKS[s] >> d & 1 == 1)))?;
        n = n * 10 + d;
    }
    Some(n)
}

/// What the set file says the picture file must show. `"none"` in a colour field means untagged.
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct VideoExpect {
    /// ffprobe `codec_name`. Skipped when absent so older entries keep their manifest spec.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// ffprobe `profile`, such as "DNXHR HQ".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    pub frame_count: Option<u64>,
    pub frame_rate: Option<String>,
    pub keyframe_interval: Option<u64>,
    pub vfr: Option<bool>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub timecode: Option<String>,
    pub reel_name: Option<String>,
    pub max_cll: Option<u64>,
    pub max_fall: Option<u64>,
    pub mastering_display: Option<bool>,
    /// Fewer frames can be read than the container declares.
    pub truncated: Option<bool>,
    pub pix_fmt: Option<String>,
    /// The stream is stored as fields. The field order name varies with the FFmpeg version.
    pub interlaced: Option<bool>,
}

/// What ffprobe reports. `None` is absent, `unknown` or `N/A`.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoInfo {
    pub codec: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub pix_fmt: Option<String>,
    /// Frames that decoding yields.
    pub frame_count: Option<u64>,
    /// Frames that the container header declares.
    pub declared_frame_count: Option<u64>,
    pub frame_rate: Option<String>,
    pub r_frame_rate: Option<String>,
    /// Longest gap between presentation times is over 1.5 times the shortest.
    pub vfr: bool,
    /// Packet count between keyframes, when every gap is the same.
    pub keyframe_interval: Option<u64>,
    pub keyframe_count: u64,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub timecode: Option<String>,
    pub reel_name: Option<String>,
    #[serde(default)]
    pub field_order: Option<String>,
    /// Frame side data from the first frame, without unregistered SEI messages.
    pub side_data: Vec<Value>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) if s != "unknown" && s != "N/A" && !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn number(v: &Value, key: &str) -> Option<u64> {
    text(v, key)?.parse().ok()
}

fn ffprobe_json(
    ffprobe: &Path,
    args: &[&str],
    file: &Path,
    lenient: bool,
) -> Result<Value, String> {
    let out = Command::new(ffprobe)
        .args(["-v", "error"])
        .args(args)
        .args(["-of", "json"])
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            format!(
                "cannot run {} (set ANYPLAY_REF_FFPROBE): {e}",
                ffprobe.display()
            )
        })?;
    if !out.status.success() && !lenient {
        return Err(format!(
            "ffprobe failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("ffprobe printed no JSON for {}: {e}", file.display()))
}

/// Keyframe gap and VFR flag from the packet list, in decode order.
fn analyse_packets(packets: &[Value]) -> (Option<u64>, u64, bool) {
    let keys: Vec<usize> = packets
        .iter()
        .enumerate()
        .filter(|(_, p)| p["flags"].as_str().is_some_and(|f| f.contains('K')))
        .map(|(i, _)| i)
        .collect();
    let gaps: Vec<usize> = keys.windows(2).map(|w| w[1] - w[0]).collect();
    // The last group can be short, so it does not count against a fixed interval.
    let body = if gaps.len() > 1 {
        &gaps[..gaps.len() - 1]
    } else {
        &gaps[..]
    };
    let interval = body
        .first()
        .filter(|g| body.iter().all(|x| x == *g))
        .map(|g| *g as u64);
    let mut pts: Vec<f64> = packets
        .iter()
        .filter_map(|p| p["pts_time"].as_str()?.parse().ok())
        .collect();
    pts.sort_by(f64::total_cmp);
    let diffs: Vec<f64> = pts.windows(2).map(|w| w[1] - w[0]).collect();
    let min = diffs.iter().copied().fold(f64::MAX, f64::min);
    let max = diffs.iter().copied().fold(0.0, f64::max);
    (
        interval,
        keys.len() as u64,
        !diffs.is_empty() && max > 1.5 * min,
    )
}

/// `lenient` accepts ffprobe exit codes above 0, for files that are cut off on purpose.
pub fn measure_video(ffprobe: &Path, file: &Path, lenient: bool) -> Result<VideoInfo, String> {
    let streams = ffprobe_json(
        ffprobe,
        &[
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,profile,field_order,width,height,pix_fmt,r_frame_rate,avg_frame_rate,nb_frames,\
             nb_read_frames,color_range,color_space,color_transfer,color_primaries:\
             stream_tags=timecode,reel_name:format_tags=timecode,reel_name",
        ],
        file,
        lenient,
    )?;
    let s = streams["streams"]
        .get(0)
        .ok_or_else(|| format!("{}: no video stream", file.display()))?;
    let packets = ffprobe_json(
        ffprobe,
        &[
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts_time,flags",
        ],
        file,
        lenient,
    )?;
    let empty = Vec::new();
    let (keyframe_interval, keyframe_count, vfr) =
        analyse_packets(packets["packets"].as_array().unwrap_or(&empty));
    let frames = ffprobe_json(
        ffprobe,
        &[
            "-select_streams",
            "v:0",
            "-read_intervals",
            "%+#1",
            "-show_frames",
            "-show_entries",
            "frame=side_data_list",
        ],
        file,
        lenient,
    )?;
    let side_data: Vec<Value> = frames["frames"][0]["side_data_list"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|d| {
            !d["side_data_type"]
                .as_str()
                .is_some_and(|t| t.contains("Unregistered"))
        })
        .cloned()
        .collect();
    let tag = |k: &str| text(&s["tags"], k).or_else(|| text(&streams["format"]["tags"], k));
    Ok(VideoInfo {
        codec: text(s, "codec_name"),
        profile: text(s, "profile"),
        width: number(s, "width"),
        height: number(s, "height"),
        pix_fmt: text(s, "pix_fmt"),
        frame_count: number(s, "nb_read_frames"),
        declared_frame_count: number(s, "nb_frames"),
        frame_rate: text(s, "avg_frame_rate"),
        r_frame_rate: text(s, "r_frame_rate"),
        vfr,
        keyframe_interval,
        keyframe_count,
        color_range: text(s, "color_range"),
        color_space: text(s, "color_space"),
        color_transfer: text(s, "color_transfer"),
        color_primaries: text(s, "color_primaries"),
        timecode: tag("timecode"),
        reel_name: tag("reel_name"),
        field_order: text(s, "field_order"),
        side_data,
    })
}

fn side<'a>(info: &'a VideoInfo, kind: &str) -> Option<&'a Value> {
    info.side_data
        .iter()
        .find(|d| d["side_data_type"].as_str() == Some(kind))
}

/// Every mismatch between `want` and `got`, or an empty list.
pub fn compare(want: &VideoExpect, got: &VideoInfo) -> Vec<String> {
    let mut bad = Vec::new();
    let mut check = |what: &str, ok: bool, want: String, got: String| {
        if !ok {
            bad.push(format!("{what}: wanted {want}, got {got}"));
        }
    };
    let tag = |want: &Option<String>, got: &Option<String>, what: &str, bad: &mut Vec<String>| {
        if let Some(w) = want {
            let ok = match got {
                None => w == "none",
                Some(g) => g == w,
            };
            if !ok {
                bad.push(format!("{what}: wanted {w}, got {got:?}"));
            }
        }
    };
    for (what, want, got) in [
        ("codec", &want.codec, &got.codec),
        ("profile", &want.profile, &got.profile),
    ] {
        if let Some(w) = want {
            check(what, got.as_ref() == Some(w), w.clone(), format!("{got:?}"));
        }
    }
    if let Some(w) = want.frame_count {
        check(
            "frame_count",
            got.frame_count == Some(w),
            w.to_string(),
            format!("{:?}", got.frame_count),
        );
    }
    if let Some(w) = &want.frame_rate {
        check(
            "frame_rate",
            got.frame_rate.as_ref() == Some(w),
            w.clone(),
            format!("{:?}", got.frame_rate),
        );
    }
    if let Some(w) = want.keyframe_interval {
        check(
            "keyframe_interval",
            got.keyframe_interval == Some(w),
            w.to_string(),
            format!("{:?}", got.keyframe_interval),
        );
    }
    if let Some(w) = want.vfr {
        check("vfr", got.vfr == w, w.to_string(), got.vfr.to_string());
    }
    if let Some(w) = &want.timecode {
        check(
            "timecode",
            got.timecode.as_ref() == Some(w),
            w.clone(),
            format!("{:?}", got.timecode),
        );
    }
    if let Some(w) = &want.reel_name {
        check(
            "reel_name",
            got.reel_name.as_ref() == Some(w),
            w.clone(),
            format!("{:?}", got.reel_name),
        );
    }
    if let Some(w) = want.truncated {
        let cut =
            matches!((got.frame_count, got.declared_frame_count), (Some(r), Some(d)) if r < d);
        check(
            "truncated",
            cut == w,
            w.to_string(),
            format!("{:?} of {:?}", got.frame_count, got.declared_frame_count),
        );
    }
    if let Some(w) = &want.pix_fmt {
        check(
            "pix_fmt",
            got.pix_fmt.as_ref() == Some(w),
            w.clone(),
            format!("{:?}", got.pix_fmt),
        );
    }
    if let Some(w) = want.interlaced {
        let fields = got
            .field_order
            .as_deref()
            .is_some_and(|f| f != "progressive");
        check(
            "interlaced",
            fields == w,
            w.to_string(),
            format!("{:?}", got.field_order),
        );
    }
    if let Some(w) = want.mastering_display {
        let has = side(got, "Mastering display metadata").is_some();
        check(
            "mastering_display",
            has == w,
            w.to_string(),
            has.to_string(),
        );
    }
    let cll = side(got, "Content light level metadata");
    if let Some(w) = want.max_cll {
        let g = cll.and_then(|c| c["max_content"].as_u64());
        check("max_cll", g == Some(w), w.to_string(), format!("{g:?}"));
    }
    if let Some(w) = want.max_fall {
        let g = cll.and_then(|c| c["max_average"].as_u64());
        check("max_fall", g == Some(w), w.to_string(), format!("{g:?}"));
    }
    tag(&want.color_range, &got.color_range, "color_range", &mut bad);
    tag(&want.color_space, &got.color_space, "color_space", &mut bad);
    tag(
        &want.color_transfer,
        &got.color_transfer,
        "color_transfer",
        &mut bad,
    );
    tag(
        &want.color_primaries,
        &got.color_primaries,
        "color_primaries",
        &mut bad,
    );
    bad
}

/// Cuts an MP4 or MOV inside its media data. The index (moov) must come first so that the
/// header still reads.
pub fn truncate_in_media_data(path: &Path, fraction: f64) -> Result<u64, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let (mut at, mut moov_at, mut mdat) = (0u64, None, None);
    while at + 8 <= len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        f.read(&mut h).map_err(|e| e.to_string())?;
        let size32 = u32::from_be_bytes(h[0..4].try_into().unwrap());
        let (size, head) = match size32 {
            0 => (len - at, 8),
            1 => (u64::from_be_bytes(h[8..16].try_into().unwrap()), 16),
            n => (u64::from(n), 8),
        };
        if size < head || at + size > len {
            return Err(format!("{}: broken box at {at}", path.display()));
        }
        match &h[4..8] {
            b"moov" => moov_at = Some(at),
            b"mdat" => mdat = Some((at, head, size)),
            _ => {}
        }
        at += size;
    }
    let (m_at, head, size) = mdat.ok_or("no mdat box")?;
    if moov_at.is_none_or(|m| m > m_at) {
        return Err("moov must come before mdat (use -movflags +faststart)".into());
    }
    let cut = m_at + head + ((size - head) as f64 * fraction) as u64;
    f.set_len(cut).map_err(|e| e.to_string())?;
    Ok(cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn packets(spec: &[(&str, &str)]) -> Vec<Value> {
        spec.iter()
            .map(|(pts, flags)| json!({"pts_time": pts, "flags": flags}))
            .collect()
    }

    #[test]
    fn digits_use_known_masks() {
        // Digit 8 lights everything and digit 1 lights only b and c.
        assert!(SEGMENT_MASKS.iter().all(|m| m >> 8 & 1 == 1));
        let on =
            |d: u32| -> Vec<usize> { (0..7).filter(|s| SEGMENT_MASKS[*s] >> d & 1 == 1).collect() };
        assert_eq!(on(1), [1, 2]);
        assert_eq!(on(7), [0, 1, 2]);
        assert_eq!(on(0), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn segment_boxes_fit_the_cell_and_do_not_overlap_the_others_centers() {
        for (x0, x1, y0, y1) in SEGMENTS {
            assert!(x0 <= x1 && y0 <= y1 && x1 < DIGIT_W && y1 < DIGIT_H);
        }
        for (i, a) in SEGMENTS.iter().enumerate() {
            let (cx, cy) = ((a.0 + a.1) / 2, (a.2 + a.3) / 2);
            for (j, b) in SEGMENTS.iter().enumerate() {
                let inside = (b.0..=b.1).contains(&cx) && (b.2..=b.3).contains(&cy);
                assert_eq!(inside, i == j, "centre of {i} lies in {j}");
            }
        }
    }

    #[test]
    fn expressions_have_no_single_quotes_and_balanced_parens() {
        for e in [bits_expr(), digits_expr()] {
            assert!(!e.contains('\''));
            assert_eq!(e.matches('(').count(), e.matches(')').count());
        }
    }

    #[test]
    fn burn_graph_ends_at_vout_and_names_inputs() {
        let g = burn_graph("base", "25", 5.0);
        assert!(g.last().unwrap().ends_with("[vout]"));
        assert!(g.iter().any(|c| c.starts_with("[base][burnbits]")));
        assert!(g[0].contains("r=25") && g[0].contains("d=5"));
    }

    #[test]
    fn fixed_keyframe_interval_ignores_a_short_last_group() {
        let mut spec = Vec::new();
        for i in 0..70 {
            spec.push((if i % 30 == 0 { "K_" } else { "__" }, ""));
        }
        let p: Vec<Value> = spec
            .iter()
            .enumerate()
            .map(|(i, (f, _))| json!({"pts_time": format!("{}", i as f64 * 0.04), "flags": f}))
            .collect();
        let (interval, count, vfr) = analyse_packets(&p);
        assert_eq!((interval, count, vfr), (Some(30), 3, false));
    }

    #[test]
    fn irregular_keyframes_and_gaps_are_reported() {
        let p = packets(&[
            ("0.0", "K_"),
            ("0.04", "__"),
            ("0.08", "K_"),
            ("0.20", "__"),
            ("0.24", "__"),
            ("0.28", "K_"),
            ("0.32", "K_"),
        ]);
        let (interval, count, vfr) = analyse_packets(&p);
        assert_eq!(interval, None, "gaps are 2, 3 and 1");
        assert_eq!(count, 4);
        assert!(vfr);
    }

    #[test]
    fn compare_treats_none_as_untagged() {
        let want = VideoExpect {
            color_space: Some("none".into()),
            color_range: Some("tv".into()),
            ..Default::default()
        };
        let mut got = VideoInfo {
            color_range: Some("tv".into()),
            ..Default::default()
        };
        assert!(compare(&want, &got).is_empty());
        got.color_space = Some("bt709".into());
        let bad = compare(&want, &got);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("color_space"), "{bad:?}");
    }

    #[test]
    fn compare_checks_hdr_side_data_and_truncation() {
        let want = VideoExpect {
            max_cll: Some(1000),
            max_fall: Some(400),
            mastering_display: Some(true),
            truncated: Some(true),
            ..Default::default()
        };
        let mut got = VideoInfo {
            frame_count: Some(10),
            declared_frame_count: Some(50),
            side_data: vec![
                json!({"side_data_type": "Mastering display metadata"}),
                json!({"side_data_type": "Content light level metadata", "max_content": 1000, "max_average": 400}),
            ],
            ..Default::default()
        };
        assert!(compare(&want, &got).is_empty());
        got.side_data.pop();
        got.frame_count = Some(50);
        let bad = compare(&want, &got);
        assert_eq!(bad.len(), 3, "{bad:?}");
    }

    #[test]
    fn compare_checks_codec_and_profile() {
        let want = VideoExpect {
            codec: Some("dnxhd".into()),
            profile: Some("DNXHR HQ".into()),
            ..Default::default()
        };
        let mut got = VideoInfo {
            codec: Some("dnxhd".into()),
            profile: Some("DNXHR HQ".into()),
            ..Default::default()
        };
        assert!(compare(&want, &got).is_empty());
        got.codec = Some("rawvideo".into());
        got.profile = None;
        let bad = compare(&want, &got);
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(
            bad[0].contains("codec") && bad[1].contains("profile"),
            "{bad:?}"
        );
    }

    #[test]
    fn expect_without_codec_keeps_its_old_spec() {
        // A new field must not change the manifest spec of the other entries, or they all remake.
        let text = serde_json::to_string(&VideoExpect::default()).unwrap();
        assert!(
            !text.contains("codec") && !text.contains("profile"),
            "{text}"
        );
    }

    #[test]
    fn compare_checks_profile_pix_fmt_and_fields() {
        let want = VideoExpect {
            profile: Some("4444".into()),
            pix_fmt: Some("yuva444p12le".into()),
            interlaced: Some(true),
            ..Default::default()
        };
        let mut got = VideoInfo {
            profile: Some("4444".into()),
            pix_fmt: Some("yuva444p12le".into()),
            field_order: Some("tb".into()),
            ..Default::default()
        };
        assert!(compare(&want, &got).is_empty());
        got.field_order = Some("progressive".into());
        got.profile = Some("HQ".into());
        let bad = compare(&want, &got);
        assert_eq!(bad.len(), 2, "{bad:?}");
        got.field_order = None;
        let progressive = VideoExpect {
            interlaced: Some(false),
            ..Default::default()
        };
        assert!(compare(&progressive, &got).is_empty());
    }

    #[test]
    fn compare_reports_every_mismatch() {
        let want = VideoExpect {
            frame_count: Some(125),
            frame_rate: Some("25/1".into()),
            timecode: Some("01:00:00:00".into()),
            ..Default::default()
        };
        assert_eq!(compare(&want, &VideoInfo::default()).len(), 3);
    }

    /// The set file can ask for each field, so each one must reach a check.
    #[test]
    fn compare_checks_every_field_that_a_set_file_can_ask_for() {
        let text = |s: &str| Some(s.to_string());
        let want = VideoExpect {
            codec: text("hevc"),
            profile: text("Main 10"),
            frame_count: Some(10),
            frame_rate: text("25/1"),
            keyframe_interval: Some(30),
            vfr: Some(true),
            color_range: text("tv"),
            color_space: text("bt2020nc"),
            color_transfer: text("smpte2084"),
            color_primaries: text("bt2020"),
            timecode: text("01:00:00:00"),
            reel_name: text("A001"),
            max_cll: Some(1000),
            max_fall: Some(400),
            mastering_display: Some(true),
            truncated: Some(true),
            pix_fmt: text("yuv420p10le"),
            interlaced: Some(true),
        };
        let got = VideoInfo {
            codec: text("hevc"),
            profile: text("Main 10"),
            frame_count: Some(10),
            declared_frame_count: Some(50),
            frame_rate: text("25/1"),
            keyframe_interval: Some(30),
            vfr: true,
            color_range: text("tv"),
            color_space: text("bt2020nc"),
            color_transfer: text("smpte2084"),
            color_primaries: text("bt2020"),
            timecode: text("01:00:00:00"),
            reel_name: text("A001"),
            pix_fmt: text("yuv420p10le"),
            field_order: text("tb"),
            side_data: vec![
                json!({"side_data_type": "Mastering display metadata"}),
                json!({"side_data_type": "Content light level metadata", "max_content": 1000, "max_average": 400}),
            ],
            ..Default::default()
        };
        assert_eq!(compare(&want, &got), Vec::<String>::new());

        let bad = compare(&want, &VideoInfo::default());
        let mut named: Vec<&str> = bad.iter().filter_map(|b| b.split(':').next()).collect();
        named.sort_unstable();
        let fields = serde_json::to_value(&want).unwrap();
        let mut asked: Vec<&str> = fields.as_object().unwrap().keys().map(|k| &**k).collect();
        asked.sort_unstable();
        assert_eq!(named, asked);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("anyplay-video-{name}-{}", std::process::id()))
    }

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend(kind);
        v.extend(body);
        v
    }

    #[test]
    fn truncation_cuts_inside_mdat_and_needs_moov_first() {
        let p = scratch("trunc");
        let mut file = boxed(b"ftyp", &[0; 8]);
        file.extend(boxed(b"moov", &[1; 20]));
        let head = file.len() as u64;
        file.extend(boxed(b"mdat", &[2; 100]));
        std::fs::write(&p, &file).unwrap();
        let cut = truncate_in_media_data(&p, 0.5).unwrap();
        assert_eq!(cut, head + 8 + 50);
        assert_eq!(std::fs::metadata(&p).unwrap().len(), cut);

        let mut late = boxed(b"ftyp", &[0; 8]);
        late.extend(boxed(b"mdat", &[2; 100]));
        late.extend(boxed(b"moov", &[1; 20]));
        std::fs::write(&p, &late).unwrap();
        let e = truncate_in_media_data(&p, 0.5).unwrap_err();
        assert!(e.contains("moov"), "{e}");
        assert_eq!(
            std::fs::metadata(&p).unwrap().len(),
            late.len() as u64,
            "file untouched"
        );

        std::fs::write(&p, boxed(b"ftyp", &[0; 8])).unwrap();
        assert!(
            truncate_in_media_data(&p, 0.5)
                .unwrap_err()
                .contains("mdat")
        );
        std::fs::write(&p, [0u8, 0, 0, 3, b'f', b't', b'y', b'p']).unwrap();
        assert!(
            truncate_in_media_data(&p, 0.5)
                .unwrap_err()
                .contains("broken")
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bit_and_digit_readers_round_trip_a_synthetic_picture() {
        let (w, h) = (320usize, 180usize);
        for n in [0u32, 1, 37, 124, 99999 % 65536] {
            let mut luma = vec![16u8; w * h];
            for c in 0..BITS_COUNT {
                if n >> (BITS_COUNT - 1 - c) & 1 == 1 {
                    for y in 0..BITS_CELL {
                        for x in 0..BITS_CELL {
                            luma[(BITS_Y + y) as usize * w
                                + (BITS_X + c * BITS_CELL + x) as usize] = 235;
                        }
                    }
                }
            }
            for k in 0..DIGIT_COUNT {
                let d = n / 10u32.pow(DIGIT_COUNT - 1 - k) % 10;
                for (s, (x0, x1, y0, y1)) in SEGMENTS.iter().enumerate() {
                    if SEGMENT_MASKS[s] >> d & 1 == 1 {
                        for y in *y0..=*y1 {
                            for x in *x0..=*x1 {
                                luma[(DIGITS_Y + y) as usize * w
                                    + (DIGITS_X + k * DIGIT_W + x) as usize] = 235;
                            }
                        }
                    }
                }
            }
            assert_eq!(read_bits(&luma, w), n);
            assert_eq!(read_digits(&luma, w), Some(n));
        }
    }
}
