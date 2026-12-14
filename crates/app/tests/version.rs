use anyplay_app::cli::Cli;
use std::process::Command;

#[test]
fn version_flag_prints_and_exits() {
    assert!(Cli::parse(["--version"]).unwrap().version);
    let out = Command::new(env!("CARGO_BIN_EXE_anyplay"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("anyplay {}\n", env!("CARGO_PKG_VERSION"))
    );
}
