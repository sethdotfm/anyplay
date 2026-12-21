# 161 Feed the GOP length to backward play

## Goal

Backward play knows the file's keyframe interval, so a stale seek is replaced when it should be and the reversal buffer is sized for the file.

## What is wrong now

Ticket 155 added `Transport::set_gop` in `crates/player/src/transport.rs`. Nothing in the app calls it, so `gop_s` is always `None`. Two 155 behaviours do nothing in the app because of that:

- A newer seek target does not replace a seek still in flight, since the rule needs the target to be more than one GOP away.
- `options::reversal_buffer_bytes` falls back to its default, not two GOPs of this file.

The packet scan already measures the interval: `VideoScan::keyframe_interval` in `crates/probe/src/scan.rs`, which `info.rs` shows in the VIDEO tab.

## Design

- When a packet scan finishes for the open file, call `set_gop` with its keyframe interval in seconds (the mean, or the largest gap if the scan gives one; pick the one that bounds a seek, and say which in SPEC.md).
- Call it again on each new file. The doc comment on `set_gop` says why: mpv's `FileLoaded` can come after the scan, and a new file keeps the old value.
- Before any scan, and for a file the scan can't measure (all-intra or one keyframe), pass `None`. An all-intra file passes one frame's duration, so the replace rule still works.
- The scan is a job the operator starts (AGENTS.md hard rule). Don't start one to get the GOP.

## Owns

- `crates/app/src/mpv_player.rs`
- `crates/app/src/session.rs`
- `docs/SPEC.md`

## Depends on

155 (merged with PR #156).

## Parallel with

162 if the files don't overlap; 163.

## Acceptance tests

- `scan_result_sets_transport_gop`: a finished scan with a 2 s keyframe interval sets `gop_s` to 2.0.
- `new_file_clears_gop_until_scanned`: opening a second file sets `gop_s` to `None` until its scan ends.
- `all_intra_scan_sets_one_frame_gop`
- `no_scan_leaves_gop_unknown`
- `stale_seek_is_replaced_when_gop_known` (player): with `gop_s` set, a target more than one GOP from the in-flight seek replaces it.
