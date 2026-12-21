# 162 Backward play from a decoded GOP

## Goal

Backward play on a long-GOP file shows a smooth picture by decoding each GOP once and showing its frames in reverse, instead of one exact seek per step.

## What is wrong now

Ticket 155 made backward play chase faster (bigger back cache, keyframe chase above 2x, seek replacement), but each step is still a seek. On a 250-frame GOP the decoder works through most of the GOP for every frame it shows. The full fix in 155's brief was not built: mpv's render API gives only the frame on screen, so keeping a GOP needs a texture cache in `crates/app/src/video.rs`.

## Design

- Measure first on a real Mac: the 155 bench rows (`backward_play_rate_all_intra`, `backward_play_rate_long_gop`) on the merged build, so this ticket starts from numbers.
- While backward play runs, play the GOP forward at full speed into a ring of GPU textures, one per frame, then show them in reverse at the play rate. Seek to the previous keyframe and repeat.
- Cap the ring by memory (the same budget as `options::reversal_buffer_bytes`); a GOP that doesn't fit falls back to 155's chase.
- Also try mpv's own `play-direction=backward` (kept for the bench by 155). If it meets the budget on the reference Mac, prefer it and drop the ring.
- Stop, pause and Space land on the exact frame, as 155 does now.
- The audio stays muted during backward play, as now.

## Owns

- `crates/app/src/video.rs`
- `crates/app/src/transport.rs`
- `crates/player/src/transport.rs`
- `crates/player/src/options.rs`
- `docs/SPEC.md`

## Depends on

161 (the GOP length sizes the ring).

## Parallel with

163.

## Acceptance tests

- `gop_ring_shows_frames_in_reverse_order`
- `gop_ring_respects_memory_budget`
- `oversized_gop_falls_back_to_chase`
- `stop_after_ring_play_lands_exact`
- `backward_play_rate_long_gop` (long): meets the SPEC.md backward budget on the reference Mac.
