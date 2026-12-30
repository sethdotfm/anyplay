//! Install and removal of the NDI helper, by the rules of the DeckLink plugin (ADR 0013):
//! nothing runs until the operator checks INSTALL NDI PLUGIN, and a new `Plugin` only reads the
//! disk. The download, the checksum file and the state are the DeckLink plugin's.
//!
//! An operator can also put a helper in the folder by hand. AnyPlay runs it, and never removes or
//! replaces it: only a file that is still the one that AnyPlay installed goes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(feature = "https")]
pub use anyplay_decklink_client::install::HttpsFetch;
pub use anyplay_decklink_client::install::{Fetch, FetchError, PluginState, sha256_hex};

/// The release that this AnyPlay build downloads from. None exists yet.
const RELEASE_BASE: &str = "https://github.com/sethdotfm/anyplay-ndi/releases/download";
/// The helper version that this AnyPlay build asks for. It follows the protocol version.
pub const HELPER_VERSION: &str = "1.1.0";
/// Larger than any helper with its NDI runtime. A bigger download is a wrong file.
const MAX_HELPER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SUM_BYTES: u64 = 1024;
/// The version, and on the next line the SHA-256 of the helper when AnyPlay installed it.
const MANIFEST: &str = "installed.txt";
const BY_HAND: &str =
    "AnyPlay did not install the plugin that is there, so AnyPlay does not change it.";

/// Which helper to download: a version and a platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    version: String,
    platform: String,
}

impl Release {
    pub fn new(version: &str, platform: &str) -> Self {
        Self {
            version: version.to_owned(),
            platform: platform.to_owned(),
        }
    }

    /// The release for this build and this OS, or `None` where no helper exists.
    pub fn current() -> Option<Self> {
        platform_asset(std::env::consts::OS, std::env::consts::ARCH)
            .map(|p| Self::new(HELPER_VERSION, p))
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn asset_name(&self) -> String {
        let ext = if self.platform.starts_with("windows") {
            ".exe"
        } else {
            ""
        };
        format!("anyplay-ndi-{}{ext}", self.platform)
    }

    pub fn asset_url(&self) -> String {
        format!("{RELEASE_BASE}/v{}/{}", self.version, self.asset_name())
    }

    /// The SHA-256 published next to the asset.
    pub fn checksum_url(&self) -> String {
        format!("{}.sha256", self.asset_url())
    }
}

/// The asset suffix for an OS and CPU, or `None` when there is no helper for them.
pub fn platform_asset(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("macos-aarch64"),
        ("windows", "x86_64") => Some("windows-x64"),
        _ => None,
    }
}

/// The per-user folder of the plugin, or `None` when the environment names no home.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_for(std::env::consts::OS, |k| std::env::var(k).ok())
}

pub fn data_dir_for(os: &str, var: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let tail = Path::new("AnyPlay").join("plugins").join("ndi");
    match os {
        "windows" => Some(var("LOCALAPPDATA")?.join(tail)),
        "macos" => Some(var("HOME")?.join("Library/Application Support").join(tail)),
        // Dev builds only.
        _ => Some(match var("XDG_DATA_HOME") {
            Some(s) => s.join(tail),
            None => var("HOME")?.join(".local/share").join(tail),
        }),
    }
}

/// The plugin on this machine. Cheap to share: the state sits behind a lock, so a thread can
/// install while the UI reads it.
pub struct Plugin {
    dir: PathBuf,
    release: Release,
    fetch: Arc<dyn Fetch>,
    state: Mutex<PluginState>,
}

impl Plugin {
    /// Reads the disk and nothing else. It never downloads.
    pub fn new(dir: PathBuf, release: Release, fetch: Arc<dyn Fetch>) -> Self {
        let plugin = Self {
            dir,
            release,
            fetch,
            state: Mutex::new(PluginState::NotInstalled),
        };
        plugin.refresh();
        plugin
    }

