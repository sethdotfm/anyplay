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
    for name in ["deps", "gen-media", "test-long", "bench", "package"] {
        assert!(text.contains(name), "missing {name} in:\n{text}");
    }
}
