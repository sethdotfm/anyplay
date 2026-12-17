# 078 Move the settings to one panel

## Goal

Each setting shows its name and its state. The same SETTINGS panel opens at every window size.

## Design

- One SETTINGS button in the top bar opens a 560 px panel under it. Five rows: PLAY ON OPEN, HARDWARE DECODE, COLOR CORRECTION (OFF and ON segments), AUDIO OUTPUT (a 320 px button with the device name and a caret), ALPHA BACKGROUND (CHECKERBOARD, BLACK, WHITE, GRAY segments). The last line is the build.
- The audio output list always has SYSTEM DEVICE as its first row, so it never opens empty.
- The five top-bar setting controls and OPTIONS are deleted. The version moves from the top bar to the panel and stays in the empty state. The settings file does not change.
- Esc, a press outside, or a press on SETTINGS closes the panel.
- Revision section C, Settings panel, and section D, complaint 4.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/top_bar.rs` (settings part), a new `crates/ui/src/panels/settings_panel.rs`, a segment widget in `crates/ui/src/widgets/`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (SETTINGS, ON, OFF)
- `crates/app/src/app.rs` (wiring only)
- `crates/ui/src/theme.rs`, `DESIGN.md` (`segment`, `settings-panel`), `docs/SPEC.md` 7.3 and 7.12

## Depends on

075.

## Parallel with

076, 077. 079 also edits `top_bar.rs`; land 078 first.

## Acceptance tests

- `settings_panel_names_each_setting`
- `switch_shows_off_and_on`
- `selected_segment_uses_latch`
- `audio_output_list_always_has_system_device`
- `top_bar_has_no_setting_controls`
- `settings_panel_is_the_same_at_1280_and_1440`
