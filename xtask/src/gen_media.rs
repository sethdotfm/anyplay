use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod photos;
mod video;
use video::{BurnIn, VideoExpect, VideoInfo};

const SETS: &[(&str, &str)] = &[
    ("audio", include_str!("../media/audio.toml")),
    ("video", include_str!("../media/video.toml")),
    ("avi", include_str!("../media/avi.toml")),
    ("dnx", include_str!("../media/dnx.toml")),
    ("prores", include_str!("../media/prores.toml")),
    ("codecs", include_str!("../media/codecs.toml")),
    ("stills", include_str!("../media/stills.toml")),
    ("captions", include_str!("../media/captions.toml")),
    ("hap_notchlc", include_str!("../media/hap_notchlc.toml")),
];

const SAMPLE_RATE: f64 = 48_000.0;
const VIDEO_SIZE_AND_RATE: &str = "testsrc2=size=160x90:rate=25";
const DEFAULT_DURATION_S: f64 = 10.0;

fn default_duration() -> f64 {
    DEFAULT_DURATION_S
}

fn default_true() -> bool {
    true
}

fn default_count() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SetFile {
    file: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    #[serde(default = "default_true")]
    video: bool,
    #[serde(default = "default_duration")]
    duration_s: f64,
    /// Output arguments: codecs and container options.
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    track: Vec<Track>,
    /// Picture size as WxH. The default is the small audio-set picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video_size: Option<String>,
    /// Frame rate as ffmpeg writes it, such as 25 or 30000/1001.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video_rate: Option<String>,
    /// ffmpeg filters applied to the picture before the burn-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video_filter: Option<String>,
    /// Burn the frame number into a pixel block and as digits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    burn_in: bool,
    /// Add an alpha plane: opaque on the left half, a quarter on the right, so the burn-in at
    /// the top left reads the same with or without alpha.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    alpha: bool,
    /// Write this text as the file and run no ffmpeg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    /// Download the file from this URL instead of running ffmpeg, for codecs that FFmpeg
    /// cannot encode. Needs `sha256`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fetch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    /// Cut the finished file at this fraction of its media data (0 to 1, exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    truncate_media_data: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expect: Option<VideoExpect>,
    /// Caption tracks muxed from `content` files listed earlier in the same set, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subtitle: Vec<Subtitle>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Subtitle {
    file: String,
    /// ISO 639-2 tag; without it the track has no language tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    default: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    forced: bool,
}

impl Subtitle {
    fn disposition(&self) -> &'static str {
        match (self.default, self.forced) {
            (true, true) => "default+forced",
            (true, false) => "default",
            (false, true) => "forced",
            (false, false) => "0",
        }
    }
}

fn parse_size(size: &str) -> Option<(u32, u32)> {
    let (w, h) = size.split_once('x')?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0 && w % 2 == 0 && h % 2 == 0).then_some((w, h))
}

impl Entry {
    fn size(&self) -> (u32, u32) {
        self.video_size
            .as_deref()
            .and_then(parse_size)
            .unwrap_or((160, 90))
    }

    fn rate(&self) -> &str {
        self.video_rate.as_deref().unwrap_or("25")
    }

