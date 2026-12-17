# 139 Clear a channel's clip by clicking it

## Goal

The operator clears the clip warning of one channel with a click on that channel, and all of them with a shift click, without RESET.

## Design

- A click on a channel meter that shows a latched clip (or true-peak over) clears that channel's latch and its CH n CLIP alarm. Other channels keep theirs. The timeline fault marks of earlier clips stay; only the live latch and the sidebar alarm clear, like RESET does for all.
- Shift+click on any channel meter clears the latches of every channel, the same as the clip part of RESET. It does not touch solo, mute, routes, loudness or the volume.
- A click on a channel with no latch keeps today's meaning (solo, mute or monitor per the mode row). A click on a latched channel only clears; the next click does the mode action.
- Hover text on a latched channel says what a click does (for example CLEAR CLIP, and SHIFT TO CLEAR ALL). Labels in `labels.rs` with approved words.
- Update SPEC (the meters section and the fault table: CH n CLIP is cleared by RESET or a click on its channel).

Source: operator feedback of 2026-12-16: "Clicking on a peaked channel should reset the warning and clear it for the one, shift clicking clears warnings for all." Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/meters.rs`, `crates/ui/src/action.rs` (a `ClearClip(Option<usize>)` action or similar)
- `crates/app/src/session.rs`, `crates/app/src/faults.rs` (clearing one channel's latch and alarm), `crates/app/src/app.rs` (the action arm)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only), `docs/SPEC.md`
- Tests: `crates/ui/tests/meters.rs`, `crates/app/tests/*` for the latch

## Depends on

129 (merged). 131 also edits `session.rs` and `faults.rs`; whichever lands second merges.

## Acceptance tests

- `click_on_a_clipped_channel_clears_only_its_latch`
- `shift_click_clears_every_clip_latch`
- `clear_clip_keeps_solo_mute_and_routes`
- `click_on_an_unlatched_channel_keeps_the_mode_action`
- `cleared_channel_alarm_leaves_the_sidebar`
- `clip_marks_on_the_timeline_stay_after_a_clear`
