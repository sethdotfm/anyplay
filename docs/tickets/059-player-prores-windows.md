# 059 Stop the ProRes crash on Windows

## Goal

Every ProRes flavour that macOS plays also plays on Windows, with no crash.

## Problem

An operator reports that some ProRes files crash AnyPlay on Windows. ProRes needs no QuickTime: FFmpeg's native `prores` decoder is in the pinned build on both platforms. macOS can also use `prores_videotoolbox`; Windows has no ProRes hwaccel, so it decodes in software. The crash is likely in a flavour the test set does not cover (4444 with alpha, 4444 XQ, 422 Proxy or LT, interlaced, odd frame sizes), in frame threading with `w32threads`, or in the `hwdec=auto-copy` probe falling back.

## Owns

- `xtask/src/gen_media.rs` (ProRes set)
- `crates/player/tests/prores.rs` (new)
- The fix, in the file where the cause is. If that file belongs to another open ticket, record it and coordinate by rebasing.

## Depends on

058 for operator crash data. The generated-set tests can start at once.

## Parallel with

All tickets.

## Acceptance tests

- `gen_media_makes_prores_set` (xtask unit test): Proxy, LT, 422, HQ, 4444, 4444 with alpha, 4444 XQ, an interlaced 422 HQ and a 1998x1080 422 HQ.
- Long `prores_set_plays` on macOS and Windows CI: each clip opens, plays 2 s, seeks to the middle and steps 10 frames with hardware decode on and with it off.
- A regression test named after the cause, once it is found.

## Notes

- Run the diagnosing-bugs loop. Windows CI is the only Windows evidence: add the long test first and read the failure, then ask the operator for a crash log from 058.
- If the cause is in FFmpeg or mpv, pin a patch under `deps/patches/` and explain it in the commit body.
