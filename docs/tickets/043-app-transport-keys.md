# 043 App: transport and keys

## Goal

Connect the transport actions and the keyboard map of SPEC 4.3 and 7 to the player, and feed the playhead, timecode and frame number to the view model.

## Owns

- `crates/app/src/keys.rs`, `crates/app/src/transport.rs`
- Edits `crates/app/src/session.rs`

## Depends on

009, 021, 033, 042

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `keymap_complete`: Unit. Every key of SPEC 4.3, 7.3 and 7.5 maps to one action, and no key maps to two.
- `keys_ignored_in_text_field`: Space and J/K/L do not act while the FIND field has focus.
- `timecode_in_view_model`: Unit, fake player. Start timecode 10:00:00;00 at 29.97 and playhead 60 s give 10:01:00;02 and the approximate flag.
- `frame_number_exact_after_scan`: Unit. With a packet scan result, the frame number comes from the scan and the flag is off.
- `app_play_and_stop`: Long, macOS, needs a display. Scripted Space, wait, Space leaves the playhead above 0 and stopped.
