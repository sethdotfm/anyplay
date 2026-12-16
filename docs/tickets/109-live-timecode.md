# 109 Use one clock for every live time

## Goal

Every time shown in live mode comes from one clock, so the sidebar, the CLIP time and the loudness start agree.

## Design

- One clock for the sidebar FROM and TO, the CLIP first time and the loudness FROM: the system time of day, or the embedded timecode when the source carries one.
- Bug seen: CLIP shows 23:36:42:23 while TRUE PEAK shows 00:00:12:29 for one live run. Find where each time is made and route both through one function.
- Add a `LiveClock` type with a fake source for tests.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/session.rs`
- `crates/app/src/audio.rs`
- `crates/app/src/faults.rs`
- `crates/ui/src/panels/loudness.rs`
- `docs/SPEC.md` 7.11

## Depends on

108 (same live files).

## Parallel with

110.

## Acceptance tests

- `live_clock_uses_time_of_day_without_timecode`
- `live_clock_uses_embedded_timecode_when_present`
- `clip_time_and_true_peak_time_use_the_same_clock`
- `sidebar_from_and_to_use_the_live_clock`
- `loudness_from_uses_the_live_clock`
