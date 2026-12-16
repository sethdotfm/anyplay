# 136 Type a timecode for IN or OUT

## Goal

The operator sets IN or OUT to an exact frame by typing it.

## Design

- A click on the IN or OUT cap on the timeline opens a small timecode field at the cap, filled with the current value and fully selected. A drag on the cap still moves the point, so only a press with no drag opens the field.
- The field takes `HH:MM:SS:FF` in the file's timecode (start timecode and rate, drop-frame with `;`), and also short forms: `SS:FF`, `MM:SS:FF`, and plain frames as `+N` or a number with `f`. Use the probe crate's timecode math; do not write new parsing if it exists.
- Return sets the point (`Action::SetIn` / `Action::SetOut` in seconds) and closes. Escape closes without change (it joins the Escape order). A press outside closes without change.
- An invalid or out-of-range value marks the field with the caution color and the label text that says why (for example AFTER OUT, NOT A TIMECODE) and does not close. IN must stay before OUT.
- Keyboard focus in the field blocks the transport keys (the existing text-field guard).

Source: operator feedback of 2026-12-16: "clicking on an in or out point should let me type in a timecode." Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/timeline.rs` (the caps and the field)
- `crates/ui/src/shell.rs` (only the Escape layer)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `crates/probe/src/timecode.rs` (only if a parse function is missing)
- `docs/SPEC.md` (the timeline section)
- Tests: `crates/ui/tests/timeline.rs`, `crates/ui/tests/escape.rs`

## Depends on

Nothing open. Parallel with 135.

## Acceptance tests

- `click_on_in_cap_opens_a_timecode_field`
- `drag_on_in_cap_moves_the_point_and_opens_nothing`
- `typed_timecode_sets_in_on_return`
- `typed_timecode_sets_out_on_return`
- `short_timecode_forms_are_accepted`
- `drop_frame_timecode_is_parsed`
- `in_after_out_is_refused_with_a_reason`
- `escape_closes_the_field_without_a_change`
