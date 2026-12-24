//! `cargo xtask docs`: the offline copy of `site/docs`, which the packages ship and HELP opens.
//! It needs Node; the version is in `site/package.json`.

use crate::package::{dir_size, run_checked, workspace_root};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folder name in both packages. `crates/app/src/help.rs` looks for it.
pub const FOLDER: &str = "docs";
/// Files that HELP cannot work without.
pub const NEEDED: &[&str] = &[
    "index.html",
    "search-index.js",
    "assets/site.css",
    "assets/site.js",
];

pub fn run(_args: &[String]) -> Result<(), String> {
    let dir = build()?;
    println!(
        "{}: {:.2} MB",
        dir.display(),
        crate::package::mb(dir_size(&dir)?)
    );
    Ok(())
}

/// Builds the offline copy and returns its folder.
pub fn build() -> Result<PathBuf, String> {
    let root = workspace_root();
    for args in [
        &["ci", "--no-audit", "--no-fund"][..],
        &["run", "build:offline"],
    ] {
        run_checked(
            Command::new(if cfg!(windows) { "npm.cmd" } else { "npm" })
                .args(args)
                .env("ASTRO_TELEMETRY_DISABLED", "1")
                .current_dir(root.join("site")),
        )
        .map_err(|e| format!("{e}\nThe documentation needs Node, see site/README.md"))?;
    }
    // Astro writes here whatever CARGO_TARGET_DIR says.
    let out = root.join("target/site/offline");
    check(&out)?;
    Ok(out)
}

/// An error that names each needed file that `dir` lacks.
pub fn check(dir: &Path) -> Result<(), String> {
    let missing: Vec<&str> = NEEDED
        .iter()
        .copied()
        .filter(|f| !dir.join(f).is_file())
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("{} lacks {}", dir.display(), missing.join(", ")))
    }
}

/// Copies the built documentation `from` to the new folder `to`.
pub fn copy(from: &Path, to: &Path) -> Result<(), String> {
    check(from)?;
    copy_tree(from, to)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (path, dest) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_tree(&path, &dest)?;
        } else {
            std::fs::copy(&path, &dest).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// A stand-in for the built documentation, for the layout tests.
#[cfg(test)]
pub fn stand_in(dir: &Path) {
    for f in NEEDED {
        let path = dir.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "docs").unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_copy_keeps_the_folders_and_refuses_an_incomplete_build() {
        let dir = std::env::temp_dir().join(format!("anyplay-docs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (from, to) = (dir.join("from"), dir.join("to"));
        stand_in(&from);
        copy(&from, &to).unwrap();
        assert_eq!(check(&to), Ok(()));
        std::fs::remove_file(from.join("search-index.js")).unwrap();
        let err = copy(&from, &dir.join("again")).unwrap_err();
        assert!(err.contains("search-index.js"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
