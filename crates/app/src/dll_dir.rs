//! The Windows package keeps libmpv, the FFmpeg DLLs and the tools in `runtime\` beside the exe.
//! The exe delay-loads libmpv, so before the first libmpv call `main` puts `runtime\` on the DLL
//! search and loads libmpv from there. A missing or bad file gets a message box, not the loader's
//! crash.

use anyplay_ui::labels;
use std::path::{Path, PathBuf};

pub const RUNTIME_DIR: &str = "runtime";
pub const LIBMPV: &str = "libmpv-2.dll";
/// The FFmpeg DLLs that libmpv imports, by name prefix: the number after it is the ABI version.
const LIBMPV_NEEDS: [&str; 6] = [
    "avcodec-",
    "avformat-",
    "avutil-",
    "avfilter-",
    "swscale-",
    "swresample-",
];

/// The parts of the Windows loader that the start check uses, so tests can fake them.
pub trait Loader {
    /// File names in `dir`, or `None` when it is not a folder.
    fn list(&self, dir: &Path) -> Option<Vec<String>>;
    /// Puts `dir` on the DLL search of this process and of the DLLs it loads.
    fn add_dir(&mut self, dir: &Path) -> Result<(), String>;
    /// Loads the DLL and keeps it loaded, so the delay-load helper finds it.
    fn load(&mut self, dll: &Path) -> Result<(), String>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    /// The path under the AnyPlay folder, as the operator sees it.
    Missing(String),
    LoadFailed {
        file: String,
        reason: String,
    },
}

impl Problem {
    pub fn message(&self) -> String {
        match self {
            Problem::Missing(file) => labels::runtime_file_missing(file),
            Problem::LoadFailed { file, .. } => labels::runtime_load_failed(file),
        }
    }

    /// The message plus the loader's reason, for stderr.
    pub fn detail(&self) -> String {
        match self {
            Problem::Missing(_) => self.message(),
            Problem::LoadFailed { reason, .. } => format!("{} ({reason})", self.message()),
        }
    }
}

fn shown(name: &str) -> String {
    format!("{RUNTIME_DIR}\\{name}")
}

/// `packaged` is true for the exe that `cargo xtask package` builds: it has no other place to
/// find libmpv. A dev build links libmpv normally and uses `runtime\` only when it is there.
pub fn prepare(exe_dir: &Path, packaged: bool, loader: &mut impl Loader) -> Result<(), Problem> {
    let runtime: PathBuf = exe_dir.join(RUNTIME_DIR);
    let Some(names) = loader.list(&runtime) else {
        return if packaged {
            Err(Problem::Missing(shown(LIBMPV)))
        } else {
            Ok(())
        };
    };
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    if !lower.iter().any(|n| n == LIBMPV) {
        return Err(Problem::Missing(shown(LIBMPV)));
    }
    if let Some(prefix) = LIBMPV_NEEDS.iter().find(|p| {
        !lower
            .iter()
            .any(|n| n.starts_with(*p) && n.ends_with(".dll"))
    }) {
        return Err(Problem::Missing(shown(&format!("{prefix}*.dll"))));
    }
    let fail = |reason| Problem::LoadFailed {
        file: shown(LIBMPV),
        reason,
    };
    loader.add_dir(&runtime).map_err(fail)?;
    loader.load(&runtime.join(LIBMPV)).map_err(fail)
}

/// Runs [`prepare`] and reports a problem: always to `log`, and in a box unless `quiet`.
/// Returns false when AnyPlay must stop.
pub fn check(
    exe_dir: &Path,
    packaged: bool,
    quiet: bool,
    loader: &mut impl Loader,
    log: &mut dyn FnMut(&str),
    show: &mut dyn FnMut(&str),
) -> bool {
    match prepare(exe_dir, packaged, loader) {
        Ok(()) => true,
        Err(problem) => {
            log(&problem.detail());
            if !quiet {
                show(&problem.message());
            }
            false
        }
    }
}

#[cfg(windows)]
pub struct WindowsLoader;

#[cfg(windows)]
impl Loader for WindowsLoader {
    fn list(&self, dir: &Path) -> Option<Vec<String>> {
        let entries = std::fs::read_dir(dir).ok()?;
        Some(
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
        )
    }

