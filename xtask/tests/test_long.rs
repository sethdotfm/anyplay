//! `cargo xtask test-long` with a stand-in for cargo: what it asks for and what it makes of the
//! answer.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Says what the environment tells it to, as cargo and the test binaries would.
const FAKE_CARGO: &str = r#"
use std::env::{args, var};
use std::io::Write;
fn main() {
    let asked: Vec<String> = args().skip(1).collect();
    let mpv = var("ANYPLAY_REQUIRE_MPV").unwrap_or_default();
    std::fs::write(var("FAKE_LOG").unwrap(), format!("{}\nmpv={mpv}\n", asked.join(" "))).unwrap();
    for (text, file) in [("FAKE_SKIP", "ANYPLAY_SKIP_FILE"), ("FAKE_METRIC", "ANYPLAY_METRICS_FILE")] {
        if let Ok(line) = var(text) {
            let path = var(file).unwrap();
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
            writeln!(f, "{line}").unwrap();
        }
    }
    print!("{}", var("FAKE_OUT").unwrap());
    std::process::exit(var("FAKE_EXIT").unwrap().parse().unwrap());
}
"#;

struct Rig {
    dir: PathBuf,
    cargo: PathBuf,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir =
            std::env::temp_dir().join(format!("anyplay-test-long-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test-media")).unwrap();
        let src = dir.join("fake.rs");
        std::fs::write(&src, FAKE_CARGO).unwrap();
        let cargo = dir.join(format!("fake{}", std::env::consts::EXE_SUFFIX));
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let status = Command::new(rustc)
            .arg(&src)
            .arg("-o")
            .arg(&cargo)
            .status()
            .unwrap();
        assert!(status.success(), "the stand-in for cargo did not build");
        Rig { dir, cargo }
    }

    fn with_media(self) -> Rig {
        std::fs::write(self.dir.join("test-media/a.mov"), "x").unwrap();
        self
    }

    fn run(&self, out: &str, exit: i32, more: &[(&str, &str)]) -> Output {
        let _ = std::fs::remove_file(self.summary_file());
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["test-long", "a_filter"])
            .env("CARGO", &self.cargo)
            .env("CARGO_TARGET_DIR", self.dir.join("target"))
            .env("ANYPLAY_TEST_LONG_MEDIA", self.dir.join("test-media"))
            .env("GITHUB_STEP_SUMMARY", self.summary_file())
            .env("FAKE_LOG", self.dir.join("log"))
            .env("FAKE_OUT", out)
            .env("FAKE_EXIT", exit.to_string())
            .envs(more.iter().copied())
            .output()
            .unwrap()
    }

    fn summary_file(&self) -> PathBuf {
        self.dir.join("summary.md")
    }

    fn summary(&self) -> String {
        read(&self.summary_file())
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn test_long_runs_every_ignored_test_and_names_each_skip() {
    let rig = Rig::new("skip").with_media();
    let more = [
        ("FAKE_SKIP", "b: no window"),
        ("FAKE_METRIC", "loop cycles=50"),
    ];
    let out = rig.run("test a ... ok\ntest b ... ok\n", 0, &more);
    assert!(out.status.success(), "{out:?}");
    let log = read(&rig.dir.join("log"));
    let asked = log.lines().next().unwrap();
    assert!(
        asked.starts_with("test --workspace --no-fail-fast -- --ignored"),
        "{asked}"
    );
    assert!(asked.ends_with(" a_filter"), "{asked}");
    assert!(
        asked.contains("--skip deps_windows"),
        "this target folder holds no Windows libraries: {asked}"
    );
    assert!(log.contains("mpv=1"), "a missing libmpv is an error: {log}");
    let summary = rig.summary();
    for want in ["- b: no window", "0 failed, 3 skipped", "loop cycles=50"] {
        assert!(summary.contains(want), "no {want:?} in:\n{summary}");
    }

    // The files of the last run do not leak into the next one.
    assert!(rig.run("test a ... ok\n", 0, &[]).status.success());
    let summary = rig.summary();
    assert!(
        !summary.contains("no window") && !summary.contains("cycles"),
        "{summary}"
    );
}

#[test]
fn test_long_fails_on_a_failure_a_crash_and_an_empty_run() {
    let rig = Rig::new("fail").with_media();
    for (what, out, exit, want) in [
        (
            "failure",
            "test a ... ok\ntest b ... FAILED\n",
            101,
            "1 long test(s) failed: b",
        ),
        (
            "crash",
            "test a ... ok\ntest b ... ",
            101,
            "crashed test binary",
        ),
        ("empty run", "running 0 tests\n", 0, "no long test ran"),
        ("only skips", "test a ... ok\n", 0, "was a skip"),
    ] {
        let skip = [("FAKE_SKIP", "a: no window")];
        let more: &[_] = if what == "only skips" { &skip } else { &[] };
        let got = rig.run(out, exit, more);
        assert_eq!(got.status.code(), Some(1), "{what}: {got:?}");
        let err = String::from_utf8_lossy(&got.stderr);
        assert!(err.contains(want), "{what}: {err}");
        assert_eq!(
            rig.summary().contains("cargo reported an error"),
            exit != 0,
            "{what}"
        );
    }
}

#[test]
fn test_long_needs_the_test_media() {
    let rig = Rig::new("media");
    let out = rig.run("test a ... ok\n", 0, &[]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("gen-media"));
    assert!(!rig.dir.join("log").exists(), "cargo must not start");
}
