//! The crash log (SPEC 9.1): a text log for a panic, a minidump for a native crash on Windows,
//! and the place of the mpv log.

use anyplay_player::Options;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, Once, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder keeps this many `.log` files and this many `.dmp` files.
pub const KEEP: usize = 10;

static DIR: RwLock<Option<PathBuf>> = RwLock::new(None);
static OPEN_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
static HOOK: Once = Once::new();
/// Two threads can panic in the same millisecond.
static SEQ: AtomicU32 = AtomicU32::new(0);

/// The crash folder of this OS, or `None` when the environment names no home for it.
pub fn crash_dir() -> Option<PathBuf> {
    dir_for(std::env::consts::OS, |k| std::env::var_os(k))
}

pub fn dir_for(os: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    match os {
        "windows" => Some(var("LOCALAPPDATA")?.join("AnyPlay").join("crash")),
        "macos" => Some(var("HOME")?.join("Library/Logs/AnyPlay")),
        // Dev builds only: the XDG state folder.
        _ => Some(match var("XDG_STATE_HOME") {
            Some(s) => s.join("anyplay/crash"),
            None => var("HOME")?.join(".local/state/anyplay/crash"),
        }),
    }
}

/// Call first in `main`. Later calls move the folder; the hooks are set once.
pub fn install(dir: PathBuf) {
    // A folder we cannot make only costs the logs: the hook then writes nothing.
    let _ = std::fs::create_dir_all(&dir);
    prune(&dir);
    *DIR.write().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            write_panic_log(info);
            previous(info);
        }));
        #[cfg(windows)]
        native::install();
    });
}

/// The media file that the log names. The player sets it at load and clears it at close.
pub fn set_open_file(path: Option<&Path>) {
    *OPEN_FILE.lock().unwrap_or_else(|e| e.into_inner()) = path.map(Path::to_path_buf);
}

fn installed_dir() -> Option<PathBuf> {
    // `try_`: a crash while another thread holds the lock must not wait for it.
    DIR.try_read().ok().and_then(|d| d.clone())
}

fn open_file() -> String {
    match OPEN_FILE.try_lock().ok().and_then(|f| f.clone()) {
        Some(p) => p.display().to_string(),
        None => "none".into(),
    }
}

/// `crash-<unix ms>-<pid>-<n>`: names that sort by time and never collide.
fn stem() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("crash-{ms}-{}-{n}", std::process::id())
}

/// The lines every log starts with.
fn header(kind: &str) -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let thread = std::thread::current();
    format!(
        "AnyPlay {kind}\nversion: {}\nos: {} {}\ntime: {secs} (unix seconds)\npid: {}\nthread: {}\nfile: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::process::id(),
        thread.name().unwrap_or("unnamed"),
        open_file(),
    )
}

fn write_log(dir: &Path, name: &str, text: &str) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::File::create(dir.join(name)) {
        let _ = f.write_all(text.as_bytes());
    }
    prune(dir);
}

fn write_panic_log(info: &std::panic::PanicHookInfo<'_>) {
    let Some(dir) = installed_dir() else { return };
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(not text)");
    let mut text = header("panic");
    let _ = writeln!(text, "message: {message}");
    if let Some(l) = info.location() {
        let _ = writeln!(text, "location: {}:{}:{}", l.file(), l.line(), l.column());
    }
    let _ = writeln!(
        text,
        "backtrace:\n{}",
        std::backtrace::Backtrace::force_capture()
    );
    write_log(&dir, &format!("{}.log", stem()), &text);
}

