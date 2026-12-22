# 167 List recent files and streams under OPEN

## Goal

The operator opens a file or a stream from earlier in two presses, from the OPEN menu.

## Design

- The settings file keeps `recent_files`: the 10 newest files that opened, as full paths, newest first. A file that opens again moves to the top. A file is added when its open reaches READY, so every way in (dialog, drop, command line, Open With, a new window) counts and a failed open does not.
- The OPEN menu lists, under its three choices, the five newest files by name with FILE at the right, then the five newest streams with STREAM at the right.
- A recent file opens as `Action::OpenFile` does. A recent stream opens the OPEN STREAM panel with the URL filled, because the saved URL has no passphrase or password.
- SPEC 7.3 (the OPEN row) and 15 (recent files leave the out-of-scope list).

Source: operator request of 2026-12-21. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/settings.rs`, `crates/app/src/app.rs` (the READY hook and the view model)
- `crates/ui/src/model.rs`, `crates/ui/src/panels/top_bar.rs`, `crates/ui/src/panels/stream_panel.rs` (`use_url` is public)
- `docs/SPEC.md`
- Tests: `crates/app/tests/settings.rs`, `crates/ui/tests/top_bar.rs`

## Acceptance tests

- `recent_files_keep_ten_newest_first`
- `settings_round_trip`
- `open_menu_lists_recent_files_and_streams`
