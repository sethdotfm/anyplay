//! Windows that save the settings in the same moment.

use anyplay_app::live::Memory;
use anyplay_app::settings::{Persist, Settings, Store};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const WINDOWS: usize = 4;

fn millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One window: a child of the test below, because each window is a process.
#[test]
#[ignore = "child of recent_keeps_the_files_of_windows_that_open_together"]
fn window() {
    let Ok(path) = std::env::var("ANYPLAY_TEST_SETTINGS") else {
        return;
    };
    let file = std::env::var("ANYPLAY_TEST_FILE").unwrap();
    let start: u128 = std::env::var("ANYPLAY_TEST_START")
        .unwrap()
        .parse()
        .unwrap();
    let (mut p, _) = Persist::new(Some(Store::new(path.into())));
    while millis() < start {
        std::hint::spin_loop();
    }
    p.file_opened(file.as_ref(), &Memory::default());
}

#[test]
fn recent_keeps_the_files_of_windows_that_open_together() {
    let dir = folder("race");
    let mut lost = Vec::new();
    for round in 0..10 {
        let path = dir.join(format!("settings-{round}.json"));
        Store::new(path.clone())
            .save(&Settings::default(), &Memory::default())
            .unwrap();
        let start = millis() + 300;
        let children: Vec<_> = (0..WINDOWS)
            .map(|i| {
                Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "window", "--ignored", "-q"])
                    .env("ANYPLAY_TEST_SETTINGS", &path)
                    .env("ANYPLAY_TEST_FILE", format!("clip-{i}.mov"))
                    .env("ANYPLAY_TEST_START", start.to_string())
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut c in children {
            assert!(c.wait().unwrap().success());
        }
        let kept = Store::new(path).load().0.recent_files.len();
        if kept != WINDOWS {
            lost.push((round, WINDOWS - kept));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(lost.is_empty(), "(round, files lost from RECENT): {lost:?}");
}

/// Another window that hangs in its save must not stop this one, and the save still happens.
#[test]
fn a_save_waits_only_a_moment_for_another_window() {
    let dir = folder("held");
    let path = dir.join("settings.json");
    let held = std::fs::File::create(dir.join("settings.json.lock")).unwrap();
    held.try_lock().unwrap();
    let (mut p, _) = Persist::new(Some(Store::new(path.clone())));
    let start = Instant::now();
    p.file_opened("clip.mov".as_ref(), &Memory::default());
    let took = start.elapsed();
    assert_eq!(Store::new(path.clone()).load().0.recent_files, ["clip.mov"]);
    assert!(took >= Duration::from_millis(400), "no wait: {took:?}");
    assert!(took < Duration::from_secs(2), "{took:?}");
    drop(held);
    // The file that a crashed window left holds no lock.
    let start = Instant::now();
    p.file_opened("next.mov".as_ref(), &Memory::default());
    assert!(start.elapsed() < Duration::from_millis(400));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder that takes no lock file, as one with no right to make files or a drive with no locks.
#[test]
fn a_save_goes_on_where_no_lock_can_be_made() {
    let dir = folder("nolock");
    let path = dir.join("settings.json");
    std::fs::create_dir(dir.join("settings.json.lock")).unwrap();
    let (mut p, _) = Persist::new(Some(Store::new(path.clone())));
    p.file_opened("clip.mov".as_ref(), &Memory::default());
    assert!(!p.take_save_failed());
    assert_eq!(Store::new(path).load().0.recent_files, ["clip.mov"]);
    let _ = std::fs::remove_dir_all(&dir);
}
