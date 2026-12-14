# 049 Resource release test

## Goal

Prove the limits of SPEC 10.3 with a loop of open and close cycles through the real session code.

## Owns

- `crates/app/src/release.rs` (the release steps of SPEC 10.2, moved out of `session.rs`)
- `crates/app/tests/release_loop.rs`
- `xtask/src/proc_stats.rs` (child count, handle count and RSS for macOS and Windows)

## Depends on

045, 048

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `release_loop`: Long, macOS and Windows CI, no window (`vo=null`, `ao=null`). 50 cycles over six files (MXF with 16 tracks, ProRes, HEVC, AVI, MKV, truncated): open, wait for first frame, start MEASURE FILE on every second cycle, play 300 ms on every third, close. After each close assert: 0 child processes within 200 ms, the media file not open in this process within 500 ms (Windows: rename it and rename it back), no tap pipe left, no reader thread left.
- `release_loop_handles_flat`: After cycle 50 the open handle count is within 4 of the count after cycle 5.
- `release_loop_rss_flat`: RSS after cycle 50 is within 15 MB of RSS after cycle 10, and a line fit over cycles 10 to 50 has a slope under 0.1 MB for each cycle.
- `release_after_immediate_close`: Close 0 ms, 10 ms and 100 ms after open, 20 times each. Same assertions. This is the "operator closes at once" case.
- `release_on_open_over`: Open file B while A plays with jobs running. A's children are gone and A's file is free before B's first frame.
- `release_after_failure`: Open `not_media.txt` and `truncated.mp4` (played to the error). Same assertions.
- `release_order`: Unit, fake player. The steps run in the order of SPEC 10.2 and the render context is freed before the core.
- `release_loop_window`: Long, macOS, needs a display. 20 cycles with the real window and the GL render context. Same assertions.

## Notes

- If any assertion needs a tolerance change, change SPEC 10.3 in the same commit and say why.
- Windows evidence is the no-window loop only.
