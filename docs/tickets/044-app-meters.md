# 044 App: meters wiring

## Goal

Connect the tap and the meter model to the view model, and the mode row actions to the player.

## Owns

- `crates/app/src/audio.rs`
- Edits `crates/app/src/session.rs`

## Depends on

016, 022, 034, 043

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `solo_mute_monitor_state`: Unit, fake player. Toggle solo, mute and monitor actions give the right pan request, and solo replaces the pair until the set is empty.
- `meters_update_only_when_playing`: Unit. When stopped, the model does not advance and no repaint is requested.
- `faults_from_meter_model`: Unit. A clip and a no-signal state in the meter model appear in the view model's fault list with times.
- `reset_clears_audio_faults`: Unit. `ResetMeters` clears clip faults and keeps color faults.
- `app_meters_show_levels`: Long, macOS. With `ao=null`, playing `mono16_one_silent.mxf` for 3 s gives a view model with 16 channels, channel 7 in no-signal, and the others within 0.2 dB of the manifest.
