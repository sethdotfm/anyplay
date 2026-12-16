# 108 Fix the live modes and the live audio

## Goal

The camera mode list holds only modes that open, a failed mode names the camera and not a file, and video failing does not stop audio. The live audio reads real levels.

## Design

- Modes: list only modes that the device and the decoder open, deduplicated, largest first, then by rate, grouped by aspect ratio.
- Wording: a failed live mode must not say `CANNOT PLAY THIS FILE` or `UNRECOGNIZED FILE FORMAT`. Use live wording that names the mode.
- A failing video input must not stop the audio input.
- Level bug seen on a camera screenshot: a mono microphone reads TRUE PEAK +21.2 dBTP and CLIP +21.2 dBFS with momentary -48 LUFS and integrated -2.5 LUFS. Those cannot all be true. Find the cause (a scaling or sample-format error on the live tap, probably in `crates/capture` or `crates/meters/src/graph.rs`), and add a test with a generated mono sine at a known level through the live path.
- The loudness caption for a mono mic reads `CH 1 MONO` (ticket 094 fixes the caption function; do not duplicate it).

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/capture/src/`
- `crates/player/src/` (live open)
- `crates/app/src/session.rs` (live state)
- `crates/meters/src/graph.rs` (live format)
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 7.11

## Depends on

094 for the caption.

## Parallel with

109, 110.

## Acceptance tests

- `mode_list_holds_only_modes_that_open`
- `mode_list_is_deduplicated_and_sorted`
- `mode_list_groups_by_aspect`
- `failed_mode_uses_live_wording`
- `failed_video_leaves_audio_running`
- `live_mono_sine_reads_its_true_level` (long)
- `live_true_peak_is_never_above_the_clip_level` (long)
- `live_loudness_matches_a_reference_tone` (long)
