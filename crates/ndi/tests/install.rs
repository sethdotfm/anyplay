//! Install and removal of the NDI helper: the same rules as the DeckLink plugin (ADR 0013).

use anyplay_ndi_client::install::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const BODY: &[u8] = b"pretend this is the helper program";

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Default)]
struct Fake {
    files: Mutex<HashMap<String, Vec<u8>>>,
    calls: AtomicUsize,
    urls: Mutex<Vec<String>>,
    limits: Mutex<Vec<u64>>,
}

impl Fetch for Fake {
    fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.limits.lock().unwrap().push(max);
        self.urls.lock().unwrap().push(url.to_owned());
        self.files
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| FetchError("not found".into()))
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("anyplay-ndi-install-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn release(body: &[u8], published_sum: &str) -> (Arc<Fake>, Release) {
    let release = Release::new("1.2.3", "macos-aarch64");
    let fake = Arc::new(Fake::default());
    fake.files
        .lock()
        .unwrap()
        .insert(release.asset_url(), body.to_vec());
    fake.files.lock().unwrap().insert(
        release.checksum_url(),
        format!("{published_sum}  {}\n", release.asset_name()).into_bytes(),
    );
    (fake, release)
}

fn plugin(dir: &Scratch, fake: &Arc<Fake>, release: Release) -> Plugin {
    Plugin::new(dir.0.join("ndi"), release, fake.clone())
}

#[test]
fn ndi_install_downloads_nothing_until_the_box_is_checked() {
    let dir = Scratch::new("nothing");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    assert_eq!(p.state(), PluginState::NotInstalled);
    p.refresh();
    let _ = p.helper_path();
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    assert!(!dir.0.exists(), "reading the state made a folder");
    p.set_checked(false);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn ndi_install_checks_the_sha256_before_it_installs() {
    let dir = Scratch::new("ok");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release.clone());
    p.set_checked(true);
    assert_eq!(
        p.state(),
        PluginState::Installed {
            version: "1.2.3".into()
        }
    );
    let path = p.helper_path().expect("installed");
    assert_eq!(std::fs::read(&path).unwrap(), BODY);
    assert!(
        fake.urls
            .lock()
            .unwrap()
            .iter()
            .all(|u| u.starts_with("https://"))
    );
    assert_eq!(
        release.asset_url(),
        "https://github.com/sethdotfm/anyplay-ndi/releases/download/v1.2.3/anyplay-ndi-macos-aarch64"
    );
    assert_eq!(
        release.checksum_url(),
        format!("{}.sha256", release.asset_url())
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o111,
            0o111
        );
    }
    // A new Plugin on the same folder sees the install, with no download.
    let (fake2, release2) = release_with_no_files();
    let again = plugin(&dir, &fake2, release2);
    again.refresh();
    assert_eq!(again.state(), p.state());
    assert_eq!(fake2.calls.load(Ordering::SeqCst), 0);
}

fn release_with_no_files() -> (Arc<Fake>, Release) {
    (
        Arc::new(Fake::default()),
        Release::new("1.2.3", "macos-aarch64"),
    )
}

