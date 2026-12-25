//! Command line: `anyplay [PATH]`, plus two flags that the long tests use.

use anyplay_ui::model::Tab;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "usage: anyplay [PATH | --camera] [--exit-after-first-frame] [--exit-after-ms N] [--screenshot FILE.ppm] [--play] [--check-play] [--release-cycles N [--play-backward]] | --version";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// The file to open at start. `None` starts in the Empty state.
    pub open: Option<PathBuf>,
    /// Exit 0 once the picture shows frame 0 of the test media, 1 if it does not in time.
    pub exit_after_first_frame: bool,
    /// Exit 0 after this many milliseconds. Tests use it to count frames of a state.
    pub exit_after_ms: Option<u64>,
    /// Save the window to this PPM file after the first frame and exit 0 (a dev aid, also for the check against the mock).
    pub screenshot: Option<PathBuf>,
    /// Plays once the picture shows, with no sound, so that `--screenshot` can catch moving meters.
    pub play: bool,
    /// Opens this tab once the file is open, so that `--screenshot` can catch it.
    pub tab: Option<Tab>,
    /// Presses Space, waits, presses Space, and exits 0 if the playhead moved and playback stopped.
    pub check_play: bool,
    /// Opens the camera at start, as OPEN CAMERA does. A path wins over it.
    pub camera: bool,
    /// Opens the file, closes it and opens it again N times through the real window, and prints
    /// a line after each close for the release test to measure (SPEC 10.3). Needs a PATH.
    pub release_cycles: Option<u32>,
    /// With `--release-cycles`: closes each file during a backward play from kept pictures.
    pub play_backward: bool,
    /// Print the version and exit 0, with no window.
    pub version: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    UnknownFlag(String),
    MissingValue(String),
    BadValue(String),
    ExtraPath(String),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::UnknownFlag(a) => write!(f, "unknown flag {a}"),
            CliError::MissingValue(a) => write!(f, "{a} needs a value"),
            CliError::BadValue(a) => write!(f, "bad value for {a}"),
            CliError::ExtraPath(a) => write!(f, "only one file can open: {a}"),
        }
    }
}

impl Cli {
    /// Any flag that only a test or a dev aid uses.
    pub fn is_test_run(&self) -> bool {
        self.exit_after_first_frame
            || self.exit_after_ms.is_some()
            || self.screenshot.is_some()
            || self.check_play
            || self.release_cycles.is_some()
    }

    /// The path from the root, as RECENT keeps it and a new window gets it. The file does not
    /// have to exist.
    pub fn with_full_path(mut self) -> Cli {
        self.open = self.open.map(|p| std::path::absolute(&p).unwrap_or(p));
        self
    }

    pub fn parse<I, S>(args: I) -> Result<Cli, CliError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let mut cli = Cli::default();
        let mut args = args.into_iter().map(Into::<OsString>::into);
        let mut only_paths = false;
        while let Some(raw) = args.next() {
            // Lossy only for a path that is not Unicode, and no flag looks like one.
            let a = raw.to_string_lossy().into_owned();
            if only_paths {
                if cli.open.is_some() {
                    return Err(CliError::ExtraPath(a));
                }
                cli.open = Some(PathBuf::from(raw));
                continue;
            }
            match a.as_str() {
                // Everything after it is a path, so a file name that starts with a dash opens.
                "--" => only_paths = true,
                "--exit-after-first-frame" => cli.exit_after_first_frame = true,
                "--check-play" => cli.check_play = true,
                "--play" => cli.play = true,
                "--play-backward" => cli.play_backward = true,
                "--camera" => cli.camera = true,
                "--version" => cli.version = true,
                "--release-cycles" => {
                    let v = args
                        .next()
                        .ok_or_else(|| CliError::MissingValue(a.clone()))?;
                    cli.release_cycles = Some(number(&v).ok_or(CliError::BadValue(a))?);
                }
                "--tab" => {
                    let v = args
                        .next()
                        .ok_or_else(|| CliError::MissingValue(a.clone()))?;
                    let tab = Tab::ALL
                        .into_iter()
                        .find(|t| v.eq_ignore_ascii_case(t.label()));
                    cli.tab = Some(tab.ok_or(CliError::BadValue(a))?);
                }
                "--screenshot" => {
                    let v = args
                        .next()
                        .ok_or_else(|| CliError::MissingValue(a.clone()))?;
                    cli.screenshot = Some(PathBuf::from(v));
                }
                "--exit-after-ms" => {
                    let v = args
                        .next()
                        .ok_or_else(|| CliError::MissingValue(a.clone()))?;
                    cli.exit_after_ms = Some(number(&v).ok_or(CliError::BadValue(a))?);
                }
                // macOS passes a process serial number to apps launched from Finder.
                s if s.starts_with("-psn_") => {}
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(CliError::UnknownFlag(a));
                }
                _ => {
                    if cli.open.is_some() {
                        return Err(CliError::ExtraPath(a));
                    }
                    cli.open = Some(PathBuf::from(raw));
                }
            }
        }
        Ok(cli)
    }
}

fn number<N: std::str::FromStr>(v: &OsString) -> Option<N> {
    v.to_str()?.parse().ok()
}
