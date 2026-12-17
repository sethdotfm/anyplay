# 066 Route each channel with an L, R, M or X tag

## Goal

Each channel has a route tag under its meter. A press cycles L, R, M, X. The tag always shows the route that the audio uses.

## Problem

The current two-press MONITOR mode sets a pair. Audio follows the new pair, but the L and R marks under the meters do not update. Reproduce this first with a failing test: set the pair, build the view, and check `Channel::monitor` and the drawn marks.

## Design

- Tag values: L (left output), R (right output), M (both outputs at equal gain, "monoize"), X (off). The cycle order is L, R, M, X, L.
- Default: channel 1 L, channel 2 R, others X. A mono file: channel 1 M.
- Several channels can share a side. Each side sums its channels with `equal_gain` so the sum cannot clip.
- Solo and mute keep working on top of the routes. MONITOR mode leaves the mode row; the tag replaces it.
- The tag is cyan for L, R and M and grey for X (dark cockpit: selection is cyan).
- The loudness source caption follows the routes: "CH 1+2" for a pair, "CH 3 MONO" for one M channel, otherwise "MONITOR MIX".

## Owns

- `crates/meters/src/graph.rs` (`Monitor` holds a route for each channel; the pan string)
- `crates/app/src/audio.rs`, `crates/app/src/session.rs` (route actions only)
- `crates/ui/src/panels/meters.rs`, `crates/ui/src/model.rs` (`Side` gets `Mono`; `Channel::route`), `crates/ui/src/action.rs` (`Action::CycleRoute(usize)`, remove `SetMonitorPair`), `crates/ui/src/shell.rs` (remove `monitor_first`)
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`, `docs/SPEC.md` 6.3 and 7.5
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`

## Depends on

Nothing.

## Parallel with

Rebase after 062 if it lands first (both edit `meters.rs`).

## Acceptance tests

- `monitor_marks_follow_pair` (the regression test for the current bug, written first and red)
- `route_tag_cycles_l_r_m_x`
- `route_tag_press_sends_cycle_route`
- `route_tag_shows_route_from_model`
- `pan_string_for_routes` (meters): L, R, M and X channels give the right `pan` terms and gains, and a side with no channel is silent.
- `default_routes_stereo_and_mono`
- `loudness_caption_follows_routes`
- Long `route_changes_reach_audio_output`: after a cycle the tap shows the new mix.
