//! The window model and the shortcuts (SPEC 4.3, 7.3, 7.12): Cmd+W, Cmd+N, Cmd+, Cmd+/ and Cmd+Q.

mod common;

#[allow(dead_code)]
#[path = "../../../xtask/src/proc_stats.rs"]
mod proc_stats;

use anyplay_app::ipc::Registry;
use anyplay_app::keys::{self, Binding, CMD};
use anyplay_ui::action::Action;
use eframe::egui::Key;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn find(key: Key) -> Vec<Binding> {
    keys::table()
        .into_iter()
        .filter(|(k, m, _)| *k == key && m.command && !m.shift)
        .map(|(_, _, b)| b)
        .collect()
}

#[test]
fn cmd_w_closes_the_window_not_the_file() {
    assert_eq!(find(Key::W), [Binding::Action(Action::Exit)]);
    // No key closes only the file: CLOSE on the top bar does that.
    assert!(
        !keys::table()
            .iter()
            .any(|(_, _, b)| *b == Binding::Action(Action::Close))
    );
}

#[test]
fn cmd_n_spawns_a_new_window() {
    assert_eq!(find(Key::N), [Binding::Action(Action::NewWindow)]);
    // The new window is the same program with no arguments, detached like the file window.
    let cmd = anyplay_app::spawn::empty_command(Path::new("/opt/anyplay/anyplay"));
    assert_eq!(cmd.get_program(), "/opt/anyplay/anyplay");
    assert_eq!(cmd.get_args().count(), 0);
}

#[test]
fn cmd_comma_opens_the_settings() {
    assert_eq!(find(Key::Comma), [Binding::Action(Action::OpenSettings)]);
}

#[test]
fn cmd_slash_opens_the_shortcuts_panel() {
    assert_eq!(find(Key::Slash), [Binding::Action(Action::ToggleShortcuts)]);
}

#[test]
fn cmd_q_is_close_all_windows() {
    assert_eq!(find(Key::Q), [Binding::Action(Action::QuitAll)]);
}

#[test]
fn shortcuts_panel_lists_every_bound_key() {
    let table = keys::table();
    let rows = keys::shortcut_rows();
    assert_eq!(rows.len(), table.len(), "one row for each entry");
    for ((key, mods, _), row) in table.iter().zip(&rows) {
        assert_eq!(row.keys, keys::key_text(*key, *mods));
        assert!(!row.what.is_empty(), "{key:?} has no description");
        assert!(
            !row.keys.is_empty() && !row.keys.ends_with('+'),
            "{key:?} has no name: {:?}",
            row.keys
        );
    }
    // Two keys never show the same text, so a row names one key.
    let mut names: Vec<_> = rows.iter().map(|r| r.keys.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), rows.len());
    // Cmd+Ctrl+F is macOS only: on Windows it would read Ctrl+F, a key that does nothing.
    assert_eq!(
        rows.iter()
            .any(|r| r.what == anyplay_ui::labels::FULLSCREEN && r.keys.ends_with("+F")),
        cfg!(target_os = "macos")
    );
    // The keys of this ticket are in the list.
    let modifier = anyplay_ui::labels::modifier();
    for (what, keys_text) in [
        (anyplay_ui::labels::CLOSE_WINDOW, format!("{modifier}+W")),
        (anyplay_ui::labels::NEW_WINDOW, format!("{modifier}+N")),
        (
            anyplay_ui::labels::CLOSE_ALL_WINDOWS,
            format!("{modifier}+Q"),
        ),
        (anyplay_ui::labels::SETTINGS, format!("{modifier}+,")),
        (anyplay_ui::labels::SHORTCUTS, format!("{modifier}+/")),
        (anyplay_ui::labels::HELP, "F1".to_owned()),
        (anyplay_ui::labels::PAUSE_OR_PLAY, "Space".to_owned()),
        (anyplay_ui::labels::PAUSE, "K".to_owned()),
        // Keys that a panel reads are listed too.
        (anyplay_ui::labels::SAFE_FRAMES, "G".to_owned()),
        (anyplay_ui::labels::SCOPES_OVERLAY, "S".to_owned()),
        (anyplay_ui::labels::GO_TO_FIRST_FRAME, "0".to_owned()),
        (anyplay_ui::labels::RESET_ZOOM, "Shift+0".to_owned()),
        (anyplay_ui::labels::jump_key(30).as_str(), "3".to_owned()),
    ] {
        assert!(
            rows.iter().any(|r| r.what == what && r.keys == keys_text),
            "{what} {keys_text} missing: {rows:?}"
        );
    }
}

