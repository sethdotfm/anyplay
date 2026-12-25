use std::path::{Path, PathBuf};
use std::process::Command;

/// Makes a program from a shell script. A shell writes it: a file that this process has open for
/// writing goes to each child that another test starts, and Linux then refuses to run the script
/// ("Text file busy").
pub fn script(path: PathBuf, body: &str) -> PathBuf {
    let done = Command::new("/bin/sh")
        .args([
            "-c",
            r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod 755 "$1""#,
            "sh",
        ])
        .arg(&path)
        .arg(body)
        .status()
        .unwrap();
    assert!(done.success(), "{}", path.display());
    path
}

/// A tool that says why it stops, and stops with an error.
#[allow(dead_code)]
pub fn failing(dir: &Path) -> PathBuf {
    script(dir.join("failing_ffprobe"), "echo boom >&2\nexit 3")
}
