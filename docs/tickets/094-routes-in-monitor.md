# 094 Route any channel to L, R, M or X in MONITOR

## Goal

In MONITOR mode a press on any channel cycles its route L, R, M, X, and the meter graphic and the audio agree at once, even when paused.

## Design

- The merged 066 model is in place (`Route`, `Monitor::routes`, the pan filter, the marker under each meter). This ticket finishes the operator's wish: several channels can share L or R, M sums to both sides, X is off.
- Fix the stale graphic: `keep_awake` requests no repaint while paused with settled meters, and actions apply after the frame draws. `wake_after_actions` already requests a repaint; add a test that drives a full frame loop with a press while paused and checks the next frame.
- Loudness caption: a mono source duplicated onto both sides shows `CH 1 MONO`, never `CH 1+1` (sidebar and loudness card). Check `source_caption` and the sidebar text in `crates/app/src/audio.rs`.
- Keys: in MONITOR mode the number keys cycle the route as well.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/meters/src/graph.rs`
- `crates/ui/src/panels/meters.rs`
- `crates/app/src/audio.rs`
- `crates/app/src/app.rs` (repaint after actions)
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 6.3

## Depends on

Nothing (066 is merged into the base).

## Parallel with

095, 096 touch `meters.rs`; do them in order.

## Acceptance tests

- `monitor_press_cycles_l_r_m_x_for_any_channel`
- `several_channels_share_one_side`
- `mono_sums_to_both_sides`
- `paused_press_shows_the_new_route_on_the_next_frame`
- `mono_source_caption_never_reads_ch_1_plus_1`
- `sidebar_names_a_mono_source_once`
- `monitor_number_keys_cycle_routes`
