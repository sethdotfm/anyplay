//! `cargo xtask test-long`: runs every `#[ignore = "long"]` test of the workspace, xtask's own
//! included, then prints and publishes a summary that names each skip, so a skip can never pass
//! as a pass.
//!
//! Tests report a skip as one `name: reason` line in the file named by `ANYPLAY_SKIP_FILE`, and
//! a number they want in the summary (the release loop's) as one line in `ANYPLAY_METRICS_FILE`.
//! `ANYPLAY_REQUIRE_MPV=1` makes a missing libmpv a build error instead of a stub build.

use crate::package::{summary, target_dir};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub passed: Vec<String>,
    pub failed: Vec<String>,
    /// Tests that libtest listed as ignored although `--ignored` asked for them.
    pub not_run: Vec<String>,
}

/// Reads libtest's pretty output: `test <name> ... ok|FAILED|ignored`.
pub fn parse_results(output: &str) -> Results {
    let mut r = Results::default();
    for line in output.lines() {
        let Some(rest) = line.strip_prefix("test ") else {
            continue;
        };
        let Some((name, outcome)) = rest.rsplit_once(" ... ") else {
            continue;
        };
        let name = name.to_string();
        match outcome.trim() {
            "ok" => r.passed.push(name),
            "FAILED" => r.failed.push(name),
            o if o.starts_with("ignored") => r.not_run.push(name),
            _ => {}
        }
    }
    r
}

/// Filters that this host cannot run, with the reason that goes into the summary. The Windows
/// package tests stage the real Windows DLLs, which only a Windows job (or a dev Mac that has
/// run the deps build) holds.
pub fn host_skips(windows_deps_present: bool) -> Vec<(&'static str, &'static str)> {
    if windows_deps_present {
        return Vec::new();
    }
    vec![
        (
            "deps_windows",
            "target/deps/windows-x64 is not on this host",
        ),
        (
            "package_windows::tests::package::",
            "target/deps/windows-x64 is not on this host",
        ),
    ]
}

/// The skip lines of the run: those the host rules added and those the tests wrote.
pub fn skip_lines(host: &[(&str, &str)], from_tests: &str) -> Vec<String> {
    let mut out: Vec<String> = host
        .iter()
        .map(|(filter, why)| format!("{filter}*: {why}"))
        .collect();
    out.extend(
        from_tests
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string),
    );
    out
}

pub fn render_summary(
    platform: &str,
    r: &Results,
    skips: &[String],
    metrics: &str,
    cargo_ok: bool,
) -> String {
    let mut s = format!(
        "### Long tests ({platform})\n\n{} passed, {} failed, {} skipped{}\n",
        r.passed.len(),
        r.failed.len(),
        skips.len() + r.not_run.len(),
        if cargo_ok {
            ""
        } else {
            ", cargo reported an error"
        },
    );
    if !r.failed.is_empty() {
        s.push_str("\nFailed:\n\n");
        for n in &r.failed {
            s.push_str(&format!("- `{n}`\n"));
        }
    }
    s.push_str("\nSkipped:\n\n");
    if skips.is_empty() && r.not_run.is_empty() {
        s.push_str("- none\n");
    }
    for l in skips {
        s.push_str(&format!("- {l}\n"));
    }
    for n in &r.not_run {
        s.push_str(&format!("- `{n}`: listed as ignored, not run\n"));
    }
    let metrics: Vec<&str> = metrics.lines().filter(|l| !l.trim().is_empty()).collect();
    if !metrics.is_empty() {
        s.push_str("\nNumbers:\n\n```\n");
        for l in metrics {
            s.push_str(l);
            s.push('\n');
        }
        s.push_str("```\n");
    }
    s
}

/// Whether a test wrote a skip line, `name: reason`. The name has no module path there.
fn skipped(test: &str, from_tests: &str) -> bool {
    let short = test.rsplit("::").next().unwrap_or(test);
    from_tests
        .lines()
        .filter_map(|l| l.trim().split_once(": "))
        .any(|(name, _)| name == test || name == short)
}

/// A run that ran nothing, or only skips, or failed, or could not finish is an error.
/// `from_tests` has the skip lines that the tests wrote.
pub fn verdict(r: &Results, from_tests: &str, cargo_ok: bool) -> Result<(), String> {
    if !r.failed.is_empty() {
        return Err(format!(
            "{} long test(s) failed: {}",
            r.failed.len(),
            r.failed.join(", ")
        ));
    }
    if !cargo_ok {
        return Err("cargo test failed (a build error or a crashed test binary)".into());
    }
    if r.passed.is_empty() {
        return Err("no long test ran".into());
    }
    // libtest counts a test that skips itself as passed.
    if r.passed.iter().all(|t| skipped(t, from_tests)) {
        return Err("every long test that ran was a skip".into());
    }
    Ok(())
}

/// Where the tests of the crates read the media. Only the tests of this command set the variable.
fn media_dir() -> PathBuf {
    std::env::var_os("ANYPLAY_TEST_LONG_MEDIA")
        .map_or_else(crate::gen_media::default_out_dir, PathBuf::from)
}

