# 155 Make backward play keep up

## Goal

REVERSE (J) shows an even run of frames at the chosen speed, not a few stuttering frames a second.

## Cause

SPEC says backward play is a chain of exact seeks, because mpv's `play-direction=backward` fails on a 250-frame GOP. The chain is slow for these reasons, from a code read (not measured):

1. Every chase seek is exact (`crates/player/src/transport.rs`, `tick` sets `next_exact = true`). An exact seek decodes from the previous keyframe to the target, so each step decodes most of a GOP.
2. One seek is in flight at a time. `SeekCoalescer::poll` holds the next seek until `PlaybackRestart` (up to `MAX_WAIT` 3 s), and the backward chase does not preempt. A 300 ms seek caps the picture at about 3 frames a second.
3. The back cache is 16 MB (`DEMUXER_MAX_BACK_BYTES`, `options.rs`). A seek back may read the GOP from disk again.
4. Decode is software by default (ADR 0002).

Ticket 127 named these options and did not finish the chase.

## Design

Measure first: frames shown per second of backward play at 1x, for an all-intra file (ProRes), a 30-frame GOP and a 250-frame GOP H.264, at HD and UHD. Record them in the commit.

Then, in this order, keeping each change only if it helps:

- Decode each GOP once. Seek to the keyframe before the target, decode forward to the target, and keep the decoded frames of that GOP (up to a memory cap, for example 1 GB, sized from the frame size) so the next steps back show from memory. This is what NLEs do. If mpv cannot give the frames, use mpv's own `play-direction=backward` with `video-reversal-buffer` raised to hold one GOP, and measure it again on the 250-frame case before ruling it out.
- Raise `demuxer-max-back-bytes` while playing backward, so a seek back reads from the cache.
- Let a new chase target replace a seek that is still running when the target has moved past it by more than a GOP.
- For speeds above 2x backward, seek to keyframes only and show what lands (as a shuttle does), then one exact seek on stop or pause.
- Update the SPEC paragraph on backward play.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/player/src/transport.rs`, `crates/player/src/options.rs`
- `crates/app/src/transport.rs`
- `crates/player/tests/` and `xtask` bench (backward play rate)
- `docs/SPEC.md` (backward play)

## Depends on

Nothing.

## Parallel with

156, 158. 157 touches `video.rs` only.

## Acceptance tests

- `backward_play_rate_all_intra` (bench: at least the file rate at 1x, UHD)
- `backward_play_rate_long_gop` (bench: at least 24 fps at 1x on a 250-frame GOP HD file; record UHD)
- `backward_play_frame_interval_is_even` (long)
- `backward_fast_shuttle_lands_exact_on_stop`
- `backward_cache_stays_under_cap`
