# 165 Replace the mode row with a channel strip

## Goal

The operator solos, mutes and routes a channel with its own button, as on a mixing console, without first picking a mode. The meters lose the SOLO, MUTE and MONITOR mode control.

## Design

- Under the bars, three rows of small buttons, one button per channel in each row: SOLO, MUTE and MONITOR. The row names sit at the left in the scale column.
- Each button is a 16 px square, or as wide as a narrower bar, centered under its bar. The SOLO button carries the channel number. Above 16 channels only odd channels show a number. MUTE has no text. MONITOR shows the route (L, R or M, blank for no route) and a press moves it one step.
- The band at the top keeps the volume fader and RESET. RESET no longer resets a mode.
- A press on a bar only clears clip lights: its own when it shows one, every one with Shift. A press on a plain bar does nothing.
- Alt+1 to Alt+0 toggle solo on channels 1 to 10.
- Tokens: `meter-scale-width` 36 to 64 px for the row names, new `meter-strip-row` (16 px) and `meter-strip-gap` (2 px), `meter-mode-band` renamed `meter-control-band`, `meter-number-line` removed. `meter-control-band` drops from 56 to 50 px. The meter section needs 210 px under the band, so the tab area keeps its 180 px at 1280 x 720 and nine rows at 1440 x 900.

Source: operator request of 2026-12-21. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/meters.rs`, `crates/ui/src/model.rs` (the `Mode` enum goes), `crates/ui/src/shell.rs`, `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`
- `DESIGN.md` (meter tokens, meter channel and channel strip), `docs/SPEC.md` (6.3, 7.5), `docs/GLOSSARY.md`, `README.md`
- Tests: `crates/ui/tests/meters.rs`, `crates/ui/tests/audio_touchup.rs`, the route test in `crates/app/src/app.rs`

## Acceptance tests

- `control_band_has_volume_and_reset_only`
- `channel_numbers_show_odd_channels_above_16`
- `strip_rows_sit_under_the_bars_with_captions_at_the_side`
- `strip_cells_solo_mute_and_route`
- `latched_strip_cells_take_the_latch_fill`
- `a_press_on_an_unclipped_bar_does_nothing`
- `alt_number_keys_solo_channels`
- `only_a_clipped_bar_washes_under_the_pointer`
- `paused_press_shows_the_new_route_on_the_next_frame`
- `route_marker_shows_route_from_model`
- `monitor_marks_follow_pair`
- `meter_height_respects_both_minimums`
