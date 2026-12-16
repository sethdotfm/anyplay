# 069 Show the version number

## Goal

The operator can read the AnyPlay version in the window, so a report names the build.

## Design

- The right end of the top bar shows the version in secondary text, for example "0.1.0". Hover shows the full build: version, short git commit and build date.
- The empty state shows the same version under the open hint.
- The text comes from `CARGO_PKG_VERSION` and a commit hash set at build time. A build with no git (a source zip) shows "UNKNOWN BUILD" on hover.

## Owns

- `crates/ui/src/panels/top_bar.rs` (the version text only), `crates/ui/src/empty.rs`, `crates/ui/src/model.rs` (`TopBar::version`, `TopBar::build`)
- `crates/app/build.rs` (new, sets the commit and date) and the line in `crates/app/src/session.rs` that fills the model
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`, `DESIGN.md` (top bar section), `docs/SPEC.md` 7.3

## Depends on

Nothing.

## Parallel with

070 also edits the top bar. Rebase on whichever lands first.

## Acceptance tests

- `top_bar_shows_version`
- `version_hover_shows_commit_and_date`
- `empty_state_shows_version`
- `build_info_without_git_is_unknown` (app)
