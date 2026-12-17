# 127 Make the scrub and the backward play smooth

## Goal

Dragging the playhead shows frames as the pointer moves, and a backward play is as even as a forward one.

## Design

- Measure first: a test or bench that drags across a 4K and an HD long-GOP file and records how often the picture updates during the drag and the delay to the last frame. Today SPEED scrub often shows nothing until release.
- Find the cause (seek rate limit, waiting on `seeking`, keyframe seeks of a long GOP, the render request path in `crates/app/src/video.rs`) and fix it. Options to weigh: `hr-seek` off with keyframe seeks during the drag, dropping a pending seek when a newer one arrives, requesting a repaint on each `playback-restart`, `--demuxer-cache` for backward steps.
- Backward play (J) is chunky. Shuttle backward by `play-direction=backward` where the file allows it, or smooth the seek ladder so the frames come at an even rate. Keep it silent.
- Record the numbers before and after in the commit body. Add the budgets to SPEC 7.12 and `cargo xtask bench`.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/player/src/transport.rs` (the seek and scrub path)
- `crates/app/src/video.rs` (repaint on new frames), `crates/app/src/mpv_player.rs` (seek events)
- `crates/ui/src/panels/timeline.rs` (drag input only)
- `xtask/src/bench.rs`, `docs/SPEC.md` 7.12

## Depends on

124 (same player transport file). Start after 124 lands.

## Parallel with

125, 126, 128.

## Acceptance tests

- `scrub_updates_the_picture_during_the_drag` (long)
- `scrub_drops_stale_seeks`
- `backward_play_frame_interval_is_even` (long)
- `scrub_4k_budget` (bench)
