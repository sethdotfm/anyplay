# 076 Fix the speed readout and menu

## Goal

The SPEED box keeps one size and one type size for every value, and the speed menu shows every value in full.

## Design

- The box is 104 x 64 px. The value is one format: a reserved sign column, one digit, a point, two decimals and the times sign (" 1.00×", "−2.00×"), always in the readout style. The rule that a wide value drops to the data size is deleted.
- The menu is as wide as the box and opens above it. Six 40 px rows: 0.25×, 0.50×, 1.00×, 1.50×, 2.00×, 4.00× in Mono 16 px.
- Drag, click and double-click from ticket 065 stay as they are.
- Revision section D, complaints 1 and 2.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/transport.rs` (speed only)
- `crates/ui/src/labels.rs` (speed text)
- `crates/ui/src/theme.rs`, `DESIGN.md` (`button-speed` width), `docs/SPEC.md` 7.7 (speed)

## Depends on

075 for the menu width helper.

## Parallel with

077, 078.

## Acceptance tests

- `speed_text_has_two_decimals`
- `speed_readout_keeps_its_size_for_every_value`
- `speed_menu_shows_every_value`
- `speed_menu_is_as_wide_as_the_button`
