//! NDI in the app (SPEC 5.7): where the helper program is, the source list while it shows, and
//! what one open source adds to live mode.

use anyplay_capture::{Devices, ndi};
use anyplay_ndi_client::helper::Helper;
use anyplay_ndi_client::install::PluginState as Installed;
use anyplay_ndi_client::install::{Fetch, FetchError, Plugin, Release, data_dir};
use anyplay_ndi_client::protocol::{Format, SourceInfo};
use anyplay_player::ndi::{Signal, Status};
use anyplay_stream::Dropouts;
use anyplay_ui::model::{EventData, EventKind, FaultEvent, Ndi, PluginState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Names a helper built by hand, in place of the installed one.
pub const HELPER_ENV: &str = "ANYPLAY_NDI_HELPER";

/// The answer that the helper gets for one call. The first list waits for discovery.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// Between two lists while the list is open.
const LIST_EVERY: Duration = Duration::from_secs(1);

/// What a source's picture, audio and timecode are doing now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NdiNow {
    pub status: Status,
    /// The source's time of day of the picture on screen, in seconds.
    pub timecode: Option<f64>,
}

/// One source as a picker shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct NdiSource {
    /// The full NDI name, which opens it. The id of its device entry is `ndi:` and this.
    pub name: String,
    pub host: String,
    pub source: String,
    /// Known for the open source only: discovery says neither.
    pub signal: Option<Signal>,
    pub format: Option<Format>,
}

/// Nothing is published, so nothing is downloaded: this only reads the plugin folder.
struct NoFetch;

impl Fetch for NoFetch {
    fn get(&self, _url: &str, _max: u64) -> Result<Vec<u8>, FetchError> {
        Err(FetchError("No plugin is available to install.".into()))
    }
}

fn plugin() -> Option<Plugin> {
    Some(Plugin::new(
        data_dir()?,
        Release::current()?,
        Arc::new(NoFetch),
    ))
}

/// The helper program to run, or `None` when there is no NDI plugin here.
pub fn helper_program() -> Option<PathBuf> {
    match std::env::var_os(HELPER_ENV).filter(|v| !v.is_empty()) {
        Some(path) => Some(PathBuf::from(path)).filter(|p| p.is_file()),
        None => plugin()?.helper_path(),
    }
}

/// The SETTINGS row.
pub fn plugin_view(runtime_missing: bool) -> Ndi {
    let state = if std::env::var_os(HELPER_ENV).is_some_and(|v| !v.is_empty()) {
        helper_program().map(|_| PluginState::Installed {
            version: anyplay_ndi_client::install::HELPER_VERSION.into(),
        })
    } else {
        plugin().and_then(|p| match p.state() {
            Installed::Installed { version } => Some(PluginState::Installed { version }),
            _ => None,
        })
    };
    Ndi {
        state: state.unwrap_or(PluginState::NotAvailable),
        runtime_missing,
    }
}

/// OFF in the SETTINGS row removes the installed helper.
pub fn remove_plugin() {
    if let Some(p) = plugin() {
        p.set_checked(false);
    }
}

/// The device list with these sources in place of the ones it had. The source of `keep` stays
/// when discovery does not name it, so the live bar still shows what is open.
pub fn with_sources(mut devices: Devices, sources: &[SourceInfo], keep: Option<&str>) -> Devices {
    devices.cameras.retain(|c| !ndi::is_ndi(c));
    devices
        .audio_inputs
        .retain(|a| !a.unique_id.starts_with(ndi::ID_PREFIX));
    let mut all = sources.to_vec();
    if let Some(name) = keep.and_then(|id| id.strip_prefix(ndi::ID_PREFIX))
        && !all.iter().any(|s| s.name == name)
    {
        all.push(SourceInfo {
            name: name.into(),
            url: None,
        });
    }
    ndi::merge(devices, &all)
}

#[derive(Default)]
struct Found {
    sources: Option<Vec<SourceInfo>>,
    runtime_missing: bool,
}