/// Keeps the newest `KEEP` files of each of `.log` and `.dmp`, by modified time.
pub fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut found: Vec<(String, SystemTime, PathBuf)> = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        let Some(ext) = path.extension().and_then(|x| x.to_str()) else {
            continue;
        };
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() || !(ext == "log" || ext == "dmp") {
            continue;
        }
        let time = meta.modified().unwrap_or(UNIX_EPOCH);
        found.push((ext.to_string(), time, path));
    }
    // Newest first; the name breaks a tie so the order is the same on every run.
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    let mut kept: Option<(&str, usize)> = None;
    for (ext, _, path) in &found {
        let n = match kept {
            Some((e, n)) if e == ext => n + 1,
            _ => 1,
        };
        kept = Some((ext, n));
        if n > KEEP {
            // An mpv log that a running AnyPlay holds open on Windows stays: that is fine.
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The mpv log of one core. mpv truncates it at each new core, and a clean close deletes it,
/// so the folder only keeps the log of a run that crashed.
#[derive(Debug)]
pub struct MpvLog {
    path: PathBuf,
}

impl MpvLog {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Call after the core is destroyed: Windows cannot delete a file that mpv holds open.
    pub fn remove(self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The options with the mpv log added, if the crash log is installed and the core may have one.
pub fn mpv_log(options: &Options) -> (Options, Option<MpvLog>) {
    match installed_dir().filter(|_| options.keep_log) {
        Some(d) => {
            let (o, log) = mpv_log_in(options, &d);
            (o, Some(log))
        }
        None => (options.clone(), None),
    }
}

pub fn mpv_log_in(options: &Options, dir: &Path) -> (Options, MpvLog) {
    // A count: at an open-over the old core still has its log, and deletes it by name.
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("mpv-{}-{n}.log", std::process::id()));
    let mut o = options.clone();
    o.extra
        .push(("log-file".into(), path.to_string_lossy().into_owned()));
    // mpv writes its log file at a level of at least `v` whatever this says; the terminal is off.
    o.extra.push(("msg-level".into(), "all=v".into()));
    (o, MpvLog { path })
}

/// A native crash (FFmpeg or libmpv code) never reaches the panic hook. The filter writes a
/// minidump in process: a crash handler cannot start a child through `anyplay-jobs`.
#[cfg(windows)]
mod native {
    use super::{header, installed_dir, stem, write_log};
    use std::os::windows::io::AsRawHandle;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use windows_sys::Win32::Foundation::{FALSE, HANDLE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        EXCEPTION_EXECUTE_HANDLER, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER,
        MINIDUMP_EXCEPTION_INFORMATION, MiniDumpWithIndirectlyReferencedMemory,
        MiniDumpWithThreadInfo, MiniDumpWithUnloadedModules, MiniDumpWriteDump,
        SetUnhandledExceptionFilter,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
    };

    static BUSY: AtomicBool = AtomicBool::new(false);
    /// The filter that was there before ours, as an address (0 for none).
    static PREVIOUS: AtomicUsize = AtomicUsize::new(0);

    pub fn install() {
        // SAFETY: `filter` has the signature the API wants and lives for the whole process.
        let prev = unsafe { SetUnhandledExceptionFilter(Some(filter)) };
        PREVIOUS.store(prev.map_or(0, |f| f as usize), Ordering::SeqCst);
    }

    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        // A second crash inside this filter goes straight to the system.
        if !BUSY.swap(true, Ordering::SeqCst) {
            // SAFETY: the system passes valid exception pointers for this call.
            unsafe { write(info) };
        }
        let prev = PREVIOUS.load(Ordering::SeqCst);
        if prev != 0 {
            // SAFETY: the address came from SetUnhandledExceptionFilter as this exact type.
            let f: LPTOP_LEVEL_EXCEPTION_FILTER = unsafe { std::mem::transmute(prev) };
            if let Some(f) = f {
                return unsafe { f(info) };
            }
        }
        // End the process now with the exception code: the dump is written, and the error
        // dialog would only hold the files open.
        EXCEPTION_EXECUTE_HANDLER
    }

    /// Allocates: a corrupt heap can stop it, which is why the dump is written first.
    unsafe fn write(info: *const EXCEPTION_POINTERS) {
        let Some(dir) = installed_dir() else { return };
        let _ = std::fs::create_dir_all(&dir);
        let stem = stem();
        let dump_name = format!("{stem}.dmp");
        let dumped = std::fs::File::create(dir.join(&dump_name)).is_ok_and(|f| {
            let ex = MINIDUMP_EXCEPTION_INFORMATION {
                // SAFETY: plain calls with no arguments.
                ThreadId: unsafe { GetCurrentThreadId() },
                ExceptionPointers: info as *mut EXCEPTION_POINTERS,
                ClientPointers: FALSE,
            };
            // SAFETY: the handles are live for the call and `ex` outlives it.
            unsafe {
                MiniDumpWriteDump(
                    GetCurrentProcess(),
                    GetCurrentProcessId(),
                    f.as_raw_handle() as HANDLE,
                    MiniDumpWithIndirectlyReferencedMemory
                        | MiniDumpWithThreadInfo
                        | MiniDumpWithUnloadedModules,
                    &ex,
                    std::ptr::null(),
                    std::ptr::null(),
                ) != FALSE
            }
        });
        // SAFETY: the record pointer is valid for the call, if the system gave one.
        let (code, addr) = unsafe {
            info.as_ref()
                .and_then(|i| i.ExceptionRecord.as_ref())
                .map_or((0, 0), |r| {
                    (r.ExceptionCode as u32, r.ExceptionAddress as usize)
                })
        };
        let mut text = header("native crash");
        text.push_str(&format!(
            "exception: 0x{code:08X}\naddress: 0x{addr:016X}\nminidump: {}\n",
            if dumped {
                dump_name.as_str()
            } else {
                "not written"
            }
        ));
        write_log(&dir, &format!("{stem}.log"), &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anyplay-crash-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn crash_dir_is_in_app_data() {
        let win = env(&[
            ("LOCALAPPDATA", r"C:\Users\op\AppData\Local"),
            ("APPDATA", r"C:\Users\op\AppData\Roaming"),
        ]);
        assert_eq!(
            dir_for("windows", win),
            Some(
                PathBuf::from(r"C:\Users\op\AppData\Local")
                    .join("AnyPlay")
                    .join("crash")
            )
        );
        let mac = env(&[("HOME", "/Users/op")]);
        assert_eq!(
            dir_for("macos", mac),
            Some(PathBuf::from("/Users/op/Library/Logs/AnyPlay"))
        );
        // No place to write is no crash log, not a folder in the working directory.
        assert_eq!(dir_for("windows", env(&[])), None);
        assert_eq!(dir_for("windows", env(&[("LOCALAPPDATA", "")])), None);
        assert_eq!(dir_for("macos", env(&[("HOME", "")])), None);
        assert_eq!(
            dir_for("linux", env(&[("HOME", "/home/op")])),
            Some(PathBuf::from("/home/op/.local/state/anyplay/crash"))
        );
    }

    #[test]
    fn crash_logs_are_capped() {
        let d = temp("cap");
        let t0 = SystemTime::now() - Duration::from_secs(3600);
        // Names sort the other way to the times, so only the time can pick the newest.
        for i in 0..12u64 {
            for ext in ["log", "dmp"] {
                let p = d.join(format!("crash-{}.{ext}", 99 - i));
                fs::write(&p, "x").unwrap();
                let f = fs::File::options().write(true).open(&p).unwrap();
                f.set_modified(t0 + Duration::from_secs(i)).unwrap();
            }
        }
        fs::write(d.join("notes.txt"), "keep").unwrap();
        fs::create_dir(d.join("sub.log")).unwrap();
        prune(&d);
        let mut left: Vec<String> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut want: Vec<String> = (2..12u64)
            .flat_map(|i| {
                [
                    format!("crash-{}.dmp", 99 - i),
                    format!("crash-{}.log", 99 - i),
                ]
            })
            .collect();
        want.extend(["notes.txt".into(), "sub.log".into()]);
        want.sort();
        assert_eq!(left, want);
        // A folder at the cap stays as it is.
        prune(&d);
        assert_eq!(fs::read_dir(&d).unwrap().count(), want.len());
        // A missing folder is not an error.
        prune(&d.join("missing"));
        fs::remove_dir_all(&d).unwrap();
    }

    /// Open-over: the new player starts before the old one closes and deletes its log.
    #[test]
    fn two_players_do_not_share_a_log() {
        let d = temp("mpv-two");
        let (_, old) = mpv_log_in(&Options::null(), &d);
        let (_, new) = mpv_log_in(&Options::null(), &d);
        fs::write(old.path(), "old").unwrap();
        fs::write(new.path(), "new").unwrap();
        let kept = new.path().to_path_buf();
        old.remove();
        assert_eq!(fs::read_to_string(kept).unwrap(), "new");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn mpv_log_goes_to_crash_dir() {
        let d = temp("mpv");
        let mut base = Options::null();
        base.extra.push(("cache".into(), "no".into()));
        let (o, log) = mpv_log_in(&base, &d);
        let want = log.path().to_path_buf();
        assert_eq!(want.parent(), Some(d.as_path()));
        let name = want.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&format!("mpv-{}-", std::process::id())));
        assert!(name.ends_with(".log"), "{name}");
        // The caller's own pairs stay, and the log pairs come after them.
        assert_eq!(o.extra[0], ("cache".into(), "no".into()));
        assert_eq!(
            &o.extra[1..],
            &[
                ("log-file".to_string(), want.to_string_lossy().into_owned()),
                ("msg-level".to_string(), "all=v".to_string()),
            ]
        );
        assert_eq!(o.video_out, base.video_out);
        assert!(base.extra.len() == 1, "the input options are not changed");
        // A clean close deletes it.
        fs::write(log.path(), "mpv says").unwrap();
        log.remove();
        assert!(!want.exists());
        // mpv may never have opened it: removing a missing log is not an error.
        let (_, again) = mpv_log_in(&base, &d);
        again.remove();
        fs::remove_dir_all(&d).unwrap();
    }
}
