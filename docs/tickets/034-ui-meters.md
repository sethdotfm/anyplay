# 034 UI: meters, mode row and loudness cells

## Goal

Draw the meter channels, the mode row and the loudness cells (SPEC 6, 7.5, 7.6).

## Owns

- `crates/ui/src/panels/meters.rs`, `crates/ui/src/panels/loudness.rs`
- `crates/ui/tests/meters.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `meters_16_and_32_fit`: 16 and 32 channels fit the right column with no scroll, and each bar is a click target over its full height.
- `mode_row_default_solo`: SOLO is selected at start. Selecting MUTE deselects SOLO.
- `meter_press_in_solo_mode`: A press on channel 5 returns `Action::ToggleSolo(5)`.
- `meter_press_in_mute_mode`: A press on channel 5 returns `Action::ToggleMute(5)`.
- `meter_press_in_monitor_mode`: Two presses, on 3 then 4, return `Action::SetMonitorPair(3, 4)`.
- `reset_returns_action`: RESET returns `Action::ResetMeters` and does not change the mode.
- `number_keys_act_on_channels`: Key 5 does the mode action on channel 5.
- `meter_states_draw`: Soloed, muted, no-signal and clipped channels draw as DESIGN.md says. The normal channel uses grey tokens only.
- `meter_grey_when_healthy`: A channel peaking at -3 dBFS with true peak below the limit draws no amber or red.
- `meter_amber_above_true_peak_limit`: The bar part above the true-peak limit (default -1 dBTP) uses the caution token.
- `track_brackets`: 16 mono tracks give one bracket "TRACKS 1-16 · MONO". A 5.1 track gives one bracket over 6 channels with its layout name.
- `loudness_cells_units`: The four cells show LUFS and dBTP units and the source caption.
- `loudness_true_peak_warning`: True peak above 0.0 uses the warning token. At or below it does not.
- `meters_no_audio`: The no-audio model shows "NO AUDIO IN FILE" and no bars.
