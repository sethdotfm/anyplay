//! SPEC 9.1: the crash log. The hook is global to the process, so every test here shares one
//! crash folder and finds its own file by content.

use anyplay_app::crash;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The open file name is global too: the panic tests take turns.
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("anyplay-crash-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        crash::install(d.clone());
        d
    })
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == ext))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn panic_writes_crash_log() {
    let _l = lock();
    let d = dir();
    let media = Path::new("/media/share/A001_C002_prores.mov");
    crash::set_open_file(Some(media));
    let r = std::thread::Builder::new()
        .name("decode-test".into())
        .spawn(|| -> () { panic!("frame 42 has no planes") })
        .unwrap()
        .join();
    crash::set_open_file(None);
    assert!(r.is_err());
    let log = files(d, "log")
        .into_iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .find(|t| t.contains("frame 42 has no planes"))
        .expect("a crash log with the panic message");
    assert!(
        log.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "os: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
        "{log}"
    );
    assert!(log.contains("thread: decode-test"), "{log}");
    assert!(log.contains(&format!("file: {}", media.display())), "{log}");
    assert!(log.contains(&format!("location: {}:", file!())), "{log}");
    // A forced capture: the log has frames even without RUST_BACKTRACE.
    // The frames contain "backtrace::" too, so split on the header line itself.
    let (_, bt) = log
        .split_once("\nbacktrace:\n")
        .expect("a backtrace section");
    assert!(
        bt.lines().filter(|l| !l.trim().is_empty()).count() > 2,
        "{log}"
    );
}

#[test]
fn panic_with_no_open_file_says_none() {
    let _l = lock();
    let d = dir();
    let r = std::thread::spawn(|| -> () { panic!("closed state panic {}", 7) }).join();
    assert!(r.is_err());
    let log = files(d, "log")
        .into_iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .find(|t| t.contains("closed state panic 7"))
        .expect("a crash log with the formatted message");
    assert!(log.contains("file: none"), "{log}");
}

/// The test binary runs itself again: the child installs the handler and reads the null page.
#[cfg(windows)]
#[test]
#[ignore = "long"]
fn native_crash_writes_minidump() {
    const CHILD: &str = "ANYPLAY_CRASH_CHILD_DIR";
    if let Some(d) = std::env::var_os(CHILD) {
        crash::install(PathBuf::from(d));
        crash::set_open_file(Some(Path::new(r"D:\media\clip.mov")));
        // Not null itself, so the read is not caught as a Rust precondition panic first.
        let p = std::hint::black_box(8usize) as *const u8;
        // SAFETY: none; this read is the crash under test.
        let v = unsafe { p.read_volatile() };
        unreachable!("read {v} from the null page");
    }
    let d = std::env::temp_dir().join(format!("anyplay-native-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "native_crash_writes_minidump",
            "--ignored",
            "--nocapture",
        ])
        .env(CHILD, &d)
        .output()
        .unwrap();
    const ACCESS_VIOLATION: i32 = 0xC000_0005_u32 as i32;
    assert_eq!(out.status.code(), Some(ACCESS_VIOLATION), "{out:?}");
    let dumps = files(&d, "dmp");
    assert_eq!(dumps.len(), 1, "{dumps:?}");
    assert!(fs::metadata(&dumps[0]).unwrap().len() > 1024);
    // A minidump starts with "MDMP".
    assert_eq!(&fs::read(&dumps[0]).unwrap()[..4], b"MDMP");
    let logs = files(&d, "log");
    assert_eq!(logs.len(), 1, "{logs:?}");
    let log = fs::read_to_string(&logs[0]).unwrap();
    assert!(log.contains("exception: 0xC0000005"), "{log}");
    assert!(log.contains(r"file: D:\media\clip.mov"), "{log}");
    assert!(
        log.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))),
        "{log}"
    );
    let dump_name = dumps[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(log.contains(&dump_name), "the log names its dump: {log}");
    fs::remove_dir_all(&d).unwrap();
}

fn media(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(p.exists(), "run `cargo xtask gen-media` first: {name}");
    p
}

/// A real core writes the log while the file is open, and a clean close deletes it.
#[test]
#[ignore = "long"]
fn mpv_log_removed_after_close() {
    use anyplay_app::mpv_player::MpvPlayer;
    use anyplay_app::session::{Player, PlayerEvent};
    use std::time::{Duration, Instant};

    // The first call installs the folder, which must come before the player.
    let folder = dir();
    let mut p = MpvPlayer::headless(&anyplay_player::Options::null()).unwrap();
    let start = format!("mpv-{}-", std::process::id());
    let find = || {
        let files = fs::read_dir(&folder).unwrap().flatten().map(|e| e.path());
        files.into_iter().find(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with(&start)
        })
    };
    let log = find().expect("mpv makes its log with the player");
    p.load(&media("prores422hq.mov")).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let mut first = false;
    while !first && Instant::now() < end {
        first = p
            .poll()
            .iter()
            .any(|e| matches!(e, PlayerEvent::FirstFrame));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(first, "no first frame");
    // mpv writes the log from its own thread, so the line can land just after the first frame.
    let end = Instant::now() + Duration::from_secs(3);
    let mut text = String::new();
    while !text.contains("prores422hq.mov") && Instant::now() < end {
        text = fs::read_to_string(&log).expect("mpv writes its log while the file is open");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(text.contains("prores422hq.mov"), "the log names the file");
    if let Some(h) = Box::new(p).release() {
        h.join().unwrap();
    }
    assert!(!log.exists(), "a clean close deletes the mpv log");
}
