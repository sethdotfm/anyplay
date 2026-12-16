# 099 Make the timeline readable

## Goal

The hover time is large, the ruler labels have arrows that point at their ticks, IN and OUT can be cleared, and a loop of the whole file works.

## Design

- Hover timecode: at least twice the current size, with the token in `theme.rs`.
- Each ruler label starts with a small arrow that points at its tick, so the label reads as belonging to that tick.
- CLEAR IN and CLEAR OUT buttons appear when a point is set. Keys: Option+I clears IN, Option+O clears OUT, X clears both (X already exists; keep it).
- Full-length loop: IN at the first frame and OUT at the last frame is a valid range. LOOP with no range set loops the whole file. First check whether LOOP is disabled with no range set, and write the failing test.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/timeline.rs`
- `crates/ui/src/model.rs` (IN and OUT helpers)
- `crates/app/src/keys.rs`
- `crates/player/src/` (loop range)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md` 7.4

## Depends on

097, 098 (same band).

## Parallel with

100.

## Acceptance tests

- `hover_timecode_is_at_least_twice_the_old_size`
- `ruler_labels_have_arrows_at_the_tick`
- `clear_in_button_shows_only_when_in_is_set`
- `clear_out_button_shows_only_when_out_is_set`
- `option_i_clears_in`
- `option_o_clears_out`
- `x_clears_both_points`
- `in_at_zero_and_out_at_end_is_a_valid_range`
- `loop_with_no_range_loops_the_whole_file` (long)
- `loop_button_is_enabled_without_a_range`