/// Asks the helper for the sources on a thread, for as long as this lives. The window never
/// waits: discovery takes seconds.
pub struct Discovery {
    stop: Arc<AtomicBool>,
    found: Arc<Mutex<Found>>,
}

impl Discovery {
    pub fn start(program: &Path, wake: impl Fn() + Send + 'static) -> Discovery {
        let stop = Arc::new(AtomicBool::new(false));
        let found = Arc::new(Mutex::new(Found::default()));
        let (s, f, program) = (stop.clone(), found.clone(), program.to_path_buf());
        // With no thread the list shows no sources, as with no plugin.
        let _ = std::thread::Builder::new()
            .name("anyplay-ndi-list".into())
            .spawn(move || list(&program, &s, &f, &wake));
        Discovery { stop, found }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Found> {
        self.found.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The newest list, once.
    pub fn take(&self) -> Option<Vec<SourceInfo>> {
        self.lock().sources.take()
    }

    pub fn runtime_missing(&self) -> bool {
        self.lock().runtime_missing
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // Not joined: the thread ends the helper, and that waits for it to exit.
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn list(program: &Path, stop: &AtomicBool, found: &Mutex<Found>, wake: &dyn Fn()) {
    let lock = || found.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut helper) = Helper::start(program, &[], ANSWER_WAIT) else {
        return;
    };
    if !helper.runtime() {
        lock().runtime_missing = true;
        wake();
        return;
    }
    let mut last = None;
    while !stop.load(Ordering::Relaxed) {
        let Ok(sources) = helper.list_sources(ANSWER_WAIT) else {
            return;
        };
        if last.as_ref() != Some(&sources) {
            lock().sources = Some(sources.clone());
            last = Some(sources);
            wake();
        }
        let next = Instant::now() + LIST_EVERY;
        while Instant::now() < next && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// What one open source adds to the session, across a change of its format.
#[derive(Default)]
pub struct NdiCtx {
    dropouts: Dropouts,
    lost: bool,
    /// A picture has been here, so a loss is a dropout.
    played: bool,
    pub format: Option<Format>,
    /// Why the source does not play, in plain words.
    pub error: Option<String>,
}

impl NdiCtx {
    /// The signal at `clock` on the live clock. True when it changed.
    pub fn signal(&mut self, signal: Signal, clock: f64) -> bool {
        match signal {
            Signal::NoSignal if !self.lost => {
                self.lost = true;
                if self.played {
                    self.dropouts.lost(clock);
                }
                true
            }
            Signal::Running if self.lost || !self.played => {
                self.played = true;
                if std::mem::take(&mut self.lost) && self.dropouts.current().is_some() {
                    self.dropouts.back(clock);
                }
                true
            }
            _ => false,
        }
    }

    pub fn signal_now(&self) -> Signal {
        match (self.lost, self.played) {
            (true, _) => Signal::NoSignal,
            (false, true) => Signal::Running,
            (false, false) => Signal::Connecting,
        }
    }

    /// The source gives no picture now.
    pub fn is_lost(&self) -> bool {
        self.lost
    }

    /// One NO SIGNAL for each dropout, the last one open while the source is away.
    pub fn events(&self) -> Vec<FaultEvent> {
        self.dropouts
            .ranges()
            .iter()
            .map(|&(start, end)| FaultEvent {
                kind: EventKind::StreamNoSignal,
                data: EventData::default(),
                start,
                end,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ndi_loss_after_a_picture_is_one_dropout() {
        let mut c = NdiCtx::default();
        assert!(c.signal(Signal::NoSignal, 1.0), "never there: no signal");
        assert!(c.events().is_empty());
        assert!(c.signal(Signal::Running, 2.0));
        assert!(!c.signal(Signal::Running, 3.0));
        assert!(c.signal(Signal::NoSignal, 4.0));
        assert!(!c.signal(Signal::NoSignal, 5.0));
        assert!(c.is_lost());
        assert!(c.signal(Signal::Running, 6.0));
        assert!(!c.is_lost());
        let events = c.events();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].start, events[0].end), (4.0, Some(6.0)));
    }
}