fn out_dir() -> PathBuf {
    target_dir().join("test-long")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let media = media_dir();
    if !media.is_dir()
        || std::fs::read_dir(&media)
            .map_err(|e| e.to_string())?
            .next()
            .is_none()
    {
        return Err(format!(
            "{} is empty: run `cargo xtask gen-media` first",
            media.display()
        ));
    }
    let dir = out_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let skip_file = dir.join("skips.txt");
    let metrics_file = dir.join("metrics.txt");
    for f in [&skip_file, &metrics_file] {
        let _ = std::fs::remove_file(f);
    }

    let host = host_skips(target_dir().join("deps/windows-x64/bin").is_dir());
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    // --no-fail-fast: one failing test binary must not hide the rest.
    cmd.args(["test", "--workspace", "--no-fail-fast", "--", "--ignored"]);
    for (filter, _) in &host {
        cmd.args(["--skip", filter]);
    }
    // Extra arguments are libtest filters, to run a part of the group by hand.
    cmd.args(args)
        .env("ANYPLAY_REQUIRE_MPV", "1")
        .env("ANYPLAY_SKIP_FILE", &skip_file)
        .env("ANYPLAY_METRICS_FILE", &metrics_file)
        .stdout(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start cargo: {e}"))?;
    let mut output = String::new();
    for line in BufReader::new(child.stdout.take().expect("piped")).lines() {
        let line = line.map_err(|e| e.to_string())?;
        println!("{line}");
        output.push_str(&line);
        output.push('\n');
    }
    let cargo_ok = child.wait().map_err(|e| e.to_string())?.success();

    let results = parse_results(&output);
    let from_tests = std::fs::read_to_string(&skip_file).unwrap_or_default();
    let skips = skip_lines(&host, &from_tests);
    let metrics = std::fs::read_to_string(&metrics_file).unwrap_or_default();
    let text = render_summary(std::env::consts::OS, &results, &skips, &metrics, cargo_ok);
    println!("\n{text}");
    summary(&text);
    verdict(&results, &from_tests, cargo_ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: &str = "running 4 tests\n\
        test a::first ... ok\n\
        test a::second ... FAILED\n\
        test a::third ... ignored, long\n\
        test a::fourth - should panic ... ok\n\
        \nfailures:\n    a::second\n\ntest result: FAILED. 2 passed; 1 failed; 1 ignored\n";

    #[test]
    fn parse_results_sorts_outcomes_and_ignores_summary_lines() {
        let r = parse_results(OUT);
        assert_eq!(r.passed, ["a::first", "a::fourth - should panic"]);
        assert_eq!(r.failed, ["a::second"]);
        assert_eq!(r.not_run, ["a::third"]);
    }

    #[test]
    fn ci_skip_report_lists_every_skip_by_name() {
        let host = host_skips(false);
        let skips = skip_lines(
            &host,
            "bundle_runs_from_other_path: no GL context\n\nrelease_loop: no window\n",
        );
        let text = render_summary("macos", &parse_results(OUT), &skips, "", true);
        for want in [
            "deps_windows*:",
            "package_windows::tests::package::*:",
            "bundle_runs_from_other_path: no GL context",
            "release_loop: no window",
            "`a::third`: listed as ignored, not run",
            "1 failed, 5 skipped",
        ] {
            assert!(text.contains(want), "missing {want:?}:\n{text}");
        }
    }

    /// A crash ends the output in the middle of a test: no FAILED line, only cargo's exit code.
    #[test]
    fn a_crashed_test_binary_is_an_error_and_shows_in_the_summary() {
        let r = parse_results("running 2 tests\ntest a::first ... ok\ntest a::second ... ");
        assert_eq!(r.passed, ["a::first"]);
        assert!(r.failed.is_empty());
        assert!(verdict(&r, "", false).is_err());
        let text = render_summary("macos", &r, &[], "", false);
        assert!(text.contains("cargo reported an error"), "{text}");
        assert!(!render_summary("macos", &r, &[], "", true).contains("error"));
    }

    #[test]
    fn a_run_without_skips_says_none() {
        let text = render_summary("windows", &Results::default(), &[], "", true);
        assert!(text.contains("- none"), "{text}");
    }

    #[test]
    fn ci_release_loop_both_puts_the_numbers_in_the_summary() {
        let metrics = "release_loop cycles=50 handles_delta=0 rss_delta_mb=1.2\n\n";
        let text = render_summary("macos", &parse_results(OUT), &[], metrics, true);
        assert!(
            text.contains("```\nrelease_loop cycles=50 handles_delta=0 rss_delta_mb=1.2\n```"),
            "{text}"
        );
        assert!(!render_summary("macos", &Results::default(), &[], "\n", true).contains("Numbers"));
    }

    #[test]
    fn windows_tests_are_skipped_only_when_their_deps_are_missing() {
        assert!(host_skips(true).is_empty());
        let names: Vec<_> = host_skips(false).iter().map(|(f, _)| *f).collect();
        assert_eq!(names, ["deps_windows", "package_windows::tests::package::"]);
    }

    #[test]
    fn verdict_fails_on_failures_a_broken_cargo_and_an_empty_run() {
        let ok = Results {
            passed: vec!["x".into()],
            ..Results::default()
        };
        assert!(verdict(&ok, "", true).is_ok());
        assert!(
            verdict(&ok, "", false)
                .unwrap_err()
                .contains("cargo test failed")
        );
        assert!(
            verdict(&Results::default(), "", true)
                .unwrap_err()
                .contains("no long test ran")
        );
        let bad = parse_results(OUT);
        assert!(verdict(&bad, "", false).unwrap_err().contains("a::second"));
    }

    #[test]
    fn verdict_fails_when_every_test_recorded_a_skip() {
        let r = Results {
            passed: vec!["window".into(), "tests::bench_launch".into()],
            ..Results::default()
        };
        let all = "window: no GL context\nbench_launch: no release binary\n";
        assert!(verdict(&r, all, true).unwrap_err().contains("skip"));
        assert!(verdict(&r, "window: no GL context\n", true).is_ok());
        // Part of another name is not a skip of this test.
        assert!(verdict(&r, "window_2: x\nbench: y\n", true).is_ok());
    }
}