/// The modifier is the command key of this OS, so the Cmd keys read Ctrl on Windows.
#[test]
fn key_text_names_the_modifier_of_this_os() {
    let text = keys::key_text(Key::W, CMD);
    assert_eq!(text, format!("{}+W", anyplay_ui::labels::modifier()));
}

// ---- long: real windows ----

struct Window(Child);

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(name: &str, file: Option<&Path>) -> Window {
    let exe = Path::new(env!("CARGO_BIN_EXE_anyplay"));
    let mut cmd = Command::new(exe);
    if let Some(f) = file {
        cmd.arg("--").arg(f);
    }
    // Its own registry, so the test never closes a window that the operator has open.
    let child = cmd
        .env("ANYPLAY_IPC_NAME", name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("starts");
    Window(child)
}

fn wait_registered(reg: &Registry, count: usize, windows: &mut [&mut Window]) -> bool {
    let t0 = Instant::now();
    while reg.instances().len() < count {
        for w in windows.iter_mut() {
            if let Ok(Some(status)) = w.0.try_wait() {
                let mut err = String::new();
                if let Some(mut e) = w.0.stderr.take() {
                    use std::io::Read;
                    let _ = e.read_to_string(&mut err);
                }
                if common::no_opengl_skip("windows_keys", status.code(), &err) {
                    return false;
                }
                panic!("a window exited early: {status} {err}");
            }
        }
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "windows did not register"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn wait_exit(w: &mut Window) -> std::process::ExitStatus {
    let t0 = Instant::now();
    loop {
        if let Some(s) = w.0.try_wait().unwrap() {
            return s;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "window did not exit"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn test_file() -> std::path::PathBuf {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/h264_709.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    file
}

#[test]
#[ignore = "long"]
fn cmd_q_quits_all_instances() {
    let name = format!("long{}-q", std::process::id());
    let reg = Registry::named(&name);
    let file = test_file();
    let mut a = start(&name, Some(&file));
    let mut b = start(&name, None);
    if !wait_registered(&reg, 2, &mut [&mut a, &mut b]) {
        return;
    }
    // This test stands in for a third window that pressed Cmd+Q.
    assert_eq!(reg.quit_others("test"), 2);
    assert!(wait_exit(&mut a).success());
    assert!(wait_exit(&mut b).success());
    assert!(reg.instances().is_empty(), "both left the registry");
}

#[test]
#[ignore = "long"]
fn quit_leaves_no_child_process() {
    let name = format!("long{}-kids", std::process::id());
    let reg = Registry::named(&name);
    let file = test_file();
    let mut a = start(&name, Some(&file));
    let mut b = start(&name, Some(&file));
    if !wait_registered(&reg, 2, &mut [&mut a, &mut b]) {
        return;
    }
    // Let the header probe and the first frame run, so a child may exist.
    std::thread::sleep(Duration::from_millis(1500));
    let mut kids = proc_stats::children(a.0.id());
    kids.extend(proc_stats::children(b.0.id()));
    reg.quit_others("test");
    wait_exit(&mut a);
    wait_exit(&mut b);
    let t0 = Instant::now();
    while kids.iter().any(|p| alive(*p)) {
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "children left after quit: {:?}",
            kids.iter().filter(|p| alive(**p)).collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &format!("Get-Process -Id {pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
