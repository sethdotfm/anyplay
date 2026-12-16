use anyplay_app::cli::{Cli, USAGE};

/// A GUI-subsystem build has no console of its own: join the one that started it, so that
/// `--version` and the usage text reach the terminal.
#[cfg(windows)]
fn attach_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: no pointers; failure (no parent console) only means the text goes nowhere.
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(windows))]
fn attach_console() {}

#[cfg(any(windows, test))]
mod dll_dir;

/// The packaged exe delay-loads libmpv from `runtime\`, so that folder goes on the DLL search
/// before the first libmpv call. False means a file is missing and AnyPlay must stop.
#[cfg(windows)]
fn prepare_runtime(cli: &Cli) -> bool {
    let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(std::path::Path::to_path_buf))
    else {
        return true;
    };
    // Tests and CI must never wait on a modal box, as for the window error.
    let set = |k: &&str| std::env::var_os(k).is_some_and(|v| !v.is_empty() && v != "0");
    let quiet = cli.is_test_run() || ["ANYPLAY_TRACE", "ANYPLAY_NO_DIALOG", "CI"].iter().any(set);
    // `cargo xtask package` sets it: only that exe has nowhere else to find libmpv.
    let packaged = option_env!("ANYPLAY_PACKAGED").is_some();
    dll_dir::check(
        &exe_dir,
        packaged,
        quiet,
        &mut dll_dir::WindowsLoader,
        &mut |text| {
            attach_console();
            eprintln!("anyplay: {text}");
        },
        &mut message_box,
    )
}

#[cfg(not(windows))]
fn prepare_runtime(_cli: &Cli) -> bool {
    true
}

#[cfg(windows)]
fn message_box(text: &str) {
    const MB_OK_ICON_ERROR: u32 = 0x10;
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(text), wide("AnyPlay"));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK_ICON_ERROR,
        )
    };
}

fn main() {
    // First, so that a crash in anything after it leaves a log.
    if let Some(dir) = anyplay_app::crash::crash_dir() {
        anyplay_app::crash::install(dir);
    }
    let cli = match Cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            attach_console();
            eprintln!("anyplay: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if cli.version {
        attach_console();
        println!("anyplay {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if !prepare_runtime(&cli) {
        std::process::exit(1);
    }
    std::process::exit(anyplay_app::app::run(cli));
}