    fn add_dir(&mut self, dir: &Path) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        // System32, the exe folder and the added folders; PATH and the current folder drop out.
        const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x1000;
        unsafe extern "system" {
            fn SetDefaultDllDirectories(flags: u32) -> i32;
            fn AddDllDirectory(dir: *const u16) -> *mut std::ffi::c_void;
        }
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 path that outlives the call.
        if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) } == 0
            || unsafe { AddDllDirectory(wide.as_ptr()) }.is_null()
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    fn load(&mut self, dll: &Path) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x100;
        const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x1000;
        unsafe extern "system" {
            fn LoadLibraryExW(
                name: *const u16,
                file: *mut std::ffi::c_void,
                flags: u32,
            ) -> *mut std::ffi::c_void;
        }
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: NUL-terminated path; the handle is never freed, so libmpv stays loaded for the
        // delay-load helper and for the life of the process.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        };
        if module.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A fake loader: folders with file names, and DLLs that fail to load with a reason.
    #[derive(Default)]
    struct Fake {
        dirs: HashMap<PathBuf, Vec<String>>,
        fails: HashMap<PathBuf, String>,
        added: Vec<PathBuf>,
        loaded: Vec<PathBuf>,
    }

    impl Loader for Fake {
        fn list(&self, dir: &Path) -> Option<Vec<String>> {
            self.dirs.get(dir).cloned()
        }
        fn add_dir(&mut self, dir: &Path) -> Result<(), String> {
            self.added.push(dir.to_path_buf());
            Ok(())
        }
        fn load(&mut self, dll: &Path) -> Result<(), String> {
            if let Some(reason) = self.fails.get(dll) {
                return Err(reason.clone());
            }
            self.loaded.push(dll.to_path_buf());
            Ok(())
        }
    }

    const FULL: [&str; 9] = [
        "libmpv-2.dll",
        "avcodec-63.dll",
        "avformat-63.dll",
        "avutil-61.dll",
        "avfilter-12.dll",
        "swscale-10.dll",
        "swresample-7.dll",
        "ffprobe.exe",
        "ffmpeg.exe",
    ];

    fn exe_dir() -> PathBuf {
        PathBuf::from("C:/Any Play")
    }

    fn with_runtime(files: &[&str]) -> Fake {
        let mut fake = Fake::default();
        fake.dirs.insert(
            exe_dir().join(RUNTIME_DIR),
            files.iter().map(|s| s.to_string()).collect(),
        );
        fake
    }

    fn run_check(fake: &mut Fake, packaged: bool, quiet: bool) -> (bool, Vec<String>) {
        let (mut boxes, mut logs) = (Vec::new(), Vec::new());
        let ok = check(
            &exe_dir(),
            packaged,
            quiet,
            fake,
            &mut |t| logs.push(t.to_string()),
            &mut |t| boxes.push(t.to_string()),
        );
        assert_eq!(ok, logs.is_empty(), "a stop is always logged: {logs:?}");
        (ok, boxes)
    }

    #[test]
    fn missing_runtime_shows_message() {
        let mut fake = Fake::default();
        let (ok, boxes) = run_check(&mut fake, true, false);
        assert!(!ok, "AnyPlay must stop");
        assert_eq!(
            boxes,
            [labels::runtime_file_missing("runtime\\libmpv-2.dll")]
        );
        assert!(boxes[0].contains("runtime\\libmpv-2.dll"));
        assert!(
            fake.added.is_empty() && fake.loaded.is_empty(),
            "nothing to load"
        );
        // Tests and CI never wait on a box; the text still goes to stderr.
        let (ok, boxes) = run_check(&mut Fake::default(), true, true);
        assert!(!ok);
        assert!(boxes.is_empty());
    }

    #[test]
    fn runtime_is_added_then_libmpv_is_loaded_from_it() {
        let mut fake = with_runtime(&FULL);
        let (ok, boxes) = run_check(&mut fake, true, false);
        assert!(ok && boxes.is_empty());
        assert_eq!(fake.added, [exe_dir().join(RUNTIME_DIR)]);
        assert_eq!(fake.loaded, [exe_dir().join(RUNTIME_DIR).join(LIBMPV)]);
    }

    #[test]
    fn a_missing_libmpv_or_ffmpeg_dll_is_named() {
        let without =
            |gone: &str| -> Vec<&str> { FULL.into_iter().filter(|f| *f != gone).collect() };
        let mut fake = with_runtime(&without("libmpv-2.dll"));
        assert_eq!(
            prepare(&exe_dir(), true, &mut fake),
            Err(Problem::Missing("runtime\\libmpv-2.dll".into()))
        );
        let mut fake = with_runtime(&without("swresample-7.dll"));
        let err = prepare(&exe_dir(), true, &mut fake).unwrap_err();
        assert_eq!(err, Problem::Missing("runtime\\swresample-*.dll".into()));
        assert!(err.message().contains("runtime\\swresample-*.dll"));
        assert!(
            fake.loaded.is_empty(),
            "no load once a file is known missing"
        );
    }

    #[test]
    fn a_dll_that_fails_to_load_is_named_with_the_reason() {
        let mut fake = with_runtime(&FULL);
        fake.fails.insert(
            exe_dir().join(RUNTIME_DIR).join(LIBMPV),
            "%1 is not a valid Win32 application. (os error 193)".into(),
        );
        let err = prepare(&exe_dir(), true, &mut fake).unwrap_err();
        assert_eq!(
            err.message(),
            labels::runtime_load_failed("runtime\\libmpv-2.dll")
        );
        assert!(err.detail().contains("os error 193"), "{}", err.detail());
        let (ok, boxes) = run_check(&mut fake, true, false);
        assert!(!ok);
        assert_eq!(boxes, [err.message()]);
    }

    #[test]
    fn names_compare_without_case_as_windows_does() {
        let upper: Vec<String> = FULL.iter().map(|f| f.to_ascii_uppercase()).collect();
        let refs: Vec<&str> = upper.iter().map(String::as_str).collect();
        assert_eq!(prepare(&exe_dir(), true, &mut with_runtime(&refs)), Ok(()));
    }

    #[test]
    fn a_dev_build_without_runtime_goes_on() {
        let mut fake = Fake::default();
        let (ok, boxes) = run_check(&mut fake, false, false);
        assert!(ok && boxes.is_empty());
        assert!(fake.added.is_empty(), "the normal DLL search stays");
        // A dev folder that has runtime\ uses it like the package.
        let mut fake = with_runtime(&FULL);
        assert_eq!(prepare(&exe_dir(), false, &mut fake), Ok(()));
        assert_eq!(fake.loaded.len(), 1);
    }
}