    /// A picture that needs a filter graph instead of a plain lavfi input.
    fn graph_video(&self) -> bool {
        self.video_filter.is_some() || self.burn_in || self.alpha
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Track {
    /// ffmpeg layout name. Without it, one channel is mono and more are unspecified.
    layout: Option<String>,
    channels: Vec<ChannelSpec>,
    /// ISO 639-2 tag, written as `-metadata:s:a:N language=`; without it the track has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    /// The `title` tag. Matroska and MOV both keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    default: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    forced: bool,
}

impl Track {
    fn disposition(&self) -> &'static str {
        match (self.default, self.forced) {
            (true, true) => "default+forced",
            (true, false) => "default",
            (false, true) => "forced",
            (false, false) => "0",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChannelSpec {
    #[serde(default)]
    silent: bool,
    #[serde(default)]
    freq: f64,
    #[serde(default)]
    freq_step: f64,
    #[serde(default)]
    level_dbfs: f64,
    #[serde(default)]
    level_step_db: f64,
    #[serde(default = "default_count")]
    count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ExpectedChannel {
    track: usize,
    channel: usize,
    silent: bool,
    freq_hz: Option<f64>,
    peak_dbfs: Option<f64>,
    rms_dbfs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Level {
    peak_dbfs: Option<f64>,
    rms_dbfs: Option<f64>,
}

/// What full FFmpeg reports for one audio stream. `None` is -inf or absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Measured {
    integrated_lufs: Option<f64>,
    true_peak_dbtp: Option<f64>,
    channels: Vec<Level>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestEntry {
    set: String,
    /// The FFmpeg that made this file. Each file has its own, so a run that stops part way after
    /// an upgrade does not make the older files current.
    #[serde(default)]
    ffmpeg_version: String,
    spec: serde_json::Value,
    command: Vec<String>,
    expected: Vec<ExpectedChannel>,
    reference: Vec<Measured>,
    /// What ffprobe reports about the picture, for files with video.
    #[serde(default)]
    video: Option<VideoInfo>,
    /// The set file's expectations for the picture, already checked against `video`.
    #[serde(default)]
    video_expected: Option<VideoExpect>,
    #[serde(default)]
    burn_in: Option<BurnIn>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Manifest {
    ffmpeg_version: String,
    files: BTreeMap<String, ManifestEntry>,
}

fn parse_set(text: &str) -> Result<Vec<Entry>, String> {
    let set: SetFile = toml::from_str(text).map_err(|e| e.to_string())?;
    validate(&set.file)?;
    Ok(set.file)
}

fn validate(entries: &[Entry]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut texts = std::collections::BTreeSet::new();
    for e in entries {
        let name = &e.name;
        if name.is_empty() || name.contains(['/', '\\']) || Path::new(name).extension().is_none() {
            return Err(format!(
                "{name:?}: needs a plain file name with an extension"
            ));
        }
        if !seen.insert(name.as_str()) {
            return Err(format!("{name}: listed twice"));
        }
        if e.duration_s.is_nan() || e.duration_s <= 0.0 {
            return Err(format!("{name}: duration_s must be above 0"));
        }
        if let Some(text) = &e.content {
            if e.video
                || !e.track.is_empty()
                || !e.args.is_empty()
                || !e.subtitle.is_empty()
                || text.is_empty()
            {
                return Err(format!(
                    "{name}: content needs video = false, no tracks, no args and some text"
                ));
            }
            texts.insert(name.as_str());
            continue;
        }
        if let Some(s) = e.subtitle.iter().find(|s| !texts.contains(s.file.as_str())) {
            return Err(format!(
                "{name}: subtitle {} must be a content file listed before it",
                s.file
            ));
        }
        if e.fetch.is_some() != e.sha256.is_some() {
            return Err(format!("{name}: fetch and sha256 go together"));
        }
        if let (Some(url), Some(sha)) = (&e.fetch, &e.sha256) {
            let hex = sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
            if !url.starts_with("https://") || !hex {
                return Err(format!(
                    "{name}: fetch needs an https URL and a 64-digit sha256"
                ));
            }
            if !e.args.is_empty()
                || !e.track.is_empty()
                || e.graph_video()
                || e.video_size.is_some()
            {
                return Err(format!(
                    "{name}: a fetched file takes no args, tracks or picture options"
                ));
            }
            if e.expect.as_ref().and_then(|x| x.codec.as_ref()).is_none() {
                return Err(format!("{name}: a fetched file names its codec in expect"));
            }
        }
        if let Some(size) = &e.video_size {
            let Some((w, h)) = parse_size(size) else {
                return Err(format!(
                    "{name}: video_size {size:?} must be WxH with even sides"
                ));
            };
            if e.burn_in && (w < video::MIN_BURN_WIDTH || h < video::MIN_BURN_HEIGHT) {
                return Err(format!(
                    "{name}: burn_in needs at least {}x{}",
                    video::MIN_BURN_WIDTH,
                    video::MIN_BURN_HEIGHT
                ));
            }
        } else if e.burn_in {
            return Err(format!("{name}: burn_in needs a video_size"));
        }
        if let Some(f) = e.truncate_media_data
            && !(f > 0.0 && f < 1.0)
        {
            return Err(format!(
                "{name}: truncate_media_data must be between 0 and 1"
            ));
        }
        if !e.video && (e.graph_video() || e.expect.is_some()) {
            return Err(format!("{name}: picture options need video = true"));
        }
        if !e.video && e.track.is_empty() {
            return Err(format!("{name}: no video and no audio tracks"));
        }
        for (t, track) in e.track.iter().enumerate() {
            if track.channels.is_empty() {
                return Err(format!("{name}: track {t} has no channels"));
            }
            for c in &track.channels {
                if c.count == 0 {
                    return Err(format!("{name}: track {t} has a channel with count 0"));
                }
                if c.silent {
                    if c.freq != 0.0 || c.level_dbfs != 0.0 || c.count != 1 {
                        return Err(format!(
                            "{name}: track {t}: a silent channel takes no other field"
                        ));
                    }
                    continue;
                }
                let last = c.count - 1;
                for i in [0, last] {
                    let f = c.freq + c.freq_step * f64::from(i);
                    if !(f > 0.0 && f < SAMPLE_RATE / 2.0) {
                        return Err(format!(
                            "{name}: track {t}: frequency {f} Hz is outside 0 to {} Hz",
                            SAMPLE_RATE / 2.0
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// RMS of one sine of `amplitude` clipped to full scale, found by integrating one period.
fn clipped_rms(amplitude: f64) -> f64 {
    const STEPS: u32 = 1_000_000;
    let mut sum = 0.0;
    for i in 0..STEPS {
        let theta = (f64::from(i) + 0.5) / f64::from(STEPS) * std::f64::consts::TAU;
        let v = (amplitude * theta.sin()).clamp(-1.0, 1.0);
        sum += v * v;
    }
    (sum / f64::from(STEPS)).sqrt()
}

fn db(amplitude: f64) -> f64 {
    20.0 * amplitude.log10()
}

fn amplitude(level_dbfs: f64) -> f64 {
    10f64.powf(level_dbfs / 20.0)
}

/// Peak and RMS in dBFS of a generated sine, with the clipping that a level above 0 causes.
fn intended_levels(level_dbfs: f64) -> (f64, f64) {
    if level_dbfs > 0.0 {
        (0.0, db(clipped_rms(amplitude(level_dbfs))))
    } else {
        (level_dbfs, level_dbfs - 10.0 * 2f64.log10())
    }
}

/// One entry per channel, in file order across tracks.
fn expected_channels(entry: &Entry) -> Vec<ExpectedChannel> {
    let mut out = Vec::new();
    for (t, track) in entry.track.iter().enumerate() {
        let mut channel = 0;
        for spec in &track.channels {
            for i in 0..spec.count {
                let freq = spec.freq + spec.freq_step * f64::from(i);
                let level = spec.level_dbfs + spec.level_step_db * f64::from(i);
                let (peak, rms) = intended_levels(level);
                out.push(ExpectedChannel {
                    track: t,
                    channel,
                    silent: spec.silent,
                    freq_hz: (!spec.silent).then_some(freq),
                    peak_dbfs: (!spec.silent).then_some(peak),
                    rms_dbfs: (!spec.silent).then_some(rms),
                });
                channel += 1;
            }
        }
    }
    out
}

/// Sample expression for one channel. Clipping is explicit so a level above 0 is full scale.
fn channel_expr(spec: &ChannelSpec, i: u32) -> String {
    if spec.silent {
        return "0".into();
    }
    let freq = spec.freq + spec.freq_step * f64::from(i);
    let level = spec.level_dbfs + spec.level_step_db * f64::from(i);
    let sine = format!("{:.12}*sin(2*PI*{freq}*t)", amplitude(level));
    if level > 0.0 {
        format!("clip({sine},-1,1)")
    } else {
        sine
    }
}

fn source(exprs: &[String], layout: &str, duration_s: f64) -> String {
    format!(
        "aevalsrc=exprs='{}':c={layout}:s={SAMPLE_RATE}:d={duration_s}",
        exprs.join("|")
    )
}

fn track_exprs(track: &Track) -> Vec<String> {
    track
        .channels
        .iter()
        .flat_map(|s| (0..s.count).map(move |i| channel_expr(s, i)))
        .collect()
}

/// The ffmpeg arguments, without the program name, that make `entry` at `out`.
fn build_command(entry: &Entry, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-nostdin", "-hide_banner", "-v", "error", "-y"]
        .map(String::from)
        .into();
    let mut maps = Vec::new();
    let mut inputs = 0;
    let mut graph = Vec::new();
    if entry.video {
        let (w, h) = entry.size();
        let source = if entry.video_size.is_some() || entry.video_rate.is_some() {
            format!(
                "testsrc2=size={w}x{h}:rate={}:duration={}",
                entry.rate(),
                entry.duration_s
            )
        } else {
            format!("{VIDEO_SIZE_AND_RATE}:duration={}", entry.duration_s)
        };
        if entry.graph_video() {
            let mut base = source;
            if let Some(f) = &entry.video_filter {
                base = format!("{base},{f}");
            }
            let pic = if entry.alpha { "vpic" } else { "vout" };
            if entry.burn_in {
                graph.push(format!("{base},format=yuv420p[vbase]"));
                let mut burn = video::burn_graph("vbase", entry.rate(), entry.duration_s);
                if let Some(last) = burn.last_mut() {
                    *last = last.replace("[vout]", &format!("[{pic}]"));
                }
                graph.extend(burn);
            } else {
                graph.push(format!("{base}[{pic}]"));
            }
            if entry.alpha {
                graph.push(format!(
                    "color=c=0x404040:s={w}x{h}:r={}:d={},\
                     drawbox=x=0:y=0:w=iw/2:h=ih:color=white:t=fill,format=gray[vmask]",
                    entry.rate(),
                    entry.duration_s
                ));
                graph.push("[vpic]format=yuv444p[vrgb];[vrgb][vmask]alphamerge[vout]".into());
            }
            maps.push("[vout]".to_string());
        } else {
            a.extend(["-f".into(), "lavfi".into(), "-i".into()]);
            a.push(source);
            maps.push("0:v".to_string());
            inputs += 1;
        }
    }
    for (t, track) in entry.track.iter().enumerate() {
        let exprs = track_exprs(track);
        match (&track.layout, exprs.len()) {
            (Some(layout), _) => {
                a.extend(["-f".into(), "lavfi".into(), "-i".into()]);
                a.push(source(&exprs, layout, entry.duration_s));
                maps.push(format!("{inputs}:a"));
                inputs += 1;
            }
            (None, 1) => {
                a.extend(["-f".into(), "lavfi".into(), "-i".into()]);
                a.push(source(&exprs, "mono", entry.duration_s));
                maps.push(format!("{inputs}:a"));
                inputs += 1;
            }
            // aevalsrc has no layout name for more than 8 unnamed channels, so merge mono sources.
            (None, n) => {
                let mut labels = String::new();
                for (c, e) in exprs.iter().enumerate() {
                    let src = source(std::slice::from_ref(e), "mono", entry.duration_s);
                    graph.push(format!("{src}[t{t}c{c}]"));
                    labels.push_str(&format!("[t{t}c{c}]"));
                }
                graph.push(format!("{labels}amerge=inputs={n}[t{t}]"));
                maps.push(format!("[t{t}]"));
            }
        }
    }
    for sub in &entry.subtitle {
        a.push("-i".into());
        a.push(out.with_file_name(&sub.file).to_string_lossy().into_owned());
        maps.push(format!("{inputs}:s"));
        inputs += 1;
    }
    if !graph.is_empty() {
        a.extend(["-filter_complex".into(), graph.join(";")]);
    }
    for m in maps {
        a.extend(["-map".into(), m]);
    }
    // Flags only when the entry sets one, so ffmpeg's own default stays on the other samples.
    let flags = entry.track.iter().any(|t| t.default || t.forced);
    for (i, t) in entry.track.iter().enumerate() {
        if let Some(lang) = &t.language {
            a.extend([format!("-metadata:s:a:{i}"), format!("language={lang}")]);
        }
        if let Some(title) = &t.title {
            a.extend([format!("-metadata:s:a:{i}"), format!("title={title}")]);
        }
        if flags {
            a.extend([format!("-disposition:a:{i}"), t.disposition().into()]);
        }
    }
    for (i, sub) in entry.subtitle.iter().enumerate() {
        if let Some(lang) = &sub.language {
            a.extend([format!("-metadata:s:s:{i}"), format!("language={lang}")]);
        }
        a.extend([format!("-disposition:s:{i}"), sub.disposition().into()]);
    }
    a.extend(entry.args.iter().cloned());
    a.push(out.to_string_lossy().into_owned());
    a
}

fn ffmpeg_program() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

fn ffprobe_program(ffmpeg: &Path) -> PathBuf {
    if let Some(p) = std::env::var_os("ANYPLAY_REF_FFPROBE") {
        return p.into();
    }
    let sibling = ffmpeg.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    if ffmpeg.parent().is_some_and(|d| !d.as_os_str().is_empty()) && sibling.is_file() {
        sibling
    } else {
        "ffprobe".into()
    }
}

fn run_ffmpeg(ffmpeg: &Path, args: &[String]) -> Result<String, String> {
    let out = Command::new(ffmpeg)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            format!(
                "cannot run {} (install full FFmpeg or set ANYPLAY_REF_FFMPEG): {e}",
                ffmpeg.display()
            )
        })?;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if out.status.success() {
        return Ok(stderr);
    }
    let tail: Vec<&str> = stderr.lines().rev().take(8).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    Err(format!(
        "ffmpeg failed ({}):\n{}",
        out.status,
        tail.join("\n")
    ))
}

fn ffmpeg_version(ffmpeg: &Path) -> Result<String, String> {
    let out = Command::new(ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            format!(
                "cannot run {} (install full FFmpeg or set ANYPLAY_REF_FFMPEG): {e}",
                ffmpeg.display()
            )
        })?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(str::to_string)
        .filter(|l| l.starts_with("ffmpeg version"))
        .ok_or_else(|| format!("{} did not print an ffmpeg version", ffmpeg.display()))
}

fn parse_db(text: &str) -> Option<f64> {
    let word = text.split_whitespace().next()?;
    match word.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

fn strip_log_prefix(line: &str) -> &str {
    if line.starts_with('[') {
        line.rsplit_once("] ").map_or(line, |(_, rest)| rest)
    } else {
        line
    }
}

/// Reads the summary of `astats` (per channel) and `ebur128` from ffmpeg's log.
fn parse_measurements(log: &str) -> Measured {
    let mut m = Measured {
        integrated_lufs: None,
        true_peak_dbtp: None,
        channels: Vec::new(),
    };
    let mut section = "";
    for raw in log.lines() {
        let line = strip_log_prefix(raw).trim();
        if line.starts_with("Channel:") {
            m.channels.push(Level {
                peak_dbfs: None,
                rms_dbfs: None,
            });
        } else if let Some(v) = line.strip_prefix("Peak level dB:") {
            if let Some(c) = m.channels.last_mut() {
                c.peak_dbfs = parse_db(v);
            }
        } else if let Some(v) = line.strip_prefix("RMS level dB:") {
            if let Some(c) = m.channels.last_mut() {
                c.rms_dbfs = parse_db(v);
            }
        } else if line == "Integrated loudness:" {
            section = "integrated";
        } else if line == "True peak:" {
            section = "true_peak";
        } else if section == "integrated" && line.starts_with("I:") {
            m.integrated_lufs = parse_db(&line[2..]);
            section = "";
        } else if section == "true_peak" && line.starts_with("Peak:") {
            m.true_peak_dbtp = parse_db(&line[5..]);
            section = "";
        }
    }
    m
}

fn measure(ffmpeg: &Path, file: &Path, stream: usize) -> Result<Measured, String> {
    let args: Vec<String> = [
        "-nostdin",
        "-hide_banner",
        "-nostats",
        "-i",
        &file.to_string_lossy(),
        "-map",
        &format!("0:a:{stream}"),
        "-af",
        "astats=measure_overall=none:measure_perchannel=Peak_level+RMS_level,ebur128=peak=true",
        "-f",
        "null",
        "-",
    ]
    .map(String::from)
    .into();
    let log = run_ffmpeg(ffmpeg, &args)?;
    let m = parse_measurements(&log);
    if m.channels.is_empty() {
        return Err(format!("{}: astats reported no channels", file.display()));
    }
    Ok(m)
}

fn load_manifest(path: &Path) -> Manifest {
    let mut m: Manifest = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    // Older manifests have one version for all files.
    for e in m.files.values_mut() {
        if e.ffmpeg_version.is_empty() {
            e.ffmpeg_version.clone_from(&m.ffmpeg_version);
        }
    }
    m
}

fn save_manifest(path: &Path, manifest: &Manifest) -> Result<(), String> {
    let text = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    // Rename so a crash never leaves a half-written manifest.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text + "\n").map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Debug, Default, PartialEq)]
struct Report {
    generated: Vec<String>,
    up_to_date: Vec<String>,
}

/// Downloads `url` to `out` and checks its sha256.
fn fetch_file(url: &str, sha256: &str, out: &Path) -> Result<(), String> {
    let curl = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(out)
        .arg(url)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cannot start curl: {e}"))?;
    if !curl.success() {
        return Err(format!("download failed: {url}"));
    }
    let got = crate::deps::sha256::hex_of_file(out)?;
    if !got.eq_ignore_ascii_case(sha256) {
        return Err(format!(
            "sha256 mismatch for {url}: expected {sha256}, got {got}"
        ));
    }
    Ok(())
}

fn make_file(entry: &Entry, ffmpeg: &Path, out: &Path) -> Result<(), String> {
    if let Some(text) = &entry.content {
        return std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()));
    }
    if let (Some(url), Some(sha)) = (&entry.fetch, &entry.sha256) {
        return fetch_file(url, sha, out);
    }
    run_ffmpeg(ffmpeg, &build_command(entry, out))?;
    if let Some(fraction) = entry.truncate_media_data {
        video::truncate_in_media_data(out, fraction)?;
    }
    Ok(())
}

/// Makes every file in `sets`, or in the set `only`, that is missing or whose manifest entry or
/// FFmpeg version changed. `version` is what `ffmpeg` says about itself.
fn generate(
    sets: &[(&str, &str)],
    only: Option<&str>,
    out_dir: &Path,
    ffmpeg: &Path,
    version: &str,
) -> Result<Report, String> {
    let mut all = Vec::new();
    for (set, text) in sets {
        for e in parse_set(text).map_err(|e| format!("{set}.toml: {e}"))? {
            all.push((*set, e));
        }
    }
    // Names must be unique across sets because they share one output directory.
    validate(&all.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>())?;

    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let manifest_path = out_dir.join("manifest.json");
    let mut manifest = load_manifest(&manifest_path);
    manifest.ffmpeg_version = version.to_string();
    // The names of all sets: a run of one set keeps the entries of the others.
    let wanted: std::collections::BTreeSet<&str> =
        all.iter().map(|(_, e)| e.name.as_str()).collect();
    manifest.files.retain(|k, _| wanted.contains(k.as_str()));

    let mut report = Report::default();
    for (set, entry) in all.iter().filter(|(set, _)| only.is_none_or(|o| o == *set)) {
        let path = out_dir.join(&entry.name);
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let partial = path.with_extension(format!("partial.{ext}"));
        let command = if entry.content.is_some() || entry.fetch.is_some() {
            Vec::new()
        } else {
            build_command(entry, Path::new(&entry.name))
        };
        let spec = serde_json::to_value(entry).map_err(|e| e.to_string())?;
        // A caption text made again in this run makes the file that carries it again.
        let fresh = !entry
            .subtitle
            .iter()
            .any(|s| report.generated.contains(&s.file))
            && path.is_file()
            && manifest.files.get(&entry.name).is_some_and(|m| {
                m.ffmpeg_version == version && m.spec == spec && m.command == command
            });
        if fresh {
            report.up_to_date.push(entry.name.clone());
            continue;
        }
        let made = make_file(entry, ffmpeg, &partial).and_then(|()| {
            std::fs::rename(&partial, &path).map_err(|e| format!("{}: {e}", path.display()))
        });
        if let Err(e) = made {
            let _ = std::fs::remove_file(&partial);
            return Err(format!("{}: {e}", entry.name));
        }
        let mut video = None;
        if entry.video {
            let info = video::measure_video(
                &ffprobe_program(ffmpeg),
                &path,
                entry.truncate_media_data.is_some(),
            )
            .map_err(|e| format!("{}: {e}", entry.name))?;
            if let Some(want) = &entry.expect {
                let bad = video::compare(want, &info);
                if !bad.is_empty() {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("{}: {}", entry.name, bad.join("; ")));
                }
            }
            video = Some(info);
        }
        let streams = entry.track.len();
        let mut reference = Vec::new();
        for s in 0..streams {
            reference.push(measure(ffmpeg, &path, s).map_err(|e| format!("{}: {e}", entry.name))?);
        }
        manifest.files.insert(
            entry.name.clone(),
            ManifestEntry {
                set: (*set).to_string(),
                ffmpeg_version: version.to_string(),
                spec,
                command,
                expected: expected_channels(entry),
                reference,
                video,
                video_expected: entry.expect.clone(),
                burn_in: entry.burn_in.then(video::burn_in_layout),
            },
        );
        save_manifest(&manifest_path, &manifest)?;
        report.generated.push(entry.name.clone());
    }
    save_manifest(&manifest_path, &manifest)?;
    Ok(report)
}

/// The photos set. Its files are tiny, so a change of the set or of ffmpeg makes them all again.
fn generate_photos(
    out_dir: &Path,
    ffmpeg: &Path,
    version: &str,
    report: &mut Report,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let stamp = out_dir.join("photos.stamp");
    let want = format!("{version}\n{}", photos::SET);
    let fresh = std::fs::read_to_string(&stamp).is_ok_and(|s| s == want);
    if !fresh {
        // A run that stops part way leaves no stamp, so the next one makes them all.
        let _ = std::fs::remove_file(&stamp);
    }
    for p in photos::photos()? {
        let path = out_dir.join(&p.name);
        if fresh && path.is_file() {
            report.up_to_date.push(p.name);
            continue;
        }
        let partial = path.with_extension(format!(
            "partial.{}",
            path.extension().unwrap_or_default().to_string_lossy()
        ));
        let made = photos::make(&p, ffmpeg, &partial).and_then(|()| {
            std::fs::rename(&partial, &path).map_err(|e| format!("{}: {e}", path.display()))
        });
        if let Err(e) = made {
            let _ = std::fs::remove_file(&partial);
            return Err(format!("{}: {e}", p.name));
        }
        report.generated.push(p.name);
    }
    std::fs::write(&stamp, want).map_err(|e| format!("{}: {e}", stamp.display()))
}

/// The tests of the crates read the media here whatever CARGO_TARGET_DIR says.
pub fn default_out_dir() -> PathBuf {
    crate::package::workspace_root().join("target/test-media")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut out_dir = default_out_dir();
    let mut only: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => {
                out_dir = it.next().ok_or("--out needs a directory")?.into();
            }
            "--set" => {
                only = Some(it.next().ok_or("--set needs a set name")?.clone());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    // `--set NAME` makes one set only, such as `--set photos`.
    let only = only.as_deref();
    let photos = only.is_none_or(|o| o == "photos");
    let others = only.is_none_or(|o| SETS.iter().any(|(n, _)| *n == o));
    if !photos && !others {
        return Err(format!("unknown set: {}", only.unwrap_or_default()));
    }
    let ffmpeg = ffmpeg_program();
    let version = ffmpeg_version(&ffmpeg)?;
    let mut report = Report::default();
    if others {
        report = generate(SETS, only, &out_dir, &ffmpeg, &version)?;
    }
    if photos {
        generate_photos(&out_dir, &ffmpeg, &version, &mut report)?;
    }
    for n in &report.generated {
        println!("generated   {n}");
    }
    for n in &report.up_to_date {
        println!("up to date  {n}");
    }
    println!("manifest: {}", out_dir.join("manifest.json").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    const ASTATS_LOG: &str = "\
[Parsed_astats_0 @ 0xa6d064b40] Channel: 1
[Parsed_astats_0 @ 0xa6d064b40] Peak level dB: -19.999998
[Parsed_astats_0 @ 0xa6d064b40] RMS level dB: -23.010300
[Parsed_astats_0 @ 0xa6d064b40] Channel: 2
[Parsed_astats_0 @ 0xa6d064b40] Peak level dB: -inf
[Parsed_astats_0 @ 0xa6d064b40] RMS level dB: -inf
[Parsed_ebur128_1 @ 0xa6d064c00] Summary:

  Integrated loudness:
    I:         -20.3 LUFS
    Threshold: -30.3 LUFS

  Loudness range:
    LRA:         0.0 LU

  True peak:
    Peak:      -19.9 dBFS
";

    fn entry(toml_text: &str) -> Entry {
        parse_set(toml_text).unwrap().remove(0)
    }

    fn rejects(toml_text: &str, needle: &str) {
        let e = parse_set(toml_text).unwrap_err();
        assert!(e.contains(needle), "wanted {needle:?} in {e:?}");
    }

    #[test]
    fn parses_astats_and_ebur128_log() {
        let m = parse_measurements(ASTATS_LOG);
        assert_eq!(m.channels.len(), 2);
        assert_eq!(m.channels[0].peak_dbfs, Some(-19.999998));
        assert_eq!(m.channels[0].rms_dbfs, Some(-23.0103));
        assert_eq!(m.channels[1].peak_dbfs, None, "-inf is silence");
        assert_eq!(m.integrated_lufs, Some(-20.3));
        assert_eq!(m.true_peak_dbtp, Some(-19.9));
    }

    #[test]
    fn parses_log_without_summary() {
        let m = parse_measurements("some other output\nChannel: no\n");
        assert_eq!(m.integrated_lufs, None);
        assert_eq!(m.true_peak_dbtp, None);
        assert_eq!(m.channels.len(), 1);
        assert_eq!(m.channels[0].peak_dbfs, None);
    }

    #[test]
    fn sine_rms_is_peak_minus_3_01_db() {
        let (peak, rms) = intended_levels(-20.0);
        assert_eq!(peak, -20.0);
        assert!((rms - -23.0103).abs() < 1e-4);
    }

    #[test]
    fn clipped_sine_peaks_at_full_scale_with_analytic_rms() {
        let (peak, rms) = intended_levels(20.0 * 2f64.log10());
        assert_eq!(peak, 0.0);
        // sin(t) = 1/2 at t = pi/6, so the mean square is (4(t/2 - sin(2t)/4) + pi/2 - t) / (pi/2)
        // = 0.7820044 for amplitude 2 clipped at 1.
        assert!((rms - -1.067_908).abs() < 1e-5, "rms {rms}");
    }

    #[test]
    fn expands_count_and_steps_and_marks_silence() {
        let e = entry(
            r#"
[[file]]
name = "a.mov"
args = []
[[file.track]]
channels = [{ freq = 100.0, freq_step = 50.0, level_dbfs = -30.0, level_step_db = 2.0, count = 3 }]
[[file.track]]
channels = [{ silent = true }]
"#,
        );
        let x = expected_channels(&e);
        assert_eq!(x.len(), 4);
        assert_eq!((x[2].track, x[2].channel), (0, 2));
        assert_eq!(x[2].freq_hz, Some(200.0));
        assert_eq!(x[2].peak_dbfs, Some(-26.0));
        assert_eq!((x[3].track, x[3].channel), (1, 0));
        assert!(x[3].silent && x[3].peak_dbfs.is_none() && x[3].rms_dbfs.is_none());
    }

    #[test]
    fn rejects_bad_specs() {
        let head = "[[file]]\nname = \"a.mov\"\nargs = []\n";
        rejects(
            &format!("{head}[[file.track]]\nchannels = []\n"),
            "no channels",
        );
        rejects(
            &format!("{head}[[file.track]]\nchannels = [{{ freq = 30000.0 }}]\n"),
            "outside",
        );
        rejects(
            &format!("{head}[[file.track]]\nchannels = [{{ freq = 0.0 }}]\n"),
            "outside",
        );
        rejects(
            &format!("{head}[[file.track]]\nchannels = [{{ freq = 1000.0, count = 0 }}]\n"),
            "count 0",
        );
        rejects(
            &format!("{head}[[file.track]]\nchannels = [{{ silent = true, freq = 5.0 }}]\n"),
            "silent",
        );
        rejects(
            &format!("{head}[[file.track]]\nchannels = [{{ freq = 1000.0, bogus = 1 }}]\n"),
            "bogus",
        );
        rejects("[[file]]\nname = \"noext\"\nargs = []\n", "extension");
        rejects(
            "[[file]]\nname = \"../a.mov\"\nargs = []\n",
            "plain file name",
        );
        rejects(&format!("{head}{head}"), "twice");
        rejects(
            "[[file]]\nname = \"a.mov\"\nvideo = false\nargs = []\n",
            "no video",
        );
        rejects(&format!("{head}duration_s = 0.0\n"), "duration_s");
    }

    #[test]
    fn command_shapes() {
        let e = entry(
            r#"
[[file]]
name = "a.mov"
args = ["-c:a", "pcm_s24le"]
[[file.track]]
layout = "stereo"
channels = [{ freq = 1000.0, level_dbfs = -20.0, count = 2 }]
[[file.track]]
channels = [{ freq = 100.0, freq_step = 100.0, level_dbfs = 6.0, count = 3 }]
"#,
        );
        let a = build_command(&e, Path::new("out.mov"));
        let joined = a.join(" ");
        assert!(joined.contains("testsrc2=size=160x90:rate=25:duration=10"));
        assert!(joined.contains("c=stereo"));
        assert!(joined.contains("amerge=inputs=3[t1]"));
        assert!(
            joined.contains("clip("),
            "level above 0 must clip: {joined}"
        );
        assert_eq!(a.last().unwrap(), "out.mov");
        let maps: Vec<&String> = a.iter().skip_while(|x| *x != "-map").collect();
        assert!(maps.iter().any(|m| *m == "0:v"));
        assert!(maps.iter().any(|m| *m == "1:a"));
        assert!(maps.iter().any(|m| *m == "[t1]"));
    }

    #[test]
    fn video_only_entry_has_no_audio_map() {
        let e = entry("[[file]]\nname = \"a.mp4\"\nargs = []\n");
        let a = build_command(&e, Path::new("a.mp4"));
        assert!(!a.iter().any(|x| x.contains(":a") || x.contains("aevalsrc")));
    }

    #[test]
    fn audio_set_lists_the_required_files() {
        let set = parse_set(SETS[0].1).unwrap();
        let by = |n: &str| {
            set.iter()
                .find(|e| e.name == n)
                .unwrap_or_else(|| panic!("{n}"))
        };
        let count = |n: &str| expected_channels(by(n)).len();
        assert_eq!(count("sine_m20_stereo.mov"), 2);
        assert_eq!(count("mono16_one_silent.mxf"), 16);
        assert_eq!(by("mono16_one_silent.mxf").track.len(), 16);
        let silent: Vec<usize> = expected_channels(by("mono16_one_silent.mxf"))
            .iter()
            .filter(|c| c.silent)
            .map(|c| c.track)
            .collect();
        assert_eq!(silent, [6]);
        // Untagged video would add a COLOR ASSUMED fault to a file that tests the meters.
        let mxf = by("mono16_one_silent.mxf");
        assert_eq!(
            arg_after(&mxf.args, "-x264-params"),
            Some("colorprim=bt709:transfer=bt709:colormatrix=bt709:range=tv")
        );
        assert_eq!(arg_after(&mxf.args, "-pix_fmt"), Some("yuv422p"));
        assert_eq!(by("multichannel_16.mov").track.len(), 1);
        assert_eq!(count("multichannel_16.mov"), 16);
        assert_eq!(count("surround_51.mov"), 6);
        assert_eq!(count("clipped.mov"), 1);
        assert_eq!(count("ch32.mov"), 32);
        assert!(by("no_audio.mp4").track.is_empty());
        let m = expected_channels(by("mono16_one_silent.mxf"));
        let mut freqs: Vec<f64> = m.iter().filter_map(|c| c.freq_hz).collect();
        freqs.dedup();
        assert_eq!(freqs.len(), 15, "each audible track has its own frequency");
    }

    #[test]
    fn missing_ffmpeg_gives_a_clear_error() {
        let e = ffmpeg_version(Path::new("/nonexistent/ffmpeg")).unwrap_err();
        assert!(e.contains("ANYPLAY_REF_FFMPEG"), "{e}");
    }

    fn scratch(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("anyplay-gen-media-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    const MINI: &str = r#"
[[file]]
name = "mini.mov"
duration_s = 1.0
args = ["-c:v", "mpeg4", "-c:a", "pcm_s16le"]
[[file.track]]
channels = [{ freq = 1000.0, level_dbfs = -20.0 }]
"#;

    #[test]
    #[ignore = "long"]
    fn gen_media_is_idempotent() {
        let dir = scratch("idem");
        let ff = ffmpeg_program();
        let version = ffmpeg_version(&ff).unwrap();
        let make = |text: &str| generate(&[("mini", text)], None, &dir, &ff, &version).unwrap();
        let first = make(MINI);
        assert_eq!(first.generated, ["mini.mov"]);
        let file = dir.join("mini.mov");
        let stamp = std::fs::metadata(&file).unwrap().modified().unwrap();
        let manifest = std::fs::read(dir.join("manifest.json")).unwrap();

        let second = make(MINI);
        assert!(second.generated.is_empty(), "{second:?}");
        assert_eq!(second.up_to_date, ["mini.mov"]);
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), stamp);
        assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), manifest);

        let changed = MINI.replace("-20.0", "-30.0");
        let third = make(&changed);
        assert_eq!(third.generated, ["mini.mov"], "a changed entry is rebuilt");

        std::fs::remove_file(&file).unwrap();
        let fourth = make(&changed);
        assert_eq!(fourth.generated, ["mini.mov"], "a missing file is rebuilt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "long"]
    fn failed_run_leaves_no_partial_file_and_no_entry() {
        let dir = scratch("fail");
        let bad = MINI.replace("pcm_s16le", "no_such_codec");
        let sets = [("mini", bad.as_str())];
        let err = generate(&sets, None, &dir, &ffmpeg_program(), "v1").unwrap_err();
        assert!(err.contains("mini.mov"), "{err}");
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".mov"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(load_manifest(&dir.join("manifest.json")).files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Text files need no ffmpeg, so these runs are fast. The program here does not exist.
    fn generate_text(
        sets: &[(&str, &str)],
        only: Option<&str>,
        dir: &Path,
        version: &str,
    ) -> Result<Report, String> {
        generate(sets, only, dir, Path::new("/nonexistent/ffmpeg"), version)
    }

    fn text_entry(name: &str) -> String {
        format!("[[file]]\nname = \"{name}\"\nvideo = false\ncontent = \"x\"\n")
    }

    #[test]
    fn a_run_that_stops_after_an_upgrade_does_not_keep_old_files() {
        let dir = scratch("upgrade");
        let (a, b) = (text_entry("a.txt"), text_entry("b.txt"));
        let good = format!("{a}{b}");
        generate_text(&[("t", &good)], None, &dir, "v1").unwrap();
        // The new version makes a.txt, then stops at a file that it cannot make.
        let bad = format!("{a}[[file]]\nname = \"c.mov\"\n{b}");
        generate_text(&[("t", &bad)], None, &dir, "v2").unwrap_err();
        let next = generate_text(&[("t", &good)], None, &dir, "v2").unwrap();
        assert_eq!(next.up_to_date, ["a.txt"]);
        assert_eq!(next.generated, ["b.txt"], "b.txt is still from v1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_manifest_with_one_version_for_all_files_stays_current() {
        let dir = scratch("old-manifest");
        let a = text_entry("a.txt");
        generate_text(&[("t", &a)], None, &dir, "v1").unwrap();
        let path = dir.join("manifest.json");
        let mut old: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let entry = old["files"]["a.txt"].as_object_mut().unwrap();
        entry.remove("ffmpeg_version").unwrap();
        std::fs::write(&path, old.to_string()).unwrap();
        let same = generate_text(&[("t", &a)], None, &dir, "v1").unwrap();
        assert_eq!(same.up_to_date, ["a.txt"]);
        std::fs::write(&path, old.to_string()).unwrap();
        let newer = generate_text(&[("t", &a)], None, &dir, "v2").unwrap();
        assert_eq!(newer.generated, ["a.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_set_keeps_the_other_sets_in_the_manifest() {
        let dir = scratch("one-set");
        let (a, b) = (text_entry("a.txt"), text_entry("b.txt"));
        let sets = [("one", a.as_str()), ("two", b.as_str())];
        generate_text(&sets, None, &dir, "v1").unwrap();
        let names = || -> Vec<String> {
            let m = load_manifest(&dir.join("manifest.json"));
            m.files.into_keys().collect()
        };
        let one = generate_text(&sets, Some("one"), &dir, "v1").unwrap();
        assert_eq!(one.up_to_date, ["a.txt"], "only the files of the set");
        assert_eq!(names(), ["a.txt", "b.txt"]);
        // A file that no set lists any more still leaves the manifest.
        generate_text(&sets[..1], None, &dir, "v1").unwrap();
        assert_eq!(names(), ["a.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn photos_make_the_media_folder_and_a_stopped_run_leaves_no_stamp() {
        let dir = scratch("photos");
        let ff = Path::new("/nonexistent/ffmpeg");
        let mut report = Report::default();
        // The DNG needs no tool. The next photo stops the run.
        let err = generate_photos(&dir, ff, "v1", &mut report).unwrap_err();
        assert_eq!(report.generated, ["photo.dng"], "{err}");
        assert!(dir.join("photo.dng").is_file());

        let stamp = dir.join("photos.stamp");
        std::fs::write(&stamp, format!("v1\n{}", photos::SET)).unwrap();
        generate_photos(&dir, ff, "v2", &mut report).unwrap_err();
        assert!(!stamp.exists(), "the photos are not all from v1 now");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real sets are made once per test run and shared by the tests below.
    fn media_set() -> &'static (PathBuf, Manifest) {
        static SET: OnceLock<(PathBuf, Manifest)> = OnceLock::new();
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        SET.get_or_init(|| {
            let dir = default_out_dir();
            let ff = ffmpeg_program();
            generate(SETS, None, &dir, &ff, &ffmpeg_version(&ff).unwrap()).unwrap();
            let manifest = load_manifest(&dir.join("manifest.json"));
            (dir, manifest)
        })
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_audio_set() {
        let (dir, manifest) = media_set();
        let required = [
            "sine_m20_stereo.mov",
            "mono16_one_silent.mxf",
            "multichannel_16.mov",
            "surround_51.mov",
            "clipped.mov",
            "ch32.mov",
            "no_audio.mp4",
        ];
        let mut total = 0;
        for name in required {
            let len = std::fs::metadata(dir.join(name))
                .unwrap_or_else(|e| panic!("{name}: {e}"))
                .len();
            assert!(len > 0, "{name} is empty");
            total += len;
            assert!(manifest.files.contains_key(name), "{name} not in manifest");
        }
        assert!(total < 300 * 1024 * 1024, "set is {total} bytes");

        let channels = |n: &str| -> Vec<usize> {
            manifest.files[n]
                .reference
                .iter()
                .map(|t| t.channels.len())
                .collect()
        };
        assert_eq!(channels("sine_m20_stereo.mov"), [2]);
        assert_eq!(channels("mono16_one_silent.mxf"), [1; 16]);
        assert_eq!(channels("multichannel_16.mov"), [16]);
        assert_eq!(channels("surround_51.mov"), [6]);
        assert_eq!(channels("clipped.mov"), [1]);
        assert_eq!(channels("ch32.mov"), [32]);
        assert!(manifest.files["no_audio.mp4"].reference.is_empty());
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_reference_values() {
        let (_, manifest) = media_set();
        for (name, m) in &manifest.files {
            assert_eq!(
                m.expected.len(),
                m.reference.iter().map(|t| t.channels.len()).sum::<usize>(),
                "{name}: channel count"
            );
            for x in &m.expected {
                let got = &m.reference[x.track].channels[x.channel];
                let at = format!("{name} track {} channel {}", x.track, x.channel);
                match (x.peak_dbfs, x.rms_dbfs) {
                    (Some(peak), Some(rms)) => {
                        let gp = got.peak_dbfs.unwrap_or_else(|| panic!("{at}: no peak"));
                        let gr = got.rms_dbfs.unwrap_or_else(|| panic!("{at}: no rms"));
                        // Opus (CELT) smears a sine's peak by a few tenths of a dB, and the
                        // amount varies between Windows CI runs; RMS stays within 0.1 dB.
                        let peak_tol = if name.starts_with("opus") { 0.3 } else { 0.1 };
                        assert!((gp - peak).abs() < peak_tol, "{at}: peak {gp} vs {peak}");
                        assert!((gr - rms).abs() < 0.1, "{at}: rms {gr} vs {rms}");
                    }
                    _ => {
                        assert!(x.silent, "{at}");
                        assert!(
                            got.peak_dbfs.is_none(),
                            "{at}: silent peak {:?}",
                            got.peak_dbfs
                        );
                        assert!(
                            got.rms_dbfs.is_none(),
                            "{at}: silent rms {:?}",
                            got.rms_dbfs
                        );
                    }
                }
            }
            for (t, track) in m.reference.iter().enumerate() {
                let silent = m.expected.iter().filter(|x| x.track == t).all(|x| x.silent);
                if !silent {
                    assert!(
                        track.integrated_lufs.is_some(),
                        "{name} track {t}: no loudness"
                    );
                    assert!(
                        track.true_peak_dbtp.is_some(),
                        "{name} track {t}: no true peak"
                    );
                }
            }
        }
        let sine = &manifest.files["sine_m20_stereo.mov"].reference[0];
        // BS.1770: a 1 kHz sine at -20 dBFS in both channels is -20.0 LUFS. SPEC 14 compares the
        // meters with these values to 0.1, and ebur128 prints one decimal.
        let lufs = sine.integrated_lufs.unwrap();
        assert!((lufs - -20.0).abs() < 0.11, "loudness {lufs}");
        let tp = sine.true_peak_dbtp.unwrap();
        assert!((tp - -20.0).abs() < 0.11, "true peak {tp}");
        let clipped = manifest.files["clipped.mov"].reference[0]
            .true_peak_dbtp
            .unwrap();
        // The samples reach full scale, so the true peak is there or a little over.
        assert!((0.0..1.0).contains(&clipped), "clipped true peak {clipped}");
    }

    const VIDEO_FILES: [&str; 17] = [
        "h264_709.mp4",
        "h264_untagged.mp4",
        "h264_wrong_tags.mov",
        "hevc10_hdr10.mkv",
        "hevc10_hdr10.mp4",
        "hevc_hlg.mov",
        "prores422hq.mov",
        "prores_uhd.mov",
        "prores4444_alpha.mov",
        "h264.avi",
        "h264.mxf",
        "vfr.mkv",
        "tc_df_2997.mov",
        "tc_ndf_25.mxf",
        "gop_30.mp4",
        "truncated.mp4",
        "not_media.txt",
    ];

    fn video_entries() -> Vec<Entry> {
        parse_set(SETS[1].1).unwrap()
    }

    const DNX_FILES: [&str; 3] = ["dnxhd_1080.mov", "dnxhr_hq_uhd.mxf", "dnxhd.avi"];

    fn dnx_entries() -> Vec<Entry> {
        let (_, text) = SETS
            .iter()
            .find(|(set, _)| *set == "dnx")
            .expect("gen-media has no dnx set");
        parse_set(text).unwrap()
    }

    #[test]
    fn gen_media_makes_dnx_clips() {
        let set = dnx_entries();
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, DNX_FILES);
        for e in &set {
            let n = &e.name;
            let x = e
                .expect
                .as_ref()
                .unwrap_or_else(|| panic!("{n}: no expect"));
            assert_eq!(x.codec.as_deref(), Some("dnxhd"), "{n}");
            assert!(x.profile.is_some(), "{n}: no profile to check");
            assert!(e.video && e.track.is_empty(), "{n}: picture only");
            let cmd = build_command(e, Path::new(n));
            assert!(
                cmd.windows(2).any(|w| w == ["-c:v", "dnxhd"]),
                "{n}: {cmd:?}"
            );
            // The long test plays 1 s, so each clip holds more than 1 s of frames.
            let frames = x
                .frame_count
                .unwrap_or_else(|| panic!("{n}: no frame_count"));
            let fps: f64 = e.rate().parse().unwrap();
            assert_eq!(frames, (e.duration_s * fps).round() as u64, "{n}");
            assert!(e.duration_s > 1.0, "{n}");
        }
        let by = |n: &str| set.iter().find(|e| e.name == n).unwrap();
        let ex = |n: &str| by(n).expect.clone().unwrap();
        assert_eq!(ex("dnxhd_1080.mov").profile.as_deref(), Some("DNXHD"));
        assert_eq!(ex("dnxhd.avi").profile.as_deref(), Some("DNXHD"));
        assert_eq!(ex("dnxhr_hq_uhd.mxf").profile.as_deref(), Some("DNXHR HQ"));
        assert_eq!(by("dnxhr_hq_uhd.mxf").size(), (3840, 2160));
        // DNxHD (not DNxHR) has fixed frame sizes: 1080 is one of them.
        assert_eq!(by("dnxhd_1080.mov").size(), (1920, 1080));
        assert_eq!(by("dnxhd.avi").size(), (1920, 1080));
        // The AVI muxer writes no fourcc for DNxHD by itself, and the file then reads as rawvideo.
        let avi = build_command(by("dnxhd.avi"), Path::new("dnxhd.avi"));
        assert!(avi.windows(2).any(|w| w == ["-tag:v", "AVdn"]), "{avi:?}");
        // MXF takes only broadcast rates.
        assert_eq!(by("dnxhr_hq_uhd.mxf").rate(), "25");
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_dnx_manifest() {
        let (dir, manifest) = media_set();
        let mut total = 0;
        for e in dnx_entries() {
            let n = e.name.as_str();
            total += std::fs::metadata(dir.join(n))
                .unwrap_or_else(|err| panic!("{n}: {err}"))
                .len();
            let v = manifest_video(manifest, n);
            assert_eq!(v.codec.as_deref(), Some("dnxhd"), "{n}");
            assert_eq!(v.profile, e.expect.unwrap().profile, "{n}");
            assert_eq!(manifest.files[n].set, "dnx");
        }
        // UHD DNxHR HQ is about 3.6 MB a frame.
        assert!(total < 160 * 1000 * 1000, "dnx set is {total} bytes");
    }

    #[test]
    fn video_set_lists_the_required_files_with_expectations() {
        let set = video_entries();
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, VIDEO_FILES);
        let by = |n: &str| set.iter().find(|e| e.name == n).unwrap();
        let ex = |n: &str| by(n).expect.clone().unwrap();
        assert_eq!(ex("h264_709.mp4").color_space.as_deref(), Some("bt709"));
        assert_eq!(ex("h264_untagged.mp4").color_space.as_deref(), Some("none"));
        assert_eq!(
            ex("h264_wrong_tags.mov").color_primaries.as_deref(),
            Some("bt2020")
        );
        assert_eq!(ex("hevc10_hdr10.mkv"), ex("hevc10_hdr10.mp4"));
        assert_eq!(
            ex("hevc10_hdr10.mkv").color_transfer.as_deref(),
            Some("smpte2084")
        );
        assert_eq!(ex("hevc10_hdr10.mkv").max_cll, Some(1000));
        assert_eq!(
            ex("hevc_hlg.mov").color_transfer.as_deref(),
            Some("arib-std-b67")
        );
        assert_eq!(
            ex("tc_df_2997.mov").timecode.as_deref(),
            Some("10:00:00;00")
        );
        assert_eq!(ex("tc_ndf_25.mxf").timecode.as_deref(), Some("01:00:00:00"));
        assert_eq!(ex("tc_ndf_25.mxf").reel_name.as_deref(), Some("REEL01"));
        assert_eq!(ex("gop_30.mp4").keyframe_interval, Some(30));
        assert_eq!(ex("vfr.mkv").vfr, Some(true));
        assert_eq!(ex("truncated.mp4").truncated, Some(true));
        assert!(by("h264_709.mp4").burn_in && by("prores422hq.mov").burn_in);
        let alpha = by("prores4444_alpha.mov");
        assert!(alpha.args.windows(2).any(|w| w == ["-profile:v", "4444"]));
        assert!(
            alpha
                .args
                .windows(2)
                .any(|w| w == ["-pix_fmt", "yuva444p10le"])
        );
        assert!(alpha.video_filter.as_deref().unwrap().contains(":a='"));
        assert_eq!(
            by("not_media.txt").content.as_deref().map(|t| t.is_empty()),
            Some(false)
        );
        for e in &set {
            if let Some(x) = &e.expect
                && let (Some(frames), Some(rate)) = (x.frame_count, &x.frame_rate)
            {
                let (num, den) = rate.split_once('/').unwrap();
                let fps = num.parse::<f64>().unwrap() / den.parse::<f64>().unwrap();
                assert_eq!(frames, (e.duration_s * fps).round() as u64, "{}", e.name);
            }
        }
    }

    /// Name, `-c:v`, fourcc (`None` keeps the muxer's own) and picture size of each AVI clip.
    const AVI_FILES: &[(&str, &str, Option<&str>, &str)] = &[
        ("avi_mjpeg.avi", "mjpeg", None, "320x180"),
        ("avi_dv.avi", "dvvideo", None, "720x576"),
        ("avi_xvid.avi", "mpeg4", Some("XVID"), "320x180"),
        ("avi_div3.avi", "msmpeg4v3", Some("DIV3"), "320x180"),
        ("avi_bgr24.avi", "rawvideo", None, "320x180"),
        ("avi_uyvy.avi", "rawvideo", Some("UYVY"), "320x180"),
        ("avi_h264.avi", "libx264", None, "320x180"),
        ("avi_dnxhd.avi", "dnxhd", Some("AVdn"), "1920x1080"),
    ];

    fn arg_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    }

    /// A fixture whose video the pinned FFmpeg cannot decode plays sound over a blank picture,
    /// and the app now fails it with CANNOT PLAY THIS FILE.
    #[test]
    fn every_fixture_video_has_a_pinned_decoder() {
        // The decoder list of the build: kind, decoder name, ffprobe codec name.
        let decoders: Vec<&str> = include_str!("../../crates/probe/src/decoders.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_whitespace().nth(1))
            .collect();
        for (set, text) in SETS {
            for e in parse_set(text).unwrap().iter().filter(|e| e.video) {
                // A fetched file has no encoder; it names its codec in expect.
                let fetched = e.fetch.as_ref().and(e.expect.as_ref());
                let encoder = fetched
                    .and_then(|x| x.codec.as_deref())
                    .or_else(|| arg_after(&e.args, "-c:v"))
                    .unwrap_or_else(|| panic!("{set}/{}: name the video codec", e.name));
                let decoder = match encoder {
                    "libx264" => "h264",
                    "libx265" => "hevc",
                    "prores_ks" => "prores",
                    "libvpx" => "vp8",
                    "libvpx-vp9" => "vp9",
                    // The pinned build decodes AV1 in software through dav1d.
                    "msmpeg4v3" => "msmpeg4",
                    "libsvtav1" => "libdav1d",
                    "libopenjpeg" => "jpeg2000",
                    "mpeg1video" => "mpeg1video",
                    other => other,
                };
                assert!(
                    decoders.contains(&decoder),
                    "{set}/{}: no pinned decoder for {decoder}",
                    e.name
                );
            }
        }
    }

    /// HAP Alpha and HAP Q from the hap encoder, and NotchLC fetched from FATE by sha256.
    #[test]
    fn gen_media_makes_hap_notchlc_set() {
        let (_, text) = SETS
            .iter()
            .find(|(n, _)| *n == "hap_notchlc")
            .expect("a hap_notchlc set");
        let set = parse_set(text).unwrap();
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["hap_alpha.mov", "hap_q.mov", "notchlc.mov"]);
        let by = |n: &str| set.iter().find(|e| e.name == n).unwrap();
        for (name, format) in [("hap_alpha.mov", "hap_alpha"), ("hap_q.mov", "hap_q")] {
            let e = by(name);
            assert_eq!(arg_after(&e.args, "-c:v"), Some("hap"), "{name}");
            assert_eq!(arg_after(&e.args, "-format"), Some(format), "{name}");
            // DXT blocks and the hap chunk grid need a height that is a multiple of 16.
            assert_eq!(e.size().1 % 16, 0, "{name}");
        }
        assert!(by("hap_alpha.mov").alpha);
        let notch = by("notchlc.mov");
        assert!(
            notch
                .fetch
                .as_deref()
                .is_some_and(|u| u.starts_with("https://fate-suite.ffmpeg.org/")),
            "{notch:?}"
        );
        assert_eq!(notch.sha256.as_deref().map(str::len), Some(64));
        let x = notch.expect.as_ref().unwrap();
        assert_eq!(x.codec.as_deref(), Some("notchlc"));
        assert_eq!(x.frame_count, Some(1));
    }

    /// One short file for each codec that 091 adds, and the container that carries it.
    #[test]
    fn gen_media_makes_codec_set() {
        let (name, text) = SETS
            .iter()
            .find(|(n, _)| *n == "codecs")
            .expect("a codecs set");
        let set = parse_set(text).unwrap_or_else(|e| panic!("{name}.toml: {e}"));
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "vp9.webm",
                "vp8.webm",
                "av1.ivf",
                "mpeg2.ts",
                "mpeg2.mpg",
                "vorbis.ogg",
                "dts.mka",
                "hevc10.mkv",
                "ffv1.mkv",
                "hap.mov",
                "cineform.mov",
                "qtrle.mov",
                "opus.ogg",
                "truehd.mka",
                "pcm24.wav",
                "bwf.wav"
            ]
        );
        for e in &set {
            assert!(
                e.duration_s >= 2.0 && e.duration_s <= 5.0,
                "{}: short",
                e.name
            );
        }
    }

    /// One still for each format of ticket 092: PNG, JPEG, TIFF, DPX, OpenEXR and APNG.
    #[test]
    fn gen_media_makes_still_set() {
        let (name, text) = SETS
            .iter()
            .find(|(n, _)| *n == "stills")
            .expect("a stills set");
        let set = parse_set(text).unwrap_or_else(|e| panic!("{name}.toml: {e}"));
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "still.png",
                "still.jpg",
                "still.tif",
                "still.dpx",
                "still.exr",
                "anim.apng"
            ]
        );
        for e in &set {
            assert!(e.track.is_empty(), "{}: a still has no audio", e.name);
        }
    }

    /// The sample matrix of ticket 091: each format of the list has a clip. Image sequences are
    /// not in it, because the generator writes one file for each entry.
    #[test]
    fn sample_matrix_covers_the_listed_formats() {
        let mut video = Vec::new();
        let mut audio = Vec::new();
        let mut files = Vec::new();
        for (_, text) in SETS {
            for e in parse_set(text).unwrap() {
                video.extend(arg_after(&e.args, "-c:v").map(str::to_owned));
                audio.extend(arg_after(&e.args, "-c:a").map(str::to_owned));
                files.push(e.name.clone());
            }
        }
        for want in [
            "libvpx",
            "libvpx-vp9",
            "libsvtav1",
            "mpeg2video",
            "libx265",
            "prores_ks",
            "dnxhd",
            "ffv1",
            "hap",
            "cfhd",
            "qtrle",
            "mjpeg",
        ] {
            assert!(
                video.iter().any(|v| v == want),
                "no sample for video {want}"
            );
        }
        for want in ["vorbis", "libopus", "dca", "truehd", "pcm_s24le"] {
            assert!(
                audio.iter().any(|a| a == want),
                "no sample for audio {want}"
            );
        }
        let ext = |e: &str| files.iter().any(|f| f.ends_with(e));
        for want in [
            ".ts", ".mpg", ".mxf", ".wav", ".webm", ".ivf", ".mkv", ".mov",
        ] {
            assert!(ext(want), "no sample in {want}");
        }
        assert!(files.iter().any(|f| f == "bwf.wav"));
        for want in ["still.png", "still.tif", "still.dpx", "still.exr"] {
            assert!(files.iter().any(|f| f == want), "no sample {want}");
        }
    }

    #[test]
    fn gen_media_makes_avi_set() {
        let (name, text) = SETS.iter().find(|(n, _)| *n == "avi").expect("an avi set");
        let set = parse_set(text).unwrap_or_else(|e| panic!("{name}.toml: {e}"));
        let names: Vec<&str> = set.iter().map(|e| e.name.as_str()).collect();
        let want: Vec<&str> = AVI_FILES.iter().map(|f| f.0).collect();
        assert_eq!(names, want);
        for (file, codec, tag, size) in AVI_FILES {
            let e = set.iter().find(|e| e.name == *file).unwrap();
            assert!(e.video, "{file}");
            assert_eq!(e.video_size.as_deref(), Some(*size), "{file}");
            assert_eq!(arg_after(&e.args, "-c:v"), Some(*codec), "{file}");
            assert_eq!(arg_after(&e.args, "-vtag"), *tag, "{file}");
            assert_eq!(arg_after(&e.args, "-c:a"), Some("pcm_s16le"), "{file}");
            assert_eq!(e.track.len(), 1, "{file}: one PCM track");
            let x = e.expect.as_ref().unwrap();
            assert_eq!(x.frame_count, Some(50), "{file}");
            assert_eq!(x.frame_rate.as_deref(), Some("25/1"), "{file}");
            let cmd = build_command(e, Path::new(file));
            assert!(
                cmd.windows(2).any(|w| w == ["-map", "1:a"]),
                "{file}: {cmd:?}"
            );
        }
        let bgr = set.iter().find(|e| e.name == "avi_bgr24.avi").unwrap();
        assert_eq!(arg_after(&bgr.args, "-pix_fmt"), Some("bgr24"));
        let uyvy = set.iter().find(|e| e.name == "avi_uyvy.avi").unwrap();
        assert_eq!(arg_after(&uyvy.args, "-pix_fmt"), Some("uyvy422"));
        // The sets share one output directory.
        let mut all = Vec::new();
        for (_, t) in SETS {
            all.extend(parse_set(t).unwrap());
        }
        validate(&all).unwrap();
    }

    /// The audio track samples: per-track language, title and flags on the output streams.
    #[test]
    fn gen_media_makes_audio_track_samples() {
        let set = parse_set(include_str!("../media/audio.toml")).unwrap();
        let find = |name: &str| {
            set.iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("{name} not in audio.toml"))
        };
        let cmd = |name: &str| build_command(find(name), &Path::new("out").join(name)).join(" ");

        let two = find("audio_two_langs.mkv");
        assert_eq!(two.track.len(), 2);
        let a = cmd("audio_two_langs.mkv");
        assert!(
            a.contains("-metadata:s:a:0 language=eng -metadata:s:a:0 title=English"),
            "{a}"
        );
        assert!(a.contains("-disposition:a:0 default"), "{a}");
        assert!(
            a.contains("-metadata:s:a:1 language=fre -metadata:s:a:1 title=Francais"),
            "{a}"
        );
        assert!(a.contains("-disposition:a:1 0"), "{a}");
        // The levels differ, so the meters tell the tracks apart.
        assert_eq!(two.track[0].channels[0].level_dbfs, -20.0);
        assert_eq!(two.track[1].channels[0].level_dbfs, -30.0);
        assert_eq!(two.track[1].channels[0].freq, 440.0);

        let a = cmd("audio_untagged.mkv");
        assert!(!a.contains("-metadata:s:a:0"), "{a}");
        assert!(a.contains("-metadata:s:a:1 language=und"), "{a}");

        let a = cmd("audio_forced.mkv");
        assert!(a.contains("-disposition:a:1 forced"), "{a}");

        let mono = find("audio_mono12.mov");
        assert_eq!(mono.track.len(), 12);
        assert!(
            mono.track
                .iter()
                .all(|t| t.channels.len() == 1 && t.language.is_none())
        );
        let freqs: std::collections::BTreeSet<u64> = mono
            .track
            .iter()
            .map(|t| t.channels[0].freq as u64)
            .collect();
        assert_eq!(freqs.len(), 12, "each track has its own frequency");
        assert!(cmd("audio_mono12.mov").contains("pcm_s24le"));
        // Samples without the new fields keep their commands.
        assert!(!cmd("mono16_one_silent.mxf").contains("-disposition:a"));
    }

    /// Caption tracks come from text files made earlier in the same set, with language and
    /// disposition on the output stream.
    #[test]
    fn caption_entries_mux_text_files() {
        let set = parse_set(
            "[[file]]\nname = \"c.srt\"\nvideo = false\ncontent = \"x\"\n\
             [[file]]\nname = \"c.mkv\"\nargs = [\"-c:s\", \"srt\"]\n\
             [[file.subtitle]]\nfile = \"c.srt\"\nlanguage = \"eng\"\ndefault = true\n\
             [[file.subtitle]]\nfile = \"c.srt\"\nforced = true\n",
        )
        .unwrap();
        let a = build_command(&set[1], Path::new("out/c.mkv")).join(" ");
        let input = Path::new("out")
            .join("c.srt")
            .to_string_lossy()
            .into_owned();
        assert!(a.contains(&format!("-i {input} -i {input}")), "{a}");
        assert!(a.contains("-map 1:s -map 2:s"), "{a}");
        assert!(a.contains("-metadata:s:s:0 language=eng -disposition:s:0 default"));
        assert!(a.contains("-disposition:s:1 forced"));
        assert!(!a.contains("-metadata:s:s:1"));
        rejects(
            "[[file]]\nname = \"c.mkv\"\nargs = []\n[[file.subtitle]]\nfile = \"c.srt\"\n",
            "content file listed before it",
        );
    }

    #[test]
    fn rejects_bad_video_specs() {
        let head = "[[file]]\nname = \"a.mp4\"\nargs = []\n";
        rejects(&format!("{head}burn_in = true\n"), "needs a video_size");
        rejects(
            &format!("{head}video_size = \"200x100\"\nburn_in = true\n"),
            "at least",
        );
        rejects(&format!("{head}video_size = \"321x180\"\n"), "even sides");
        rejects(&format!("{head}video_size = \"wide\"\n"), "WxH");
        rejects(
            &format!("{head}truncate_media_data = 1.0\n"),
            "between 0 and 1",
        );
        rejects(
            &format!("{head}truncate_media_data = 0.0\n"),
            "between 0 and 1",
        );
        rejects(
            "[[file]]\nname = \"a.txt\"\nvideo = false\ncontent = \"x\"\nargs = [\"-y\"]\n",
            "content needs",
        );
        rejects(
            "[[file]]\nname = \"a.txt\"\nvideo = false\ncontent = \"\"\n",
            "content needs",
        );
        rejects(
            "[[file]]\nname = \"a.txt\"\ncontent = \"x\"\n",
            "content needs",
        );
        rejects(
            "[[file]]\nname = \"a.mp4\"\nvideo = false\nburn_in = true\nvideo_size = \"320x180\"\n[[file.track]]\nchannels = [{ freq = 100.0 }]\n",
            "picture options",
        );
        rejects(&format!("{head}[file.expect]\nbogus = 1\n"), "bogus");
        let sha = "0".repeat(64);
        let fetch = "[[file]]\nname = \"a.mov\"\nfetch = \"https://example.com/a.mov\"\n";
        rejects(fetch, "go together");
        rejects(
            &format!("[[file]]\nname = \"a.mov\"\nsha256 = \"{sha}\"\n"),
            "go together",
        );
        rejects(&format!("{fetch}sha256 = \"abc\"\n"), "64-digit");
        rejects(
            &format!(
                "[[file]]\nname = \"a.mov\"\nfetch = \"http://example.com/a.mov\"\nsha256 = \"{sha}\"\n"
            ),
            "https URL",
        );
        rejects(
            &format!("{fetch}sha256 = \"{sha}\"\nargs = [\"-y\"]\n"),
            "takes no args",
        );
        rejects(
            &format!("{fetch}sha256 = \"{sha}\"\nvideo_size = \"320x180\"\n"),
            "takes no args",
        );
        rejects(&format!("{fetch}sha256 = \"{sha}\"\n"), "names its codec");
    }

    #[test]
    fn gen_media_makes_prores_set() {
        let text = SETS.iter().find(|(n, _)| *n == "prores").unwrap().1;
        let set = parse_set(text).unwrap();
        let by = |n: &str| {
            set.iter()
                .find(|e| e.name == n)
                .unwrap_or_else(|| panic!("{n} is not in the ProRes set"))
        };
        // (file, prores_ks profile, decoded profile, decoded pix_fmt, size, interlaced, alpha)
        let flavours = [
            (
                "prores_proxy.mov",
                "0",
                "Proxy",
                "yuv422p10le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_lt.mov",
                "1",
                "LT",
                "yuv422p10le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_422.mov",
                "2",
                "Standard",
                "yuv422p10le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_hq.mov",
                "3",
                "HQ",
                "yuv422p10le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_4444.mov",
                "4",
                "4444",
                "yuv444p12le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_4444_alpha.mov",
                "4",
                "4444",
                "yuva444p12le",
                "1920x1080",
                false,
                true,
            ),
            (
                "prores_4444xq.mov",
                "5",
                "XQ",
                "yuv444p12le",
                "1920x1080",
                false,
                false,
            ),
            (
                "prores_hq_interlaced.mov",
                "3",
                "HQ",
                "yuv422p10le",
                "1920x1080",
                true,
                false,
            ),
            (
                "prores_hq_1998x1080.mov",
                "3",
                "HQ",
                "yuv422p10le",
                "1998x1080",
                false,
                false,
            ),
        ];
        assert_eq!(set.len(), flavours.len());
        for (name, ks, profile, pix_fmt, size, fields, alpha) in flavours {
            let e = by(name);
            let x = e.expect.clone().unwrap();
            assert_eq!(x.profile.as_deref(), Some(profile), "{name}");
            assert_eq!(x.pix_fmt.as_deref(), Some(pix_fmt), "{name}");
            assert_eq!(x.interlaced, Some(fields), "{name}");
            assert_eq!(x.frame_count, Some(75), "{name}");
            assert_eq!(e.video_size.as_deref(), Some(size), "{name}");
            assert_eq!(e.alpha, alpha, "{name}");
            assert!(e.burn_in, "{name}: the long test reads the frame number");
            assert!(e.duration_s > 2.0, "{name}: the long test plays 2 s");
            let a = build_command(e, Path::new(name));
            let arg = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].as_str());
            assert_eq!(arg("-c:v"), Some("prores_ks"), "{name}");
            assert_eq!(arg("-profile:v"), Some(ks), "{name}");
            assert_eq!(
                arg("-pix_fmt").unwrap().starts_with("yuva"),
                alpha,
                "{name}"
            );
            let graph = arg("-filter_complex").unwrap();
            assert_eq!(graph.contains("alphamerge"), alpha, "{name}");
            assert!(graph.ends_with("[vout]"), "{name}: {graph}");
            assert_eq!(graph.matches("[vout]").count(), 1, "{name}: {graph}");
            if fields {
                assert!(a.iter().any(|x| x == "+ildct+ilme"), "{name}");
                assert!(graph.contains("setfield=tff"), "{name}");
            }
        }
        // The odd width is the point of that file: its last 16-pixel column is partial.
        assert_ne!(by("prores_hq_1998x1080.mov").size().0 % 16, 0);
        // One output directory: no name may clash with the other sets.
        let all: Vec<Entry> = SETS
            .iter()
            .flat_map(|(_, t)| parse_set(t).unwrap())
            .collect();
        validate(&all).unwrap();
    }

    #[test]
    fn burn_in_command_uses_one_graph_and_maps_vout() {
        let e = video_entries()
            .into_iter()
            .find(|e| e.name == "h264_709.mp4")
            .unwrap();
        let a = build_command(&e, Path::new("o.mp4"));
        let graph = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(graph.starts_with("testsrc2=size=320x180:rate=25:duration=5,scale="));
        assert!(graph.contains("[vbase]") && graph.contains("overlay=0:16[vout]"));
        assert!(!a.iter().any(|x| x == "-i"), "no separate input: {a:?}");
        let map = a.iter().position(|x| x == "-map").unwrap();
        assert_eq!(a[map + 1], "[vout]");
    }

    #[test]
    fn plain_video_entry_is_one_lavfi_input() {
        let e = video_entries()
            .into_iter()
            .find(|e| e.name == "h264_untagged.mp4")
            .unwrap();
        let a = build_command(&e, Path::new("o.mp4"));
        assert!(
            a.iter()
                .any(|x| x == "testsrc2=size=320x180:rate=25:duration=5")
        );
        assert!(!a.iter().any(|x| x == "-filter_complex"));
    }

    /// A fetched file is kept only when its sha256 matches. A file:// URL keeps this offline.
    #[test]
    fn fetch_checks_the_sha256() {
        let dir = scratch("fetch");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.bin");
        std::fs::write(&src, b"abc").unwrap();
        let url = format!("file://{}", src.display());
        // sha256("abc")
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        fetch_file(&url, good, &dir.join("ok.bin")).unwrap();
        assert_eq!(std::fs::read(dir.join("ok.bin")).unwrap(), b"abc");
        let err = fetch_file(&url, &"0".repeat(64), &dir.join("bad.bin")).unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");
        let gone = format!("file://{}", dir.join("missing.bin").display());
        let err = fetch_file(&gone, good, &dir.join("none.bin")).unwrap_err();
        assert!(err.contains("download failed"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_entry_has_no_command_and_is_written_as_is() {
        let e = video_entries()
            .into_iter()
            .find(|e| e.name == "not_media.txt")
            .unwrap();
        let dir = scratch("content");
        std::fs::create_dir_all(&dir).unwrap();
        make_file(&e, Path::new("/nonexistent/ffmpeg"), &dir.join("n.txt")).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("n.txt")).unwrap(),
            e.content.unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn manifest_video(m: &Manifest, name: &str) -> VideoInfo {
        m.files[name]
            .video
            .clone()
            .unwrap_or_else(|| panic!("{name}: no video info"))
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_video_set() {
        let (dir, manifest) = media_set();
        let mut total = 0;
        for name in VIDEO_FILES {
            let len = std::fs::metadata(dir.join(name))
                .unwrap_or_else(|e| panic!("{name}: {e}"))
                .len();
            assert!(len > 0, "{name} is empty");
            total += len;
            assert!(manifest.files.contains_key(name), "{name} not in manifest");
        }
        assert!(total < 100 * 1024 * 1024, "video set is {total} bytes");
        assert!(
            std::fs::read_to_string(dir.join("not_media.txt"))
                .unwrap()
                .contains("not media")
        );
        let v = |n: &str| manifest_video(manifest, n);
        assert_eq!(v("prores_uhd.mov").width, Some(3840));
        assert_eq!(v("prores_uhd.mov").height, Some(2160));
        assert_eq!(v("prores422hq.mov").codec.as_deref(), Some("prores"));
        let alpha = v("prores4444_alpha.mov");
        assert_eq!(alpha.codec.as_deref(), Some("prores"));
        assert!(
            alpha
                .pix_fmt
                .as_deref()
                .is_some_and(|p| p.starts_with("yuva444p")),
            "{alpha:?}"
        );
        assert_eq!(v("h264.avi").codec.as_deref(), Some("h264"));
        assert_eq!(v("h264.mxf").codec.as_deref(), Some("h264"));
        for n in ["hevc10_hdr10.mkv", "hevc10_hdr10.mp4", "hevc_hlg.mov"] {
            assert_eq!(v(n).codec.as_deref(), Some("hevc"), "{n}");
            assert_eq!(v(n).pix_fmt.as_deref(), Some("yuv420p10le"), "{n}");
        }
        let cut = v("truncated.mp4");
        assert!(cut.frame_count < cut.declared_frame_count, "{cut:?}");
        assert!(cut.frame_count.unwrap() > 0, "the cut leaves some frames");
        assert!(manifest.files["not_media.txt"].video.is_none());
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_hap_notchlc_set() {
        let (dir, manifest) = media_set();
        let v = |n: &str| manifest_video(manifest, n);
        let alpha = v("hap_alpha.mov");
        assert_eq!(alpha.codec.as_deref(), Some("hap"));
        assert_eq!(alpha.pix_fmt.as_deref(), Some("rgba"), "{alpha:?}");
        assert_eq!(v("hap_q.mov").codec.as_deref(), Some("hap"));
        let notch = v("notchlc.mov");
        assert_eq!(notch.codec.as_deref(), Some("notchlc"));
        assert_eq!(notch.frame_count, Some(1));
        assert!(manifest.files["notchlc.mov"].command.is_empty());
        assert!(dir.join("notchlc.mov").is_file());
    }

    /// The matte of the alpha clip: opaque left of x = 160 + n on frame n, clear right of it.
    #[test]
    #[ignore = "long"]
    fn gen_media_alpha_matte_moves() {
        let (dir, _) = media_set();
        let file = dir.join("prores4444_alpha.mov");
        for n in [0u32, 10, 49] {
            let out = Command::new(ffmpeg_program())
                .args(["-nostdin", "-v", "error", "-i"])
                .arg(&file)
                .args(["-vf", &format!("select=eq(n\\,{n}),alphaextract")])
                .args(["-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-"])
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let a = out.stdout;
            assert_eq!(a.len(), 320 * 180);
            let edge = 160 + n as usize;
            for y in [0, 90, 179] {
                assert_eq!(
                    a[y * 320 + edge - 1],
                    255,
                    "frame {n}, row {y}, left of the edge"
                );
                assert_eq!(
                    a[y * 320 + edge],
                    0,
                    "frame {n}, row {y}, right of the edge"
                );
            }
        }
    }

    /// Decoded luma of frame `n`, as ffmpeg's gray format.
    fn decode_luma(file: &Path, n: u32, w: usize, h: usize) -> Vec<u8> {
        let out = Command::new(ffmpeg_program())
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args(["-vf", &format!("select=eq(n\\,{n})"), "-frames:v", "1"])
            .args(["-pix_fmt", "gray", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout.len(), w * h, "frame {n} of {}", file.display());
        out.stdout
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_frame_numbers() {
        let (dir, manifest) = media_set();
        for name in ["h264_709.mp4", "prores422hq.mov"] {
            let burn = manifest.files[name]
                .burn_in
                .clone()
                .unwrap_or_else(|| panic!("{name}: no burn_in"));
            assert_eq!(burn, video::burn_in_layout());
            let info = manifest_video(manifest, name);
            let (w, h) = (info.width.unwrap() as usize, info.height.unwrap() as usize);
            let last = info.frame_count.unwrap() as u32 - 1;
            for n in [0, 1, 2, 37, 99, last] {
                let luma = decode_luma(&dir.join(name), n, w, h);
                assert_eq!(video::read_bits(&luma, w), n, "{name} bits of frame {n}");
                assert_eq!(
                    video::read_digits(&luma, w),
                    Some(n),
                    "{name} digits of frame {n}"
                );
            }
        }
        for name in ["h264_untagged.mp4", "gop_30.mp4"] {
            assert!(manifest.files[name].burn_in.is_none(), "{name}");
        }
    }

    #[test]
    #[ignore = "long"]
    fn gen_media_video_manifest() {
        let (_, manifest) = media_set();
        let set = video_entries();
        for e in set.iter().filter(|e| e.video) {
            let m = &manifest.files[&e.name];
            let info = manifest_video(manifest, &e.name);
            assert_eq!(m.video_expected, e.expect, "{}", e.name);
            if let Some(want) = &e.expect {
                let bad = video::compare(want, &info);
                assert!(bad.is_empty(), "{}: {bad:?}", e.name);
            }
            assert!(
                info.frame_count.is_some_and(|n| n > 0),
                "{}: frame count",
                e.name
            );
            assert!(info.frame_rate.is_some(), "{}: frame rate", e.name);
            assert!(info.keyframe_count > 0, "{}: keyframes", e.name);
        }
        let v = |n: &str| manifest_video(manifest, n);
        assert_eq!(v("gop_30.mp4").keyframe_interval, Some(30));
        assert_eq!(v("gop_30.mp4").frame_count, Some(250));
        assert_eq!(v("h264_709.mp4").color_space.as_deref(), Some("bt709"));
        assert_eq!(v("h264_untagged.mp4").color_space, None);
        assert_eq!(
            v("h264_wrong_tags.mov").color_space.as_deref(),
            Some("bt2020nc")
        );
        assert_eq!(v("tc_df_2997.mov").timecode.as_deref(), Some("10:00:00;00"));
        assert_eq!(
            v("tc_df_2997.mov").frame_rate.as_deref(),
            Some("30000/1001")
        );
        assert_eq!(v("tc_ndf_25.mxf").reel_name.as_deref(), Some("REEL01"));
        assert!(v("vfr.mkv").vfr && !v("h264_709.mp4").vfr);
        let hdr = v("hevc10_hdr10.mp4");
        let kinds: Vec<&str> = hdr
            .side_data
            .iter()
            .filter_map(|d| d["side_data_type"].as_str())
            .collect();
        assert!(kinds.contains(&"Mastering display metadata"), "{kinds:?}");
        assert!(kinds.contains(&"Content light level metadata"), "{kinds:?}");
        assert!(v("hevc_hlg.mov").side_data.is_empty());
    }
}
