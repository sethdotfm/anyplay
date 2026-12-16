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
    std::process::exit(anyplay_app::app::run(cli));
}
