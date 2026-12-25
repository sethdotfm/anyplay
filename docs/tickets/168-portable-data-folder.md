# 168 Keep settings and LUTs in a portable data folder

## Goal

An operator who runs AnyPlay from a zip on a USB drive or a share keeps their settings and LUT files with it, and picks a LUT from their own folder in two presses.

## Design

- `config_dir` chooses the settings folder: `ANYPLAY_CONFIG_DIR`, then `AnyPlay Data` beside the app when it exists, then the OS folder. On macOS "beside the app" means beside `AnyPlay.app`, never inside it. AnyPlay never makes the folder (ADR 0014).
- `LUTs` beside the settings file. LOAD lists its `.cube` files by name, with OPEN FILE (the system dialog) last. With no files, LOAD opens the dialog as before, starting in that folder. The folder is read when SETTINGS opens; a file is parsed only when chosen.
- The LUT in use stays unsaved (ADR 0012).
- SPEC 7.x (the LUT row) and the new 13.1, ADR 0015, and two rows in `docs/VERIFICATION.md`.

Source: operator request of 2026-12-21. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/settings.rs`, `crates/app/src/lut.rs`, `crates/app/src/app.rs` (LUT actions and the folder read)
- `crates/ui/src/action.rs`, `crates/ui/src/model.rs`, `crates/ui/src/shell.rs` (the menu flag), `crates/ui/src/panels/settings_panel.rs`
- `docs/SPEC.md`, `docs/adr/0015-portable-data-folder.md`, `docs/VERIFICATION.md`
- Tests: `crates/app/tests/settings.rs`, `crates/ui/tests/settings_panel.rs`

## Acceptance tests

- `portable_folder_beside_the_app_wins`
- `lut_folder_lists_cube_files_by_name`
- `load_lists_the_lut_folder`
