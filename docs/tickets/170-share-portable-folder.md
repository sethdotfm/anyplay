# 170 Share one portable folder between Mac and PC

## Goal

An operator carries AnyPlay for macOS and Windows on one USB drive and keeps their settings on every computer. They turn this on with one button.

## Design

- AnyPlay looks for `AnyPlay Data` beside the app, then one folder up (SPEC 13.1).
- `settings.json` has shared values at the top level and a section for each computer. A flat file from before moves over at the first save.
- A save merges into the file. It keeps keys and words that this version does not know.
- PORTABLE SETTINGS is the last row of SETTINGS, with MAKE PORTABLE and a ? that opens the help in the panel. The button makes the folder, copies the settings and the LUT files, and changes nothing if a step fails.
- A save that fails shows SETTINGS NOT SAVED in the top bar.
- The LUT list skips the `._` files that macOS writes on exFAT.

Source: operator request of 2026-12-22. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/settings.rs`, `crates/app/src/lut.rs`, `crates/app/src/app.rs` (the action, the row's view and the failed save)
- `crates/ui/src/action.rs`, `crates/ui/src/model.rs`, `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`, `crates/ui/src/shell.rs` (the help flag), `crates/ui/src/panels/settings_panel.rs`
- `README.md`, `docs/SPEC.md`, `docs/adr/0014-portable-data-folder.md`, `docs/VERIFICATION.md`
- Tests: `crates/app/tests/settings.rs`, `crates/ui/tests/settings_panel.rs`, `crates/ui/tests/shell.rs`

## Acceptance tests

- `two_computers_share_the_theme_and_keep_their_own_devices`
- `flat_settings_file_moves_into_the_computer_section`
- `save_keeps_what_a_newer_version_wrote`
- `portable_folder_one_level_up_serves_both_apps`
- `make_portable_copies_the_settings_and_luts`
- `make_portable_failure_keeps_the_old_folder`
- `failed_save_is_reported_once`
- `make_portable_sends_the_action_and_the_help_opens_under_it`
- `portable_row_shows_on_failed_or_nothing`
- `portable_help_scrolls_into_view_in_a_short_window`
