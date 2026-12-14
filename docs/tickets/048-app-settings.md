# 048 App: settings file

## Goal

Load and save the settings of SPEC 7.12 and the pairing memory, and apply them.

## Owns

- `crates/app/src/settings.rs`
- Edits `crates/app/src/session.rs`

## Depends on

041, 047

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `settings_defaults`: A missing file gives the defaults of SPEC 7.12.
- `settings_damaged_file`: A damaged file gives the defaults and does not crash, and the next save replaces it.
- `settings_round_trip`: Save then load gives the same values, including pairings.
- `settings_written_only_on_sheet_close`: No write happens during a session except when the sheet closes or a pairing changes.
- `settings_atomic_write`: The save writes a temporary file and renames it.
- `hwdec_applies_next_open`: A change of hardware decode does not touch the running core.
