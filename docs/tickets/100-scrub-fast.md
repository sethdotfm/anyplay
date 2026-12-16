# 100 Make scrubbing fast and quiet

## Goal

Scrubbing a high-resolution file keeps up with the pointer, and the dropped-frame count does not rise from the seeks.

## Design

- During a scrub drag use keyframe seeks (`absolute+keyframes`, no exact seek). On release do one exact seek to the frame under the pointer. The `SeekCoalescer` limits (40 ms minimum, 250 ms maximum wait) stay.
- Drop events from seeking: while a seek or scrub is active, and for a settle time of 500 ms after it, `DropLog` and `DropCounter` ignore dropped frames. The settle time is a named constant.
- Measure at 4K with `cargo xtask bench`: add a scrub case that moves 200 steps and records the worst step time. The budget goes in SPEC section 11. Say in the PR what the local numbers were; the cloud runner cannot run it.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/player/src/transport.rs`
- `crates/player/src/video_info.rs` (DropCounter)
- `crates/app/src/faults.rs` (DropLog)
- `crates/player/src/options.rs`
- `xtask/src/bench*`, `docs/SPEC.md` 11

## Depends on

097 (transport files).

## Parallel with

none.

## Acceptance tests

- `scrub_drag_uses_keyframe_seeks`
- `scrub_release_does_one_exact_seek`
- `coalescer_limits_hold_during_a_drag`
- `drop_log_ignores_drops_while_seeking`
- `drop_log_ignores_drops_for_the_settle_time_after_a_seek`
- `drop_log_counts_drops_after_the_settle_time`
- `scrub_4k_worst_step_within_budget` (long)