    pub fn state(&self) -> PluginState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(PluginState::NotInstalled)
    }

    fn set(&self, s: PluginState) {
        if let Ok(mut state) = self.state.lock() {
            *state = s;
        }
    }

    /// Reads the folder again. A running install and a failure stay as they are.
    pub fn refresh(&self) {
        if matches!(
            self.state(),
            PluginState::Installing | PluginState::Failed { .. }
        ) {
            return;
        }
        self.set(match self.installed_version() {
            Some(version) => PluginState::Installed { version },
            None => PluginState::NotInstalled,
        });
    }

    fn exe(&self) -> PathBuf {
        self.dir.join(self.release.asset_name())
    }

    /// Line `n` of the manifest, when it says something.
    fn manifest(&self, n: usize) -> Option<String> {
        let text = std::fs::read_to_string(self.dir.join(MANIFEST)).ok()?;
        let line = text.lines().nth(n)?.trim().to_owned();
        (!line.is_empty()).then_some(line)
    }

    /// Empty for a helper that was put there by hand with no version.
    fn installed_version(&self) -> Option<String> {
        self.exe()
            .is_file()
            .then(|| self.manifest(0).unwrap_or_default())
    }

    /// Where the helper program is, when it is installed.
    pub fn helper_path(&self) -> Option<PathBuf> {
        Some(self.exe()).filter(|p| p.is_file())
    }

    /// True for a helper that AnyPlay did not install. It reads no more than the manifest, so the
    /// settings can ask for each frame. A removal also compares the file.
    pub fn by_hand(&self) -> bool {
        self.helper_path().is_some() && self.manifest(1).is_none()
    }

    /// True when there is no helper, or the one that AnyPlay installed.
    fn may_change(&self) -> std::io::Result<bool> {
        match std::fs::read(self.exe()) {
            Ok(body) => Ok(self.manifest(1) == Some(sha256_hex(&body))),
            Err(_) if !self.exe().exists() => Ok(true),
            Err(e) => Err(e),
        }
    }

    /// The box in the settings. Checked installs, unchecked removes. Blocks until it is done, so
    /// call it from a worker thread.
    pub fn set_checked(&self, checked: bool) {
        if !checked {
            self.remove();
        } else if matches!(
            self.state(),
            PluginState::Installed { .. } | PluginState::Installing
        ) {
            // Already there or on its way.
        } else {
            self.install();
        }
    }

    fn remove(&self) {
        self.set(match self.remove_files() {
            Ok(true) => PluginState::NotInstalled,
            Ok(false) => PluginState::Failed {
                reason: BY_HAND.into(),
            },
            Err(e) => PluginState::Failed {
                reason: format!("The plugin could not be removed: {e}"),
            },
        });
    }

    /// Removes what AnyPlay installed and nothing else in the folder. False when the helper is
    /// not from AnyPlay.
    fn remove_files(&self) -> std::io::Result<bool> {
        if !self.may_change()? {
            return Ok(false);
        }
        for path in [self.exe(), self.dir.join(MANIFEST)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        // It stays when it has other files.
        let _ = std::fs::remove_dir(&self.dir);
        Ok(true)
    }

    fn install(&self) {
        self.set(PluginState::Installing);
        match self.download_and_place() {
            Ok(()) => self.set(PluginState::Installed {
                version: self.release.version().to_owned(),
            }),
            Err(reason) => self.set(PluginState::Failed { reason }),
        }
    }

    fn download_and_place(&self) -> Result<(), String> {
        if !self
            .may_change()
            .map_err(|e| format!("The plugin could not be read: {e}"))?
        {
            return Err(BY_HAND.into());
        }
        let sum_text = self
            .fetch
            .get(&self.release.checksum_url(), MAX_SUM_BYTES)
            .map_err(|e| format!("The download failed: {}", e.0))?;
        let published = parse_sha256(&String::from_utf8_lossy(&sum_text))
            .ok_or("The published checksum is not a SHA-256 value.")?;
        let body = self
            .fetch
            .get(&self.release.asset_url(), MAX_HELPER_BYTES)
            .map_err(|e| format!("The download failed: {}", e.0))?;
        if sha256_hex(&body) != published {
            return Err("The checksum of the download is wrong. Nothing was installed.".into());
        }
        // Build in a sibling folder, then rename, so a half install never sits under the real name.
        let staging = staging_dir(&self.dir);
        let result = self.place(&staging, &body);
        let _ = std::fs::remove_dir_all(&staging);
        if result.is_err() {
            // Remove an empty plugins folder that this install created.
            if let Some(parent) = self.dir.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
        result.map_err(|e| format!("The plugin could not be written: {e}"))
    }

    fn place(&self, staging: &Path, body: &[u8]) -> std::io::Result<()> {
        let _ = std::fs::remove_dir_all(staging);
        std::fs::create_dir_all(staging)?;
        let exe = staging.join(self.release.asset_name());
        std::fs::write(&exe, body)?;
        make_executable(&exe)?;
        std::fs::write(
            staging.join(MANIFEST),
            format!("{}\n{}\n", self.release.version(), sha256_hex(body)),
        )?;
        std::fs::create_dir_all(&self.dir)?;
        // The helper is the last one, so what runs is always whole and known.
        std::fs::rename(staging.join(MANIFEST), self.dir.join(MANIFEST))?;
        std::fs::rename(exe, self.exe())
    }
}

fn staging_dir(dir: &Path) -> PathBuf {
    let mut name: OsString = dir.file_name().unwrap_or_default().to_owned();
    name.push(".partial");
    dir.with_file_name(name)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// The first word of a `sha256sum` style line, when it is 64 hex digits. Lowercase.
fn parse_sha256(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?;
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| word.to_ascii_lowercase())
}
