# 096 Resize the meters by dragging

## Goal

The operator drags the split between the meters and the tabs to give the meters more or less height, and the choice is kept.

## Design

- A drag handle sits on the border between the meter area and the tab content. Limits: the meters keep at least 120 px and the tabs keep at least 160 px.
- Double click on the handle resets the height. The setting is saved in the settings file. The shared-height rule of 088 still applies when the window changes size.
- Take the handle size and color from `theme.rs`.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/shell.rs`
- `crates/ui/src/panels/meters.rs` (height input)
- `crates/ui/src/theme.rs`, `DESIGN.md` (handle token)
- `crates/app/src/settings.rs`

## Depends on

094, 095 (same files).

## Parallel with

none.

## Acceptance tests

- `meter_split_drag_changes_height`
- `meter_height_respects_both_minimums`
- `meter_split_double_click_resets`
- `meter_height_is_saved_and_loaded`
- `meter_bars_scale_with_the_height`
