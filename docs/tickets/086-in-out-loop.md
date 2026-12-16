# 086 Add IN and OUT points and the loop

## Goal

The operator marks a range on the timeline, plays it in a loop, and gets numbers for that range.

## Design

- The range lives in the session state and lasts until the file closes.
- Two caps (IN, OUT) above the track rest at the ends in grey with no range. With a range they use the accent (the range is selected to act on, revision section H), an accent line joins them, and the track outside is darker (#1c1c1c).
- Keys: I sets IN at the playhead, O sets OUT, X clears both. If IN would be at or after OUT, the other point goes back to its end. Drag a cap in one-frame steps with the picture following; double-click a cap to clear its point.
- LOOP (in the timeline band) is on when a range is set; Shift+L or a press turns it off. PLAY inside the range uses mpv `ab-loop-a` and `ab-loop-b`.
- Live mode has no range, no caps and no LOOP.
- Revision section C, IN and OUT points.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/player/src/` (ab-loop)
- `crates/app/src/session.rs`, `crates/app/src/keys.rs`
- `crates/ui/src/panels/timeline.rs` (caps and range only), `crates/ui/src/model.rs`, `crates/ui/src/action.rs`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (IN, OUT, LOOP)
- `crates/ui/src/theme.rs`, `DESIGN.md` (`timeline-cap`, `timeline-range`, `timeline-outside`), `docs/SPEC.md` 4.3, 5.3, 7.7

## Depends on

084 (the band layout).

## Parallel with

085. 087 and the range part of 088 depend on it.

## Acceptance tests

- `key_i_sets_in_at_playhead`
- `key_o_sets_out_at_playhead`
- `key_x_clears_the_range`
- `in_after_out_resets_out`
- `cap_drag_moves_in_frame_steps`
- `cap_double_click_clears_its_point`
- `caps_rest_at_the_ends_with_no_range`
- `range_uses_accent_on_the_track`
- `loop_is_on_when_a_range_is_set`
- `loop_off_plays_through_out`
- `loop_is_disabled_with_no_range`
- `live_mode_has_no_range`
- `play_loops_from_out_to_in` (long)
