mod common;

use anyplay_app::cli::{Cli, CliError};
use anyplay_app::measure::{LoudnessJob, NoTools, Tools, Wake};
use anyplay_app::session::{FailKind, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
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
    rig_with(load_error, create_error, None)
}

fn rig_with(load_error: Option<&str>, create_error: Option<&str>, wake: Option<Wake>) -> Rig {
    let log: Log = Rc::default();
    let events: Rc<RefCell<Vec<PlayerEvent>>> = Rc::default();
    let (l, e) = (log.clone(), events.clone());
    let load_error = load_error.map(str::to_string);
    let create_error = create_error.map(str::to_string);
    let mut n = 0;
    let session = Session::with_tools(
        Box::new(move || {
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
        }),
        Arc::new(NoTools),
        wake,
    );
    Rig {
        session,
        log,
        events,
    }
}

/// A wake that counts probe threads as they end. The probe sends its answer before it wakes, so
/// after `recv` the answer is waiting for the next `poll`.
fn probe_wake() -> (Wake, Receiver<()>) {
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    (
        Arc::new(move || {
            let _ = tx.lock().unwrap().send(());
        }),
        rx,
    )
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
    let (wake, probed) = probe_wake();
    let mut r = rig_with(None, None, Some(wake));
    assert_eq!(*r.session.state(), State::Empty);

    r.session.open(&a);
    assert_eq!(*r.session.state(), State::Opening { path: a.clone() });
    // The probe thread answers at any time and its answer is a change, so settle it first.
    probed.recv().unwrap();
    assert!(r.session.poll(), "the probe's answer is a change");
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

    // The first frame of b, then a late one in Ready that changes nothing.
    probed.recv().unwrap();
    assert!(r.session.poll(), "the probe of b answered");
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    assert!(r.session.poll());
    assert_eq!(*r.session.state(), State::Ready { path: b.clone() });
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

/// The header probe of a file named "slow" fails only after it is cancelled. Any other file's
/// probe waits for `hold` to open and then reports no ffprobe.
struct GatedTools {
    hold: Arc<std::sync::atomic::AtomicBool>,
}

impl Tools for GatedTools {
    fn header(&self, file: &Path, cancel: &CancelToken) -> Result<MediaInfo, ProbeError> {
        use std::sync::atomic::Ordering;
        let slow = file.to_string_lossy().contains("slow");
        while !cancel.is_cancelled() && (slow || self.hold.load(Ordering::SeqCst)) {
            std::thread::yield_now();
        }
        NoTools.header(file, cancel)
    }
    fn packets(
        &self,
        f: &Path,
        d: Option<f64>,
        r: Option<(f64, f64)>,
        c: &CancelToken,
        p: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        NoTools.packets(f, d, r, c, p)
    }
    fn loudness(
        &self,
        j: &LoudnessJob,
        c: &CancelToken,
        p: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        NoTools.loudness(j, c, p)
    }
}

#[test]
fn probe_answer_of_the_previous_file_is_never_applied() {
    let old = temp_file("slow");
    let new = temp_file("new");
    let hold = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (wake, probed) = probe_wake();
    let log: Log = Rc::default();
    let mut session = Session::with_tools(
        Box::new(move || {
            Ok(Box::new(Fake {
                log: log.clone(),
                id: 1,
                events: Rc::default(),
                load_error: None,
            }) as Box<dyn Player>)
        }),
        Arc::new(GatedTools { hold: hold.clone() }),
        Some(wake),
    );
    session.open(&old);
    // Opening the next file cancels the old probe and waits for it, so its answer is sent
    // (into a channel that nobody reads) before the new open returns.
    session.open(&new);
    probed.recv().unwrap();
    assert!(!session.poll(), "the new probe has not answered");
    assert!(session.file_view().faults.is_empty());
    // Closing cancels the new probe, whose answer also goes nowhere.
    session.close();
    probed.recv().unwrap();
    assert!(!session.poll());
    assert!(session.file_view().faults.is_empty());
    hold.store(false, std::sync::atomic::Ordering::SeqCst);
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
    let c = Cli::parse(["--play", "--screenshot", "o.ppm", "a.mp4"]).unwrap();
    assert!(c.play);
    assert_eq!(c.screenshot, Some(PathBuf::from("o.ppm")));
    assert_eq!(c.open, Some(PathBuf::from("a.mp4")));
    assert!(!Cli::parse(["a.mp4"]).unwrap().play);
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

/// RECENT keeps the path, and the next window can start in another folder.
#[test]
fn a_relative_path_opens_as_a_full_path() {
    let here = std::env::current_dir().unwrap();
    let c = Cli::parse(["clip.mp4"]).unwrap().with_full_path();
    assert_eq!(c.open, Some(here.join("clip.mp4")));
    let full = here.join("other.mp4");
    let c = Cli::parse([full.to_str().unwrap()]).unwrap();
    assert_eq!(c.with_full_path().open, Some(full));
    assert_eq!(Cli::default().with_full_path().open, None);
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_unicode_is_a_path() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let odd = OsStr::from_bytes(b"/media/caf\xe9.mov");
    let c = Cli::parse([odd]).unwrap();
    assert_eq!(c.open.as_deref(), Some(Path::new(odd)));
    let c = Cli::parse([OsStr::new("--"), odd]).unwrap();
    assert_eq!(c.open.as_deref(), Some(Path::new(odd)));
    // The program itself: it must print its version, not stop on the argument.
    let out = Command::new(env!("CARGO_BIN_EXE_anyplay"))
        .arg(odd)
        .arg("--version")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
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
    if common::no_opengl_skip("app_opens_file_and_shows_frame", code, &err) {
        return;
    }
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
    if common::no_opengl_skip("app_reactive_when_empty", code, &err) {
        return;
    }
    assert_eq!(code, Some(0), "{err}");
    assert!(err.contains("settled-frames="), "no frame count in: {err}");
    let settled = frames_without_input(&err, 2000);
    assert!(
        settled < 5,
        "{settled} frames with no input in the 5 s after start-up of Empty:\n{err}"
    );
}

/// Frames after `from_ms` that no input event explains. An event (on a CI VM the window focus
/// flips while other tests run) and egui's follow-up passes within 250 ms of it are input, not
/// a repaint the app asked for on its own.
fn frames_without_input(trace: &str, from_ms: u64) -> usize {
    let mut last_event: Option<u64> = None;
    // A fade needs a frame to start and one to end. A software renderer can take 350 ms a
    // frame, so the two frames after an input count as its follow-ups however late they come.
    let mut follow_ups_left = 0;
    let mut count = 0;
    for line in trace
        .lines()
        .filter(|l| l.starts_with("anyplay-trace frame="))
    {
        let Some(at) = line
            .split("at-ms=")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        if !line.contains("events=[]") {
            last_event = Some(at);
            follow_ups_left = 2;
        } else if follow_ups_left > 0 {
            follow_ups_left -= 1;
        } else if at > from_ms && !last_event.is_some_and(|e| at - e <= 250) {
            count += 1;
        }
    }
    count
}

#[test]
fn frames_without_input_ignores_input_and_its_follow_ups() {
    let trace = "anyplay-trace frame=1 at-ms=14 causes=[] events=[] focused=false
anyplay-trace frame=6 at-ms=2100 causes=[] events=[\"WindowFocused\"] focused=true
anyplay-trace frame=7 at-ms=2180 causes=[] events=[] focused=true
anyplay-trace frame=8 at-ms=2290 causes=[] events=[] focused=true
anyplay-trace frame=9 at-ms=3000 causes=[] events=[] focused=true
anyplay-trace frames=9 settled-frames=4";
    assert_eq!(frames_without_input(trace, 2000), 1);
}

#[test]
fn frames_without_input_allows_two_slow_follow_ups() {
    // From a macOS CI run: a software renderer draws the end of a focus fade 350 to 600 ms late.
    let trace = "anyplay-trace frame=6 at-ms=2042 causes=[] events=[\"WindowFocused\"] focused=true
anyplay-trace frame=7 at-ms=2390 causes=[] events=[] focused=true
anyplay-trace frame=8 at-ms=2647 causes=[] events=[] focused=true
anyplay-trace frame=9 at-ms=2900 causes=[] events=[] focused=true
anyplay-trace frame=10 at-ms=3200 causes=[] events=[] focused=true
anyplay-trace frames=10 settled-frames=4";
    assert_eq!(frames_without_input(trace, 2000), 2);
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
    if common::no_opengl_skip("app_first_frame_time_logged", code, &err) {
        return;
    }
    assert_eq!(code, Some(0), "{err}");
    let ms: u64 = err
        .split("first-frame-ms=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no trace line in: {err}"));
    assert!(ms > 0 && ms < 5000, "{ms}");
}

fn software_gl(renderer: &str) -> bool {
    let r = renderer.to_lowercase();
    [
        "paravirtual",
        "llvmpipe",
        "softpipe",
        "software",
        "swrast",
        "basic render",
        "generic",
    ]
    .iter()
    .any(|w| r.contains(w))
}

/// mpv blocks property reads for ~200 ms while its video output waits for this thread to
/// render, so a read before the first frame shows as a second, slower cluster of times.
#[test]
#[ignore = "long"]
fn open_does_not_stall_on_mpv_before_first_frame() {
    for name in ["no_audio.mp4", "multichannel_16.mov"] {
        let f = media(name);
        let mut renderer = String::new();
        let mut no_gl = false;
        let times: Vec<u64> = (0..6)
            .map(|_| {
                let (code, _, err) = run_app(
                    &[f.as_os_str(), "--exit-after-ms".as_ref(), "1500".as_ref()],
                    true,
                    Duration::from_secs(30),
                );
                no_gl |= common::no_opengl_skip(
                    "open_does_not_stall_on_mpv_before_first_frame",
                    code,
                    &err,
                );
                if no_gl {
                    return 0;
                }
                assert_eq!(code, Some(0), "{err}");
                if let Some(r) = err.split("gl-renderer=\"").nth(1) {
                    renderer = r.split('"').next().unwrap_or("").to_owned();
                }
                err.split("first-frame-ms=")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| panic!("no trace line in: {err}"))
            })
            .collect();
        if no_gl {
            return;
        }
        // Software GL on a VM draws the first frame in 350 to 600 ms with no relation to mpv's
        // 200 ms wait, so a spread of 150 ms proves nothing there.
        if software_gl(&renderer) {
            println!("{name}: first frame times {times:?} ms on {renderer:?}");
            common::skip(
                "open_does_not_stall_on_mpv_before_first_frame",
                &format!("software GL ({renderer}); the spread is gated on a hardware GPU"),
            );
            return;
        }
        let (min, max) = (times.iter().min().unwrap(), times.iter().max().unwrap());
        assert!(max - min < 150, "{name}: first frame times {times:?} ms");
    }
}

/// The tap sets its graph after the first frame and mpv's core thread rebuilds the audio chain
/// for ~200 ms. A read that waits for the core froze the window then, so it shows as a gap.
#[test]
#[ignore = "long"]
fn window_keeps_drawing_after_first_frame_with_16_channels() {
    let f = media("multichannel_16.mov");
    let dir = std::env::temp_dir().join(format!("anyplay-nostall-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"play_on_open":true}"#).unwrap();
    let mut worst = Vec::new();
    for run in 0..5 {
        // Not a test flag: those ignore the settings file, and Play on open is the case.
        let mut child = Command::new(env!("CARGO_BIN_EXE_anyplay"))
            .arg(&f)
            .env("ANYPLAY_TRACE", "1")
            .env("ANYPLAY_CONFIG_DIR", &dir)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(3500));
        // A window that failed to open has exited already.
        let _ = child.kill();
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        if common::no_opengl_skip(
            "window_keeps_drawing_after_first_frame_with_16_channels",
            out.status.code(),
            &err,
        ) {
            return;
        }
        let at = |key: &str, line: &str| -> Option<u64> {
            line.split(key)
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        };
        let first = err
            .lines()
            .find_map(|l| at("first-frame-ms=", l))
            .unwrap_or_else(|| panic!("run {run}: no first frame in: {err}"));
        let frames: Vec<u64> = err
            .lines()
            .filter_map(|l| at("at-ms=", l))
            .filter(|t| (first..=first + 2000).contains(t))
            .collect();
        if let Some(r) = err
            .split("gl-renderer=\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            && software_gl(r)
        {
            common::skip(
                "window_keeps_drawing_after_first_frame_with_16_channels",
                &format!("software GL ({r}) cannot draw at the display rate"),
            );
            return;
        }
        assert!(frames.len() > 20, "run {run}: only {} frames", frames.len());
        worst.push(frames.windows(2).map(|w| w[1] - w[0]).max().unwrap());
    }
    // The old stall was 100 ms or more in every run. The median lets one run lose a frame to a
    // busy machine.
    worst.sort_unstable();
    assert!(
        worst[worst.len() / 2] <= 50,
        "longest gaps per run: {worst:?} ms"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn play_flag_turns_the_sound_device_off() {
    use anyplay_app::settings::Settings;
    use anyplay_player::AudioOut;
    let s = Settings::default();
    assert_eq!(
        anyplay_app::app::core_options(&s, &[], true).audio_out,
        AudioOut::Null
    );
    assert_eq!(
        anyplay_app::app::core_options(&s, &[], false).audio_out,
        AudioOut::Default
    );
}

/// `--play --screenshot` is the README capture: it must save a picture of a playing window.
#[test]
#[ignore = "long"]
fn play_flag_saves_a_screenshot_of_playback() {
    let f = media("multichannel_16.mov");
    let out = std::env::temp_dir().join(format!("anyplay-play-{}.ppm", std::process::id()));
    let (code, _, err) = run_app(
        &[
            "--play".as_ref(),
            "--screenshot".as_ref(),
            out.as_os_str(),
            f.as_os_str(),
        ],
        false,
        Duration::from_secs(30),
    );
    if common::no_opengl_skip("play_flag_saves_a_screenshot_of_playback", code, &err) {
        return;
    }
    assert_eq!(code, Some(0), "{err}");
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    assert!(bytes.starts_with(b"P6"), "not a PPM");
    assert!(bytes.len() > 1_000_000, "{} bytes", bytes.len());
}

#[test]
fn tab_flag_takes_a_tab_name() {
    let cli = Cli::parse(["--tab", "captions", "a.mkv"]).unwrap();
    assert_eq!(cli.tab, Some(anyplay_ui::model::Tab::Captions));
    assert!(Cli::parse(["--tab", "nothing"]).is_err());
    assert!(Cli::parse(["--tab"]).is_err());
}
