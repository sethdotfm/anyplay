# 070 Move the settings into the top bar

## Goal

No settings sheet. Every setting is one press away in the top bar.

## Design

- Remove the SETTINGS button, the sheet and the Cmd/Ctrl+, key.
- The top bar gets a group of compact controls between the file name and CLOSE:
  - PLAY ON OPEN, HARDWARE DECODE and COLOR CORRECTION as toggle buttons (selected is cyan).
  - AUDIO OUTPUT as a button that opens the shared menu from ticket 067, with the device name elided.
  - ALPHA BACKGROUND from ticket 064, as a menu button, once 064 is in.
- When the window is too narrow, the group folds into one OPTIONS menu button that holds the same controls. Set the fold width so nothing overlaps at the minimum window width of SPEC 7.2.
- Settings still save to the settings file as before.

## Owns

- `crates/ui/src/panels/top_bar.rs`, `crates/ui/src/panels/settings.rs` (delete), `crates/ui/src/panels/mod.rs`, `crates/ui/src/shell.rs`
- `crates/ui/src/action.rs` (remove `ShowSettings`, `HideSettings`), `crates/app/src/keys.rs`, `crates/app/src/app.rs` (those actions only)
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`, `docs/SPEC.md` 7.3 and 7.12
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`

## Depends on

Best after 067 (menu widget) and 064 (alpha setting). If those are not merged yet, build on main and rebase when they land; add the alpha control in whichever of 064 and 070 merges second.

## Parallel with

Conflicts with 061, 064, 067 and 069 in the top bar or settings. Rebase often.

## Acceptance tests

- `top_bar_has_setting_toggles`
- `toggle_sends_set_setting`
- `audio_output_menu_lists_devices`
- `narrow_top_bar_folds_into_options_menu`
- `no_settings_sheet` (no `ShowSettings` action, no Cmd/Ctrl+, key)
- `settings_still_saved` (app)
