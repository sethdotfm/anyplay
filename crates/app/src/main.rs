use anyplay_app::cli::{Cli, USAGE};
#[cfg(windows)]
use anyplay_app::dialog;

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

/// The trace prints the allocations of each frame, so that new work per frame shows up.
#[global_allocator]
static ALLOCATOR: anyplay_app::alloc_count::Counting = anyplay_app::alloc_count::Counting;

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
    // The same rule as for the window error: tests and CI never wait on a modal box.
    let quiet = dialog::is_quiet(cli);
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
        &mut dialog::message_box,
    )
}

#[cfg(not(windows))]
fn prepare_runtime(_cli: &Cli) -> bool {
    true
}

fn main() {
    // First, so that a crash in anything after it leaves a log.
    if let Some(dir) = anyplay_app::crash::crash_dir() {
        anyplay_app::crash::install(dir);
    }
    let cli = match Cli::parse(std::env::args_os().skip(1)) {
        Ok(c) => c.with_full_path(),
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
