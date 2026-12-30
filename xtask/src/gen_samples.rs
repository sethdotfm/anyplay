//! `cargo xtask gen-samples`: a small codec sample matrix for hand checks in the player.
//!
//! The expected result in AnyPlay is computed from the decoder and demuxer lists in
//! `deps/versions.toml`, never stored. Encoding uses the full Homebrew FFmpeg, because the
//! pinned build has almost no encoders (see `ffmpeg_program`).

use serde::Deserialize;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const SAMPLES: &str = include_str!("../media/samples.toml");
const VERSIONS: &str = include_str!("../../deps/versions.toml");
const BUILD_DECODERS: &str = include_str!("../../crates/probe/src/decoders.txt");
const BUILD_DEMUXERS: &str = include_str!("../../crates/probe/src/demuxers.txt");
const HOMEBREW_FFMPEG: &str = "/opt/homebrew/bin/ffmpeg";
/// Larger samples are deleted and listed as skipped.
const HEAVY_BYTES: u64 = 20_000_000;
const SRT_SIDECAR: &str = "captions.srt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Family {
    Video,
    Audio,
    Still,
    Sequence,
    Captions,
    Container,
}

impl Family {
    fn label(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Still => "still",
            Self::Sequence => "sequence",
            Self::Captions => "captions",
            Self::Container => "container",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SampleSet {
    sample: Vec<Sample>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    name: String,
    family: Family,
    codec: String,
    #[serde(default)]
    decoders: Vec<String>,
    #[serde(default)]
    demuxers: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    /// Text written as the file, with no ffmpeg run.
    #[serde(default)]
    content: Option<String>,
}

fn load_samples() -> Result<Vec<Sample>, String> {
    toml::from_str::<SampleSet>(SAMPLES)
        .map(|s| s.sample)
        .map_err(|e| format!("xtask/media/samples.toml: {e}"))
}

/// The decoders and demuxers the pinned FFmpeg build turns on.
#[derive(Debug, Default)]
struct Enabled {
    decoders: BTreeSet<String>,
    demuxers: BTreeSet<String>,
}

fn parse_enabled(versions_toml: &str) -> Result<Enabled, String> {
    let doc: toml::Table = versions_toml
        .parse()
        .map_err(|e| format!("deps/versions.toml: {e}"))?;
    let ffmpeg = doc
        .get("ffmpeg")
        .and_then(toml::Value::as_table)
        .ok_or("deps/versions.toml has no [ffmpeg] table")?;
    let mut out = Enabled::default();
    for (key, value) in ffmpeg {
        // configure, configure_macos and configure_windows share one syntax.
        if !key.starts_with("configure") {
            continue;
        }
        for flag in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
        {
            if let Some(list) = flag.strip_prefix("--enable-decoder=") {
                out.decoders.extend(list.split(',').map(str::to_owned));
            } else if let Some(list) = flag.strip_prefix("--enable-demuxer=") {
                out.demuxers.extend(list.split(',').map(str::to_owned));
            }
        }
    }
    // The wide build turns on every native decoder and demuxer by default, so the lists that
    // probe keeps from the built ffprobe are the truth.
    if out.decoders.is_empty() {
        for line in BUILD_DECODERS.lines().filter(|l| !l.starts_with('#')) {
            // Columns: kind, decoder name, ffprobe codec name. A sample may name either.
            out.decoders
                .extend(line.split_whitespace().skip(1).map(str::to_owned));
        }
    }
    if out.demuxers.is_empty() {
        out.demuxers.extend(
            BUILD_DEMUXERS
                .lines()
                .filter(|l| !l.starts_with('#') && !l.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(out)
}

/// The decoders and demuxers this sample needs that the pinned build lacks. Empty means PLAYS.
fn missing(sample: &Sample, enabled: &Enabled) -> Vec<String> {
    let decoders = sample
        .decoders
        .iter()
        .filter(|d| !enabled.decoders.contains(*d))
        .map(|d| format!("decoder {d}"));
    let demuxers = sample
        .demuxers
        .iter()
        .filter(|d| !enabled.demuxers.contains(*d))
        .map(|d| format!("demuxer {d}"));
    decoders.chain(demuxers).collect()
}

fn expect_text(missing: &[String]) -> String {
    if missing.is_empty() {
        "PLAYS".into()
    } else {
        format!("NOT YET (missing {})", missing.join(", "))
    }
}

/// Encoder names from `-c`, `-c:v`, `-c:a` and `-c:s` arguments.
fn encoders_in(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for pair in args.windows(2) {
        let flag = pair[0].as_str();
        let is_codec = flag == "-c"
            || flag == "-codec"
            || flag.starts_with("-c:")
            || flag.starts_with("-codec:");
        if is_codec && pair[1] != "copy" && !out.contains(&pair[1]) {
            out.push(pair[1].clone());
        }
    }
    out
}

fn ffmpeg_program() -> String {
    if let Ok(p) = std::env::var("ANYPLAY_SAMPLE_FFMPEG") {
        return p;
    }
    if Path::new(HOMEBREW_FFMPEG).exists() {
        return HOMEBREW_FFMPEG.into();
    }
    "ffmpeg".into()
}

fn available_encoders(ffmpeg: &str) -> Result<BTreeSet<String>, String> {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()
        .map_err(|e| format!("cannot run {ffmpeg}: {e}"))?;
    let found = parse_encoders(&String::from_utf8_lossy(&out.stdout));
    if !out.status.success() || found.is_empty() {
        return Err(format!("{ffmpeg} lists no encoders ({})", out.status));
    }
    Ok(found)
}

/// Names in the output of `ffmpeg -encoders`: six flags, then the name.
fn parse_encoders(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let flags = it.next()?;
            let name = it.next()?;
            (flags.len() == 6 && flags.starts_with(['V', 'A', 'S'])).then(|| name.to_owned())
        })
        .collect()
}

/// `name[:a[:b[:c]]]` for a macro token such as `@v:320x180:25:2`.
fn macro_parts(token: &str) -> (&str, Vec<&str>) {
    let mut it = token.split(':');
    (it.next().unwrap_or(""), it.collect())
}

fn video_source(pattern: &str, p: &[&str]) -> Vec<String> {
    let size = p.first().copied().unwrap_or("640x360");
    let rate = p.get(1).copied().unwrap_or("25");
    let secs = p.get(2).copied().unwrap_or("3");
    vec![
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!("{pattern}=size={size}:rate={rate}:duration={secs}"),
    ]
}

fn expand_args(args: &[String], out_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for token in args {
        if !token.starts_with('@') {
            out.push(token.clone());
            continue;
        }
        let (name, p) = macro_parts(token);
        match name {
            "@v" => out.extend(video_source("testsrc2", &p)),
            "@bars" => out.extend(video_source("smptehdbars", &p)),
            "@a" => {
                let hz = p.first().copied().unwrap_or("1000");
                let secs = p.get(1).copied().unwrap_or("3");
                out.extend(["-f".into(), "lavfi".into(), "-i".into()]);
                out.push(format!(
                    "sine=frequency={hz}:sample_rate=48000:duration={secs}"
                ));
            }
            "@silence" => {
                let secs = p.first().copied().unwrap_or("3");
                out.extend(["-f".into(), "lavfi".into(), "-i".into()]);
                out.push(format!("anullsrc=r=48000:cl=stereo:d={secs}"));
            }
            "@srt" => {
                out.push("-i".into());
                out.push(out_dir.join(SRT_SIDECAR).display().to_string());
            }
            _ => out.push(token.clone()),
        }
    }
    out
}

/// Path of the file, or of the folder for an image sequence.
fn size_root(out_dir: &Path, name: &str) -> PathBuf {
    if name.contains('%') {
        let dir = Path::new(name).parent().unwrap_or(Path::new(""));
        return out_dir.join(dir);
    }
    out_dir.join(name)
}

fn disk_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| disk_bytes(&e.path()))
        .sum()
}

fn remove_output(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

#[derive(Debug)]
enum Status {
    Generated(u64),
    NoEncoder(Vec<String>),
    Heavy(u64),
    Failed(String),
}

fn generate_one(
    sample: &Sample,
    out_dir: &Path,
    ffmpeg: &str,
    encoders: &BTreeSet<String>,
) -> Status {
    let target = out_dir.join(&sample.name);
    if let Some(parent) = target.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return Status::Failed(format!("cannot create {}: {e}", parent.display()));
    }
    if let Some(text) = &sample.content {
        return match std::fs::write(&target, text) {
            Ok(()) => Status::Generated(text.len() as u64),
            Err(e) => Status::Failed(format!("cannot write {}: {e}", target.display())),
        };
    }
    let absent: Vec<String> = encoders_in(&sample.args)
        .into_iter()
        .filter(|e| !encoders.contains(e))
        .collect();
    if !absent.is_empty() {
        return Status::NoEncoder(absent);
    }
    let root = size_root(out_dir, &sample.name);
    remove_output(&root);
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let output = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(expand_args(&sample.args, out_dir))
        .arg(&target)
        .output();
    let output = match output {
        Ok(o) => o,
        Err(e) => return Status::Failed(format!("cannot run {ffmpeg}: {e}")),
    };
    if !output.status.success() {
        remove_output(&root);
        let err = String::from_utf8_lossy(&output.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("ffmpeg failed");
        return Status::Failed(last.trim().to_owned());
    }
    let bytes = disk_bytes(&root);
    if bytes > HEAVY_BYTES {
        remove_output(&root);
        return Status::Heavy(bytes);
    }
    Status::Generated(bytes)
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{:.0} KB", (bytes as f64 / 1000.0).max(1.0))
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

struct Row<'a> {
    sample: &'a Sample,
    status: Status,
    missing: Vec<String>,
}

fn manifest(rows: &[Row<'_>], ffmpeg_version: &str) -> String {
    let mut md = String::from("# AnyPlay codec samples\n\n");
    let _ = writeln!(
        md,
        "Made by `cargo xtask gen-samples` with {ffmpeg_version}. Each file is 5 s or shorter.\n\
         PLAYS or NOT YET is computed from the decoders and demuxers in `deps/versions.toml`.\n"
    );
    md.push_str("| File | Family | Codec and container | Size | Expected in AnyPlay |\n");
    md.push_str("| --- | --- | --- | --- | --- |\n");
    for r in rows {
        let (size, expect) = match &r.status {
            Status::Generated(b) => (human_size(*b), expect_text(&r.missing)),
            Status::NoEncoder(e) => (
                "-".into(),
                format!("skipped: no encoder ({})", e.join(", ")),
            ),
            Status::Heavy(b) => ("-".into(), format!("skipped: heavy ({})", human_size(*b))),
            Status::Failed(why) => ("-".into(), format!("failed: {why}")),
        };
        let name = if r.sample.name.contains('%') {
            format!(
                "{}/",
                Path::new(&r.sample.name)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .display()
            )
        } else {
            r.sample.name.clone()
        };
        let _ = writeln!(
            md,
            "| `{}` | {} | {} | {} | {} |",
            cell(&name),
            r.sample.family.label(),
            cell(&r.sample.codec),
            size,
            cell(&expect)
        );
    }
    md
}

/// An FFmpeg that starts but makes nothing is an error. The text samples need no FFmpeg, so they
/// do not count.
fn verdict(rows: &[Row<'_>]) -> Result<(), String> {
    let made = |r: &Row| {
        r.sample.content.is_none() && matches!(r.status, Status::Generated(_) | Status::Heavy(_))
    };
    if rows.iter().any(made) {
        Ok(())
    } else {
        Err("ffmpeg made no sample".into())
    }
}

fn ffmpeg_version(ffmpeg: &str) -> String {
    Command::new(ffmpeg)
        .arg("-version")
        .output()
        .ok()
        .and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.lines()
                .next()
                .map(|l| l.split(" Copyright").next().unwrap_or(l).to_owned())
        })
        .unwrap_or_else(|| "ffmpeg".into())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/samples");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => out_dir = it.next().ok_or("--out needs a directory")?.into(),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let samples = load_samples()?;
    let enabled = parse_enabled(VERSIONS)?;
    let ffmpeg = ffmpeg_program();
    let encoders = available_encoders(&ffmpeg)?;
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;

    let mut rows = Vec::new();
    for sample in &samples {
        let status = generate_one(sample, &out_dir, &ffmpeg, &encoders);
        let label = match &status {
            Status::Generated(b) => format!("ok       {}", human_size(*b)),
            Status::NoEncoder(e) => format!("skipped  no encoder: {}", e.join(", ")),
            Status::Heavy(b) => format!("skipped  heavy {}", human_size(*b)),
            Status::Failed(why) => format!("FAILED   {why}"),
        };
        println!("{:<34} {label}", sample.name);
        rows.push(Row {
            sample,
            status,
            missing: missing(sample, &enabled),
        });
    }

    let version = ffmpeg_version(&ffmpeg);
    let manifest_path = out_dir.join("MANIFEST.md");
    std::fs::write(&manifest_path, manifest(&rows, &version))
        .map_err(|e| format!("cannot write {}: {e}", manifest_path.display()))?;

    let count = |f: fn(&Status) -> bool| rows.iter().filter(|r| f(&r.status)).count();
    let made: Vec<&Row> = rows
        .iter()
        .filter(|r| matches!(r.status, Status::Generated(_)))
        .collect();
    let plays = made.iter().filter(|r| r.missing.is_empty()).count();
    println!(
        "\ngenerated {}, skipped no encoder {}, skipped heavy {}, failed {}; of the generated: {} PLAYS, {} NOT YET",
        made.len(),
        count(|s| matches!(s, Status::NoEncoder(_))),
        count(|s| matches!(s, Status::Heavy(_))),
        count(|s| matches!(s, Status::Failed(_))),
        plays,
        made.len() - plays,
    );
    println!("manifest: {}", manifest_path.display());
    verdict(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_toml_names_are_unique_and_families_set() {
        // `family` is a required enum, so a missing or unknown one fails the parse.
        let samples = load_samples().expect("samples.toml parses");
        assert!(!samples.is_empty());
        let mut seen = BTreeSet::new();
        for s in &samples {
            assert!(!s.name.trim().is_empty(), "empty name");
            assert!(seen.insert(s.name.clone()), "duplicate name {}", s.name);
            assert!(
                s.content.is_some() == s.args.is_empty(),
                "{} needs exactly one of args or content",
                s.name
            );
            assert!(
                !s.decoders.is_empty() && !s.demuxers.is_empty(),
                "{} lists no decoder or demuxer, so its expected result is unknown",
                s.name
            );
        }
    }

    #[test]
    fn expected_result_follows_the_pinned_build() {
        let enabled = parse_enabled(VERSIONS).expect("versions.toml parses");
        let samples = load_samples().unwrap();
        let find = |n: &str| samples.iter().find(|s| s.name == n).unwrap();
        assert!(missing(find("h264_8bit.mp4"), &enabled).is_empty());
        // The wide build has every native decoder, VP9 included.
        assert!(missing(find("vp9.webm"), &enabled).is_empty());
        let mut no_vp9 = enabled;
        no_vp9.decoders.remove("vp9");
        assert_eq!(
            missing(find("vp9.webm"), &no_vp9),
            vec!["decoder vp9".to_string()]
        );
        assert_eq!(
            missing(find("vp9.webm"), &Enabled::default()),
            ["decoder vp9", "decoder opus", "demuxer matroska"]
        );
        assert_eq!(expect_text(&[]), "PLAYS");
        assert_eq!(
            expect_text(&["decoder vp9".into()]),
            "NOT YET (missing decoder vp9)"
        );
    }

    #[test]
    fn encoder_list_skips_the_legend() {
        let text =
            "Encoders:\n V..... = Video\n ------\n V....D libx264   H.264\n A....D aac   AAC\n";
        let found = parse_encoders(text);
        assert!(found.contains("libx264") && found.contains("aac"));
        assert!(!found.contains("H.264"), "{found:?}");
        assert!(parse_encoders("dyld: Library not loaded\n").is_empty());
    }

    #[test]
    fn a_run_where_ffmpeg_makes_nothing_is_an_error() {
        let samples = load_samples().unwrap();
        let text = samples.iter().find(|s| s.content.is_some()).unwrap();
        let clip = samples.iter().find(|s| s.content.is_none()).unwrap();
        let row = |sample, status| Row {
            sample,
            status,
            missing: Vec::new(),
        };
        let mut rows = vec![
            row(text, Status::Generated(1)),
            row(clip, Status::Failed("x".into())),
            row(clip, Status::NoEncoder(vec!["x".into()])),
        ];
        assert!(verdict(&rows).is_err());
        rows.push(row(clip, Status::Generated(1)));
        assert!(verdict(&rows).is_ok());
    }

    #[test]
    fn encoders_come_from_codec_flags() {
        let args: Vec<String> = [
            "-c:v", "libx264", "-crf", "28", "-c:a", "copy", "-c:s", "srt",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(encoders_in(&args), ["libx264", "srt"]);
    }
}
