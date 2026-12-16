# 071 Give the details tabs more room

## Goal

The FILE, VIDEO, AUDIO, COLOR and METADATA tabs show more rows without scrolling, and the operator can widen the right column.

## Design

- The right column gets a drag handle on its left edge. Width from 400 px to half the window, default 560 px. The width saves to the settings file.
- The tab area gets more height: the meters section shrinks its fixed parts (mode row, padding, brackets) and the meter bars scale with the room left, down to a minimum bar height token. The loudness section stays one row.
- Double click on the handle resets the width.
- New tokens go to `theme.rs` and `DESIGN.md` together.

## Owns

- `crates/ui/src/shell.rs` (`Regions`, the handle), `crates/ui/src/panels/meters.rs` (layout sizes only), `crates/ui/src/panels/tabs.rs`
- `crates/ui/src/action.rs` (`Action::SetRightWidth(f32)`), `crates/app/src/settings.rs` (the saved width)
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`, `docs/SPEC.md` 7.2

## Depends on

Nothing.

## Parallel with

Conflicts with 061 (`Regions`), 062 and 066 (`meters.rs`). Rebase on whichever lands first.

## Acceptance tests

- `right_column_default_width`
- `right_column_drag_changes_width_within_limits`
- `right_column_double_click_resets_width`
- `right_width_saved_and_restored` (app)
- `tabs_area_taller_than_before` (at 1440 x 900 the tab area is at least 40 % of the column)
- `meters_scale_to_min_bar_height`
