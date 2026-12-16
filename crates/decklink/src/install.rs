//! Install and removal of the helper (ADR 0013). Nothing here runs until the operator checks
//! INSTALL DECKLINK PLUGIN, and a new `Plugin` only reads the disk.

use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The release that this AnyPlay build downloads from. Moving the helper source to its own
/// repository changes this URL and nothing else.
const RELEASE_BASE: &str = "https://github.com/sethdotfm/anyplay/releases/download";
/// The helper version that this AnyPlay build asks for. It follows the protocol major.
pub const HELPER_VERSION: &str = "1.0.0";
/// Larger than any helper. A bigger download is a wrong file.
const MAX_HELPER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SUM_BYTES: u64 = 1024;
const MANIFEST: &str = "installed.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginState {
    NotInstalled,
    Installing,
    Installed {
        version: String,
    },
    /// Plain words for the operator.
    Failed {
        reason: String,
    },
}

#[derive(Debug)]
pub struct FetchError(pub String);

/// One HTTPS GET. The real one is `HttpsFetch`; tests give their own.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, FetchError>;
}

#[cfg(feature = "https")]
pub struct HttpsFetch;

#[cfg(feature = "https")]
impl Fetch for HttpsFetch {
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, FetchError> {
        if !url.starts_with("https://") {
            return Err(FetchError("only HTTPS downloads are allowed".into()));
        }
        // Setting it twice is an error that does not matter: the first one stays. The ring
        // provider is chosen on purpose (no aws-lc build tools); rustls marks it deprecated
        // only for its missing post-quantum groups, which a download of one file does not need.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build()
            .into();
        let mut response = agent
            .get(url)
            .call()
            .map_err(|e| FetchError(e.to_string()))?;
        response
            .body_mut()
            .with_config()
            .limit(max_bytes)
            .read_to_vec()
            .map_err(|e| FetchError(e.to_string()))
    }
}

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
        format!("anyplay-decklink-{}{ext}", self.platform)
    }

    pub fn asset_url(&self) -> String {
        format!(
            "{RELEASE_BASE}/decklink-v{}/{}",
            self.version,
            self.asset_name()
        )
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
    let tail = Path::new("AnyPlay").join("plugins").join("decklink");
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

    fn installed_version(&self) -> Option<String> {
        let version = std::fs::read_to_string(self.dir.join(MANIFEST)).ok()?;
        let version = version.lines().next()?.trim().to_owned();
        let exe = self.dir.join(self.release.asset_name());
        (exe.is_file() && !version.is_empty()).then_some(version)
    }

    /// Where the helper program is, when it is installed.
    pub fn helper_path(&self) -> Option<PathBuf> {
        self.installed_version()?;
        Some(self.dir.join(self.release.asset_name()))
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
        match std::fs::remove_dir_all(&self.dir) {
            Ok(()) => self.set(PluginState::NotInstalled),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.set(PluginState::NotInstalled)
            }
            Err(e) => self.set(PluginState::Failed {
                reason: format!("The plugin could not be removed: {e}"),
            }),
        }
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
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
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
            format!("{}\n", self.release.version()),
        )?;
        let _ = std::fs::remove_dir_all(&self.dir);
        std::fs::rename(staging, &self.dir)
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

/// Lowercase hex SHA-256, the form of the published checksum file.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The first word of a `sha256sum` style line, when it is 64 hex digits. Lowercase.
fn parse_sha256(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?;
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| word.to_ascii_lowercase())
}
