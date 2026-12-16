# 129 Add a master volume fader and reset the monitor patching

## Goal

The operator sets the listening level without touching the system volume, and RESET puts the monitoring back to where it started.

## Design

- A master volume fader in the meters mode row, between the SOLO, MUTE and MONITOR control and RESET. Range: off to 0 dB (no gain above 0 dB, so monitoring never clips a file that does not clip). It sets mpv's `volume` property after the meter tap, so the meters and loudness numbers do not move with the fader. Show the value in dB in the data font (`-12 dB`, `OFF`). A double click goes back to 0 dB.
- The fader is for listening only. It starts at 0 dB at every launch and is not saved, so a quiet fader from yesterday never hides a fault.
- RESET also resets the monitor patching: every channel's SOLO, MUTE and route tag go back to the state at open (SOLO selected as the mode, no channel soloed or muted, routes at their defaults). It does not move the volume fader. Update SPEC 7.6 (the RESET paragraph).
- Live input uses the same fader.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/meters.rs` (the mode row)
- `crates/ui/src/action.rs` (append one action), `crates/ui/src/model.rs` (only the audio fields)
- `crates/app/src/session.rs` (`reset_meters` and the volume), `crates/app/src/audio.rs`, `crates/app/src/mpv_player.rs` (the volume property)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` 7.6

## Depends on

Nothing.

## Parallel with

124, 125, 126, 128.

## Acceptance tests

- `volume_fader_sets_the_player_volume`
- `volume_fader_does_not_move_the_meters`
- `volume_fader_stops_at_zero_db`
- `volume_fader_double_click_goes_back_to_zero_db`
- `volume_starts_at_zero_db_and_is_not_saved`
- `reset_clears_solo_mute_and_routes`
- `reset_keeps_the_volume`
