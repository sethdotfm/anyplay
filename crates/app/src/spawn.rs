//! OPEN IN NEW WINDOW (ADR 0007): the same executable again, with the path as its argument.
//!
//! This is the one child that does not go through `anyplay-jobs`. The guard kills its child with
//! the parent, and a second window must outlive the first. It shares nothing with this process.

use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// The command for a new window: `program path`, with no stdio shared and no console.
pub fn command(program: &Path, path: &Path) -> Command {
    let mut cmd = Command::new(program);
    // After `--` a path that starts with a dash is still a path.
    cmd.arg("--").arg(path);
    detach(&mut cmd);
    cmd
}

/// The command for an empty new window (Cmd+N): the same program with no argument.
pub fn empty_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    detach(&mut cmd);
    cmd
}

/// Runs any program detached the same way. Tests use it with a program that sleeps.
pub fn command_with_args(program: &Path, args: &[&std::ffi::OsStr]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    detach(&mut cmd);
    cmd
}

fn detach(cmd: &mut Command) {
    // Nothing is inherited: the child must not hold the first window's file or pipes open.
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group: Ctrl-C in the terminal that started the first window does not reach it.
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
}

/// Starts a new window for `path`. The caller drops the child without waiting: it is a peer.
/// In a macOS bundle `current_exe` is `Contents/MacOS/anyplay`, which keeps the bundle's camera permission.
pub fn new_window(path: &Path) -> io::Result<Child> {
    let exe = std::env::current_exe()?;
    command(&exe, path).spawn()
}

/// Starts an empty new window. The caller drops the child without waiting: it is a peer.
pub fn new_empty_window() -> io::Result<Child> {
    let exe = std::env::current_exe()?;
    empty_command(&exe).spawn()
}