#[test]
fn ndi_install_fails_on_a_checksum_mismatch_and_leaves_nothing() {
    let dir = Scratch::new("bad");
    let (fake, release) = release(BODY, &hex(b"some other file"));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    match p.state() {
        PluginState::Failed { reason } => assert!(reason.contains("checksum"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert!(p.helper_path().is_none());
    assert!(!dir.0.join("ndi").exists(), "files left behind");
    let leftovers: Vec<_> = std::fs::read_dir(&dir.0)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn ndi_install_fails_in_plain_words_when_the_download_fails() {
    let dir = Scratch::new("net");
    let fake = Arc::new(Fake::default());
    let p = plugin(&dir, &fake, Release::new("1.2.3", "macos-aarch64"));
    p.set_checked(true);
    match p.state() {
        PluginState::Failed { reason } => assert!(reason.contains("download"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert!(!dir.0.exists());
}

#[test]
fn ndi_install_refuses_a_checksum_file_that_is_not_a_sha256() {
    let dir = Scratch::new("junk");
    let (fake, release) = release(BODY, "not-hex");
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    assert!(matches!(p.state(), PluginState::Failed { .. }));
    assert!(!dir.0.exists());
}

#[test]
fn ndi_install_refuses_a_download_that_is_not_https() {
    assert!(
        Release::new("1.2.3", "macos-aarch64")
            .asset_url()
            .starts_with("https://github.com/")
    );
    let err = HttpsFetch.get("http://example.com/x", 10).unwrap_err();
    assert!(err.0.contains("HTTPS"), "{}", err.0);
}

#[test]
fn ndi_uncheck_removes_the_helper() {
    let dir = Scratch::new("remove");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    assert!(p.helper_path().is_some());
    p.set_checked(false);
    assert_eq!(p.state(), PluginState::NotInstalled);
    assert!(p.helper_path().is_none());
    assert!(!dir.0.join("ndi").exists());
    // Removing again is not an error.
    p.set_checked(false);
    assert_eq!(p.state(), PluginState::NotInstalled);
}

#[test]
fn the_ndi_helper_version_follows_the_protocol() {
    let v = anyplay_ndi_client::protocol::PROTOCOL_VERSION;
    assert!(HELPER_VERSION.starts_with(&format!("{}.{}.", v.major, v.minor)));
}

/// A helper in the plugin folder that AnyPlay did not put there.
fn put_by_hand(dir: &Scratch, release: &Release, manifest: Option<&str>) -> PathBuf {
    let folder = dir.0.join("ndi");
    std::fs::create_dir_all(&folder).unwrap();
    let exe = folder.join(release.asset_name());
    std::fs::write(&exe, b"built by hand").unwrap();
    if let Some(text) = manifest {
        std::fs::write(folder.join("installed.txt"), text).unwrap();
    }
    exe
}

#[test]
fn an_ndi_helper_put_there_by_hand_runs_and_is_never_removed_or_replaced() {
    for (n, manifest, version) in [(0, None, ""), (1, Some("0.9 test\n"), "0.9 test")] {
        let dir = Scratch::new(&format!("hand{n}"));
        let (fake, release) = release(BODY, &hex(BODY));
        let exe = put_by_hand(&dir, &release, manifest);
        let p = plugin(&dir, &fake, release);
        let installed = PluginState::Installed {
            version: version.into(),
        };
        assert_eq!(p.state(), installed);
        assert_eq!(p.helper_path().as_ref(), Some(&exe));
        assert!(p.by_hand());
        p.set_checked(true);
        p.set_checked(false);
        match p.state() {
            PluginState::Failed { reason } => assert!(reason.contains("did not install")),
            other => panic!("{other:?}"),
        }
        // The state is now a failure, and an install must not write over it either.
        p.set_checked(true);
        assert!(matches!(p.state(), PluginState::Failed { .. }));
        assert_eq!(std::fs::read(&exe).unwrap(), b"built by hand");
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn an_ndi_helper_that_replaced_the_installed_one_is_not_removed() {
    let dir = Scratch::new("swapped");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    assert!(!p.by_hand());
    let exe = p.helper_path().unwrap();
    std::fs::write(&exe, b"built by hand").unwrap();
    p.set_checked(false);
    assert!(matches!(p.state(), PluginState::Failed { .. }));
    assert_eq!(std::fs::read(&exe).unwrap(), b"built by hand");
}

#[test]
fn ndi_uncheck_keeps_the_other_files_of_the_folder() {
    let dir = Scratch::new("others");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    let other = dir.0.join("ndi").join("notes.txt");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, "keep").unwrap();
    p.set_checked(true);
    assert!(matches!(p.state(), PluginState::Installed { .. }));
    p.set_checked(false);
    assert_eq!(p.state(), PluginState::NotInstalled);
    assert!(p.helper_path().is_none());
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
}

#[test]
fn ndi_damaged_install_counts_as_not_installed() {
    let dir = Scratch::new("damaged");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    std::fs::remove_file(p.helper_path().unwrap()).unwrap();
    p.refresh();
    assert_eq!(p.state(), PluginState::NotInstalled);
}

#[test]
fn ndi_data_folder_follows_the_platform() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    let mac = data_dir_for("macos", env(&[("HOME", "/Users/op")])).unwrap();
    assert_eq!(
        mac,
        PathBuf::from("/Users/op/Library/Application Support/AnyPlay/plugins/ndi")
    );
    let win = data_dir_for(
        "windows",
        env(&[("LOCALAPPDATA", r"C:\Users\op\AppData\Local")]),
    )
    .unwrap();
    assert!(win.ends_with("AnyPlay/plugins/ndi") || win.ends_with(r"AnyPlay\plugins\ndi"));
    assert_eq!(data_dir_for("macos", env(&[("HOME", "")])), None);
    assert_eq!(platform_asset("macos", "aarch64"), Some("macos-aarch64"));
    assert_eq!(platform_asset("windows", "x86_64"), Some("windows-x64"));
    assert_eq!(platform_asset("linux", "x86_64"), None);
}

#[test]
fn ndi_install_that_is_already_there_downloads_nothing() {
    let dir = Scratch::new("twice");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    p.set_checked(true);
    assert_eq!(
        fake.calls.load(Ordering::SeqCst),
        2,
        "one checksum and one helper"
    );
}

#[test]
fn ndi_install_can_be_tried_again_after_a_failure() {
    let dir = Scratch::new("again");
    let (fake, release) = release(BODY, &hex(BODY));
    let body = fake.files.lock().unwrap().remove(&release.asset_url());
    let p = plugin(&dir, &fake, release.clone());
    p.set_checked(true);
    assert!(matches!(p.state(), PluginState::Failed { .. }));
    p.refresh();
    assert!(
        matches!(p.state(), PluginState::Failed { .. }),
        "the reason stays until the operator acts"
    );
    fake.files
        .lock()
        .unwrap()
        .insert(release.asset_url(), body.unwrap());
    p.set_checked(true);
    assert!(matches!(p.state(), PluginState::Installed { .. }));
}

#[test]
fn ndi_install_replaces_a_damaged_one() {
    let dir = Scratch::new("replace");
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    std::fs::remove_file(p.helper_path().unwrap()).unwrap();
    p.refresh();
    p.set_checked(true);
    assert_eq!(
        p.state(),
        PluginState::Installed {
            version: "1.2.3".into()
        }
    );
    assert_eq!(std::fs::read(p.helper_path().unwrap()).unwrap(), BODY);
}

#[test]
fn ndi_install_that_cannot_write_says_so() {
    let dir = Scratch::new("nowrite");
    // A file sits where the plugins folder must go.
    std::fs::write(&dir.0, "x").unwrap();
    let (fake, release) = release(BODY, &hex(BODY));
    let p = plugin(&dir, &fake, release);
    p.set_checked(true);
    let state = p.state();
    let _ = std::fs::remove_file(&dir.0);
    match state {
        PluginState::Failed { reason } => assert!(reason.contains("written"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ndi_downloads_have_a_size_limit() {
    let dir = Scratch::new("limits");
    let (fake, release) = release(BODY, &hex(BODY));
    plugin(&dir, &fake, release).set_checked(true);
    let limits = fake.limits.lock().unwrap().clone();
    assert!(
        matches!(limits[..], [sum, helper] if sum <= 4096 && helper <= 64 << 20),
        "{limits:?}"
    );
}

#[test]
fn ndi_windows_asset_is_a_program_file() {
    let release = Release::new("1.2.3", "windows-x64");
    assert_eq!(release.asset_name(), "anyplay-ndi-windows-x64.exe");
    assert!(
        release
            .asset_url()
            .ends_with("/anyplay-ndi-windows-x64.exe")
    );
}
