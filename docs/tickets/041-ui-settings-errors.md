# 041 UI: settings sheet and error text

## Goal

Draw the settings sheet (SPEC 7.12) and the error text in the picture area for the Failed state (SPEC 9).

## Owns

- `crates/ui/src/panels/settings.rs`, `crates/ui/src/panels/error_text.rs`
- `crates/ui/tests/settings.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `settings_shows_four`: The sheet shows the four settings with their current values.
- `settings_toggle_returns_action`: Each change returns `Action::SetSetting`.
- `settings_close_with_escape`: Escape and CLOSE on the sheet return `Action::HideSettings`.
- `settings_hwdec_note`: Hardware decode shows the line that it applies at the next open.
- `error_text_each_failed_state`: Each Failed reason of SPEC 9 (cannot play, not found, cannot read, camera disconnected, the two permission states) shows its label in the warning style with one reason line.
- `error_text_permission_help`: The permission states show where the system setting is, for macOS and for Windows.
