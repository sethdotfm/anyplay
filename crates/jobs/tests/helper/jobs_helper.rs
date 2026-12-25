//! Child and parent roles for the jobs tests. Every mode prints `pid=<own pid>` first.

use std::io::Write;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anyplay_jobs::ChildGuard;

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    // A write error means the reader is gone, which is the cue to stop.
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn quiet_sleeper() -> std::process::Child {
    let exe = std::env::current_exe().unwrap();
    Command::new(exe).arg("quiet-sleep").spawn().unwrap()
}

fn forever() -> ! {
    loop {
        sleep(Duration::from_secs(60));
    }
}

#[cfg(unix)]
fn priority() -> String {
    // SAFETY: plain syscall.
    let nice = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    format!("nice={nice}")
}

#[cfg(windows)]
fn priority() -> String {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetPriorityClass};
    // SAFETY: the pseudo handle of the current process is always valid.
    let class = unsafe { GetPriorityClass(GetCurrentProcess()) };
    format!("class={class:#x}")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or_default();
    if mode == "quiet-sleep" {
        forever();
    }
    say(&format!("pid={}", std::process::id()));
    match mode {
        "sleep" => forever(),
        "write" => {
            let mut n = 0u64;
            loop {
                say(&format!("tick {n}"));
                n += 1;
                sleep(Duration::from_millis(20));
            }
        }
        "slow-lines" => {
            say("first");
            sleep(Duration::from_millis(400));
            say("second");
        }
        "lines" => {
            for n in 0..args[1].parse::<u32>().unwrap() {
                say(&format!("line {n}"));
            }
        }
        "fail" => {
            say("one");
            say("two");
            eprintln!("warn: first");
            eprintln!("error: boom");
            eprintln!();
            std::process::exit(3);
        }
        "nice" => say(&priority()),
        "burst" => {
            for n in 0..200 {
                say(&format!("line {n}"));
            }
        }
        "tree" | "daemon" => {
            // "daemon" leaves it unreaped on purpose.
            #[allow(clippy::zombie_processes)]
            let mut grandchild = quiet_sleeper();
            say(&format!("grandchild={}", grandchild.id()));
            if mode == "tree" {
                let _ = grandchild.wait();
            }
            // "daemon" exits at once and leaves the grandchild holding the inherited stdout.
        }
        // Starts a guarded child, reports its pid in a file, then crashes.
        "guarded-parent" => {
            let (kind, file) = (&args[1], &args[2]);
            // A C-like writer, as ffmpeg is: it ends through SIGPIPE, not Rust's runtime.
            let mut cmd = if kind == "sh-writer" {
                let mut sh = Command::new("sh");
                sh.args(["-c", "while :; do echo x; sleep 0.05; done"]);
                sh
            } else {
                let mut me = Command::new(std::env::current_exe().unwrap());
                me.arg(kind);
                me
            };
            cmd.stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let guard = ChildGuard::spawn(cmd).unwrap();
            let tmp = format!("{file}.tmp");
            std::fs::write(&tmp, guard.id().to_string()).unwrap();
            std::fs::rename(&tmp, file).unwrap();
            sleep(Duration::from_millis(200));
            std::process::abort();
        }
        other => panic!("unknown mode {other:?}"),
    }
}
