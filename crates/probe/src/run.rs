use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyplay_jobs::{CancelToken, JobSpec, run_job};

use crate::{MediaInfo, ParseError, parse_ffprobe};

/// SPEC 4.1: the header probe stops after this long.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(5);
/// Bytes. A tag, such as song words, is one line of the JSON.
const HEADER_MAX_LINE: usize = 16 * 1024 * 1024;
/// SPEC 4.1: how much of the file ffprobe may read to find the streams.
pub const PROBESIZE: &str = "5M";
pub const ANALYZE_DURATION_US: &str = "1M";

pub const FFPROBE_ENV: &str = "ANYPLAY_FFPROBE";
/// Folder beside the executable that holds the DLLs and the tools in the Windows package.
pub const RUNTIME_DIR: &str = "runtime";

#[derive(Debug, Clone, PartialEq)]
pub enum ProbeError {
    /// No ffprobe where the lookup order puts one. `tried` lists what was checked.
    ToolNotFound {
        tried: Vec<PathBuf>,
    },
    /// A path from the setting or the environment is not a file.
    ToolMissing(PathBuf),
    FileNotFound(PathBuf),
    Spawn(String),
    Timeout(Duration),
    Cancelled,
    /// ffprobe ran and said no. `stderr` is its last line.
    Failed {
        code: Option<i32>,
        stderr: Option<String>,
    },
    Parse(ParseError),
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProbeError::ToolNotFound { tried } => {
                write!(f, "ffprobe not found (looked in {} places)", tried.len())
            }
            ProbeError::ToolMissing(p) => write!(f, "ffprobe not found at {}", p.display()),
            ProbeError::FileNotFound(p) => write!(f, "file not found: {}", p.display()),
            ProbeError::Spawn(e) => write!(f, "cannot start ffprobe: {e}"),
            ProbeError::Timeout(d) => write!(f, "ffprobe took longer than {} s", d.as_secs_f32()),
            ProbeError::Cancelled => write!(f, "probe cancelled"),
            ProbeError::Failed { code, stderr } => write!(
                f,
                "ffprobe failed (exit {}){}",
                code.map_or("none".into(), |c| c.to_string()),
                stderr
                    .as_deref()
                    .map(|s| format!(": {s}"))
                    .unwrap_or_default()
            ),
            ProbeError::Parse(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// Where to look for ffprobe. The fields are inputs so that the order can be tested.
#[derive(Debug, Clone, Default)]
pub struct ToolSearch {
    /// The setting from the settings file.
    pub setting: Option<PathBuf>,
    /// `ANYPLAY_FFPROBE`.
    pub env: Option<OsString>,
    /// Directory of the running executable: the packaged layout.
    pub exe_dir: Option<PathBuf>,
    /// `target/deps/<platform>` of a dev checkout.
    pub deps_dir: Option<PathBuf>,
    /// The `PATH` variable.
    pub path_var: Option<OsString>,
}

fn exe_name() -> String {
    format!("ffprobe{}", std::env::consts::EXE_SUFFIX)
}

/// Directory name that `cargo xtask deps` uses for this machine.
fn platform_dir() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("windows", "x86_64") => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        _ => None,
    }
}

impl ToolSearch {
    /// The search for the running process.
    pub fn from_process(setting: Option<PathBuf>) -> Self {
        let deps_dir = platform_dir().map(|p| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/deps")
                .join(p)
        });
        Self {
            setting,
            env: std::env::var_os(FFPROBE_ENV).filter(|v| !v.is_empty()),
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf)),
            deps_dir,
            path_var: std::env::var_os("PATH"),
        }
    }

    /// Order: setting, environment, `runtime` beside the executable, next to the executable,
    /// `target/deps`, `PATH`. The shared lookup for ffprobe; ffmpeg is taken from beside it.
    /// A setting or variable that points at no file is an error, not a reason to look further.
    pub fn locate(&self) -> Result<PathBuf, ProbeError> {
        let explicit = self
            .setting
            .as_deref()
            .or(self.env.as_deref().map(Path::new));
        if let Some(explicit) = explicit {
            return if explicit.is_file() {
                Ok(explicit.to_path_buf())
            } else {
                Err(ProbeError::ToolMissing(explicit.to_path_buf()))
            };
        }
        let name = exe_name();
        let mut tried = Vec::new();
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(d) = &self.exe_dir {
            // The Windows package keeps the tools with their DLLs in `runtime\`.
            candidates.push(d.join(RUNTIME_DIR).join(&name));
            candidates.push(d.join(&name));
        }
        if let Some(d) = &self.deps_dir {
            candidates.push(d.join("bin").join(&name));
            candidates.push(d.join(&name));
        }
        if let Some(p) = &self.path_var {
            candidates.extend(std::env::split_paths(p).map(|d| d.join(&name)));
        }
        for c in candidates {
            if c.is_file() {
                return Ok(c);
            }
            tried.push(c);
        }
        Err(ProbeError::ToolNotFound { tried })
    }
}

pub fn locate_ffprobe(setting: Option<PathBuf>) -> Result<PathBuf, ProbeError> {
    ToolSearch::from_process(setting).locate()
}

/// The header probe of SPEC 4.1 with the 5 second timeout.
pub fn probe_header(ffprobe: &Path, file: &Path) -> Result<MediaInfo, ProbeError> {
    probe_header_with(ffprobe, file, HEADER_TIMEOUT, &CancelToken::new())
}

/// Reads the headers only. A missing file is answered here so that the common mistake does not
/// cost a process start. `-i` keeps a path that starts with `-` from being read as an option.
pub fn probe_header_with(
    ffprobe: &Path,
    file: &Path,
    timeout: Duration,
    cancel: &CancelToken,
) -> Result<MediaInfo, ProbeError> {
    if !file.exists() {
        return Err(ProbeError::FileNotFound(file.to_path_buf()));
    }
    let mut args: Vec<OsString> = [
        "-v",
        "error",
        "-probesize",
        PROBESIZE,
        "-analyzeduration",
        ANALYZE_DURATION_US,
        "-show_format",
        "-show_streams",
        "-show_chapters",
        "-of",
        "json",
        "-i",
    ]
    .map(OsString::from)
    .into();
    args.push(file.as_os_str().to_owned());
    let spec = JobSpec::new(ffprobe, args)
        .timeout(timeout)
        .max_line(HEADER_MAX_LINE);
    let mut json = String::new();
    let result = run_job(&spec, cancel, |line| {
        json.push_str(line);
        json.push('\n');
    })
    .map_err(|e| ProbeError::Spawn(e.to_string()))?;
    if result.timed_out {
        return Err(ProbeError::Timeout(timeout));
    }
    if result.cancelled {
        return Err(ProbeError::Cancelled);
    }
    if !result.status.success() {
        return Err(ProbeError::Failed {
            code: result.status.code(),
            stderr: result.last_stderr,
        });
    }
    parse_ffprobe(&json).map_err(ProbeError::Parse)
}
