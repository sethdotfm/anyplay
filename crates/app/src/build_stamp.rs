//! The git commit and the build date that the version hover shows. `build.rs` includes this file,
//! so it uses std only.

use std::path::Path;
use std::process::Command;

/// Short commit of the checkout at `root`, or `None` with no `.git` there (a source zip). The
/// check stops git from finding a parent repository that the source zip was unpacked into.
pub fn commit_in(root: &Path) -> Option<String> {
    if !root.join(".git").exists() {
        return None;
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()?;
    let commit = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !commit.is_empty()).then_some(commit)
}

/// UTC date of `unix_seconds` as YYYY-MM-DD.
pub fn date(unix_seconds: u64) -> String {
    // Civil-from-days (Howard Hinnant), for days since 1970-01-01.
    let z = (unix_seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_without_git_is_unknown() {
        let dir = std::env::temp_dir().join(format!("anyplay-no-git-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The temp dir may sit inside some other repository; the stamp must not take its commit.
        let commit = commit_in(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(commit, None);
        assert_eq!(commit_in(Path::new("/no/such/anyplay/dir")), None);
        assert_eq!(
            crate::app::build(None),
            None,
            "no commit must give no build, which the hover shows as UNKNOWN BUILD"
        );
    }

    #[test]
    fn build_stamp_reads_the_date() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_797_379_199), "2026-12-15");
        assert_eq!(date(1_797_379_200), "2026-12-16");
    }
}
