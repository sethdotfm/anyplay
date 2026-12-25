use std::path::Path;
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn cargo() -> Command {
    let mut c = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    c.current_dir(root());
    c
}

#[test]
fn workspace_builds() {
    let status = cargo().args(["build", "--workspace"]).status().unwrap();
    assert!(status.success());
}

#[test]
fn xtask_lists_subcommands() {
    let out = cargo().args(["xtask", "--help"]).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let listed: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("  ")?.split_whitespace().next())
        .collect();
    for name in [
        "deps",
        "gen-media",
        "gen-samples",
        "test-long",
        "bench",
        "docs",
        "decklink-helper",
        "ndi-helper",
        "package",
    ] {
        assert!(listed.contains(&name), "missing {name} in:\n{text}");
    }
}

/// xtask is in the workspace of the app, so its own start would repair the file before the
/// `--locked` of a package build reads it.
#[test]
fn xtask_stops_on_a_wrong_lock_file() {
    let dir = std::env::temp_dir().join(format!("anyplay-lock-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::copy(
        root().join(".cargo/config.toml"),
        dir.join(".cargo/config.toml"),
    )
    .unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
    let manifest =
        "[package]\nname = \"xtask\"\nversion = \"0.2.0\"\nedition = \"2021\"\n[workspace]\n";
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    let lock = |version: &str| {
        format!("version = 4\n\n[[package]]\nname = \"xtask\"\nversion = \"{version}\"\n")
    };
    let run = |version: &str| {
        std::fs::write(dir.join("Cargo.lock"), lock(version)).unwrap();
        cargo()
            .current_dir(&dir)
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .args(["--offline", "xtask"])
            .output()
            .unwrap()
    };
    let right = run("0.2.0");
    assert!(right.status.success(), "{right:?}");
    let wrong = run("0.1.0");
    assert!(!wrong.status.success(), "{wrong:?}");
    let after = std::fs::read_to_string(dir.join("Cargo.lock")).unwrap();
    assert_eq!(after, lock("0.1.0"), "the file was repaired");
    std::fs::remove_dir_all(&dir).unwrap();
}
