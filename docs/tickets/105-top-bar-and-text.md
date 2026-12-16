# 105 Fix the top bar, the text and Escape

## Goal

CLOSE sits beside OPEN, button text is centered by what shows, the open area has no version number, errors read big, and Escape closes every modal.

## Design

- Move CLOSE next to OPEN in the top bar.
- Remove the version number from the empty and open-file area (the settings panel keeps the build line).
- Button text alignment: center by the visible text, not by the galley box. The ANALYZE caret button centers its label over the full rect including the caret zone, so the text sits left of its padded center; center the label in the text zone. Add one helper in `widgets/button.rs` that centers by ink bounds, and test with pixel bounds.
- Primary error text in the middle of the picture: at least 2x the current size.
- Escape closes the topmost of: settings panel, any menu, the ANALYZE menu, the dial of 098, the shortcuts panel of 106. One rule in one place; one test for each.

- CLOSE has two steps. With a file open it reads CLOSE, uses the warn color (`status-warn`) on hover, and closes the file. With nothing open it reads EXIT, uses the error red on hover, and closes the window (quits this window).
- The ANALYZE control uses the warn color on hover.
- ANALYZE leaves the top bar and returns to the FILE tab, the drawer in the right column. Keep the ANALYZE FILE and ANALYZE RANGE choice and the spinner. This reverses 079; update `docs/SPEC.md`, `DESIGN.md` and the 079 test names that no longer hold.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/top_bar.rs`
- `crates/ui/src/widgets/button.rs`
- `crates/ui/src/shell.rs` (Escape rule)
- `crates/ui/src/panels/picture.rs` (error text) if 101 has merged, else `app.rs`
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`
- `crates/ui/src/panels/file_tab.rs` (ANALYZE moves here)

## Depends on

Nothing.

## Parallel with

106, 107, 111 touch shell and top bar; do them in order.

## Acceptance tests

- `close_sits_next_to_open`
- `open_area_shows_no_version_number`
- `button_text_is_centered_by_ink_bounds`
- `analyze_label_is_centered_in_the_text_zone`
- `error_text_is_at_least_twice_the_old_size`
- `escape_closes_the_settings_panel`
- `escape_closes_an_open_menu`
- `escape_closes_the_analyze_menu`
- `escape_closes_the_speed_dial`
- `escape_closes_the_shortcuts_panel`
- `escape_closes_only_the_topmost`
- `close_reads_close_with_a_file_open`
- `close_hover_is_warn_with_a_file_open`
- `close_closes_the_file`
- `close_reads_exit_with_nothing_open`
- `exit_hover_is_error_red`
- `exit_closes_the_window`
- `analyze_hover_is_warn`
- `analyze_is_not_in_the_top_bar`
- `analyze_lives_in_the_file_tab`
- `analyze_keeps_the_file_or_range_choice_and_the_spinner`
