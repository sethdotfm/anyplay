use anyplay_app::cli::{Cli, CliError};
use anyplay_app::session::{FailKind, PictureInfo, Player, PlayerEvent, Session, State};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Duration;

type Log = Rc<RefCell<Vec<String>>>;

struct Fake {
    log: Log,
    id: usize,
    events: Rc<RefCell<Vec<PlayerEvent>>>,
    load_error: Option<String>,
}

impl Player for Fake {
    fn load(&mut self, path: &Path) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("load#{} {}", self.id, path.display()));
        match &self.load_error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.log.borrow_mut().push(format!("release#{}", self.id));
        None
    }
}

struct Rig {
    session: Session,
    log: Log,
    events: Rc<RefCell<Vec<PlayerEvent>>>,
}

fn rig(load_error: Option<&str>, create_error: Option<&str>) -> Rig {
    let log: Log = Rc::default();
    let events: Rc<RefCell<Vec<PlayerEvent>>> = Rc::default();
    let (l, e) = (log.clone(), events.clone());
    let load_error = load_error.map(str::to_string);
    let create_error = create_error.map(str::to_string);
    let mut n = 0;
    let session = Session::new(Box::new(move || {
        n += 1;
        l.borrow_mut().push(format!("create#{n}"));
        if let Some(err) = &create_error {
            return Err(err.clone());
        }
        Ok(Box::new(Fake {
            log: l.clone(),
            id: n,
            events: e.clone(),
            load_error: load_error.clone(),
        }) as Box<dyn Player>)
    }));
    Rig {
        session,
        log,
        events,
    }
}

/// A real file, because open checks the path before it creates a player.
fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-session-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

#[test]
fn session_state_machine() {
    let a = temp_file("a");
    let b = temp_file("b");
    let mut r = rig(None, None);
    assert_eq!(*r.session.state(), State::Empty);

    r.session.open(&a);
    assert_eq!(*r.session.state(), State::Opening { path: a.clone() });
    assert!(!r.session.poll(), "no event, no change");
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    assert!(r.session.poll());
    assert_eq!(*r.session.state(), State::Ready { path: a.clone() });
    assert!(r.session.first_frame_time().is_some());

    // Open on Ready releases first, then creates the next player.
    r.session.open(&b);
    let log = r.log.borrow().clone();
    let release = log.iter().position(|s| s == "release#1").unwrap();
    let create = log.iter().position(|s| s == "create#2").unwrap();
    assert!(release < create, "{log:?}");
    assert_eq!(*r.session.state(), State::Opening { path: b.clone() });
    assert!(r.session.first_frame_time().is_none());

    // A late first frame in Ready changes nothing.
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    assert!(!r.session.poll());

    r.session.close();
    assert_eq!(*r.session.state(), State::Empty);
    assert_eq!(r.log.borrow().last().unwrap(), "release#2");
    r.session.close();
    assert_eq!(
        r.log
            .borrow()
            .iter()
            .filter(|s| s.starts_with("release"))
            .count(),
        2
    );
}

#[test]
fn load_failure_gives_failed_and_frees_the_player() {
    let a = temp_file("lf");
    let mut r = rig(None, None);
    r.session.open(&a);
    r.events
        .borrow_mut()
        .push(PlayerEvent::LoadFailed("Unrecognized file format".into()));
    assert!(r.session.poll());
    match r.session.state() {
        State::Failed { failure, .. } => {
            assert_eq!(failure.kind, FailKind::CannotPlay);
            assert_eq!(failure.reason, "Unrecognized file format");
        }
        s => panic!("{s:?}"),
    }
    assert!(r.log.borrow().contains(&"release#1".to_string()));
    // The next open works from Failed.
    r.session.open(&a);
    assert_eq!(*r.session.state(), State::Opening { path: a });
}

#[test]
fn load_call_error_and_create_error_give_failed() {
    let a = temp_file("le");
    let mut r = rig(Some("bad string"), None);
    r.session.open(&a);
    assert!(matches!(r.session.state(), State::Failed { .. }));
    assert!(r.log.borrow().contains(&"release#1".to_string()));

    let mut r = rig(None, Some("libmpv is not available"));
    r.session.open(&a);
    assert!(matches!(r.session.state(), State::Failed { .. }));
    assert!(!r.log.borrow().iter().any(|s| s.starts_with("load")));
}

#[test]
fn playback_failure_in_ready_releases_the_player() {
    let a = temp_file("pf");
    let mut r = rig(None, None);
    r.session.open(&a);
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    r.events
        .borrow_mut()
        .push(PlayerEvent::PlaybackFailed("read error".into()));
    assert!(r.session.poll());
    assert!(matches!(r.session.state(), State::Failed { .. }));
    assert!(r.log.borrow().contains(&"release#1".to_string()));
    assert!(r.session.picture().is_none());
}

#[test]
fn missing_and_unreadable_paths_fail_without_a_player() {
    let mut r = rig(None, None);
    r.session.open(Path::new("/definitely/not/here.mp4"));
    match r.session.state() {
        State::Failed { failure, .. } => assert_eq!(failure.kind, FailKind::NotFound),
        s => panic!("{s:?}"),
    }
    r.session.open(&std::env::temp_dir());
    match r.session.state() {
        State::Failed { failure, .. } => assert_eq!(failure.kind, FailKind::CannotPlay),
        s => panic!("{s:?}"),
    }
    assert!(
        r.log.borrow().is_empty(),
        "no core for a path that cannot open"
    );
}

#[test]
fn failed_open_over_ready_still_releases_the_old_player() {
    let a = temp_file("old");
    let mut r = rig(None, None);
    r.session.open(&a);
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    r.session.open(Path::new("/definitely/not/here.mp4"));
    assert!(matches!(r.session.state(), State::Failed { .. }));
    assert!(r.log.borrow().contains(&"release#1".to_string()));
}

#[test]
fn cli_parses_path() {
    let c = Cli::parse(["clip.mp4"]).unwrap();
    assert_eq!(c.open, Some(PathBuf::from("clip.mp4")));
    assert_eq!(Cli::parse(Vec::<String>::new()).unwrap(), Cli::default());
    let c = Cli::parse(["a.mp4", "--exit-after-first-frame", "--exit-after-ms", "50"]).unwrap();
    assert!(c.exit_after_first_frame);
    assert_eq!(c.exit_after_ms, Some(50));
    assert_eq!(
        Cli::parse(["--nope"]),
        Err(CliError::UnknownFlag("--nope".into()))
    );
    assert!(matches!(
        Cli::parse(["--exit-after-ms"]),
        Err(CliError::MissingValue(_))
    ));
    assert!(matches!(
        Cli::parse(["--exit-after-ms", "x"]),
        Err(CliError::BadValue(_))
    ));
    assert!(matches!(
        Cli::parse(["a", "b"]),
        Err(CliError::ExtraPath(_))
    ));
}

#[test]
fn unknown_flag_prints_usage_and_exits_2() {
    let out = Command::new(env!("CARGO_BIN_EXE_anyplay"))
        .arg("--nope")
        .stdout(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage: anyplay"));
}

fn media(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(
        p.exists(),
        "run `cargo xtask gen-media` first: {}",
        p.display()
    );
    p
}

/// Runs the app and kills it after `limit`, so that a hang cannot stall the test run.
fn run_app(
    args: &[&std::ffi::OsStr],
    trace: bool,
    limit: Duration,
) -> (Option<i32>, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_anyplay"));
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if trace {
        cmd.env("ANYPLAY_TRACE", "1");
    }
    let mut child = cmd.spawn().unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
#[ignore = "long"]
fn app_opens_file_and_shows_frame() {
    let f = media("h264_709.mp4");
    let (code, out, err) = run_app(
        &[f.as_os_str(), "--exit-after-first-frame".as_ref()],
        false,
        Duration::from_secs(30),
    );
    assert_eq!(code, Some(0), "{out}\n{err}");
    assert!(out.contains("frame 0 on screen"), "{out}");
}

#[test]
#[ignore = "long"]
fn app_reactive_when_empty() {
    let (code, _, err) = run_app(
        &["--exit-after-ms".as_ref(), "7000".as_ref()],
        true,
        Duration::from_secs(30),
    );
    assert_eq!(code, Some(0), "{err}");
    let settled: u64 = err
        .split("settled-frames=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no frame count in: {err}"));
    assert!(
        settled < 5,
        "{settled} frames after start-up in the 5 s after start-up of Empty:\n{err}"
    );
}

#[test]
#[ignore = "long"]
fn app_first_frame_time_logged() {
    let f = media("h264_709.mp4");
    let (code, _, err) = run_app(
        &[f.as_os_str(), "--exit-after-first-frame".as_ref()],
        true,
        Duration::from_secs(30),
    );
    assert_eq!(code, Some(0), "{err}");
    let ms: u64 = err
        .split("first-frame-ms=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no trace line in: {err}"));
    assert!(ms > 0 && ms < 5000, "{ms}");
}
