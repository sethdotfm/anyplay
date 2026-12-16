# 135 Number keys jump through the file

## Goal

The operator jumps to a part of the file with one key, the way most players do.

## Design

- 1 to 9 go to 10% to 90% of the duration. 0 goes to the first frame (0%). The play state and speed stay as they are (the Return rule of 124).
- They seek to the nearest frame. On live input they do nothing.
- The channel keys move to Alt+1 to Alt+0 (Option on macOS) with the same meaning as today: solo or route channel n. The zoom reset that shared 0 moves to Shift+0; a double click on the minimap still does it too.
- The keys do nothing while a text field has the keyboard (the existing guard).
- Update the key table in `crates/app/src/keys.rs`, the shortcuts list labels, SPEC 4.3 and the key table in SPEC.

Source: operator feedback of 2026-12-16: "I'd prefer the num keys to jump to tens of percent of the video playback instead of audio routing changes." Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/keys.rs`, `crates/app/src/app.rs` (the binding arms only)
- `crates/ui/src/panels/picture.rs` (only the zoom reset key), `crates/ui/src/panels/meters.rs` (only if it reads the channel keys)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` (key table, 4.3)
- Tests: `crates/app/tests/windows_keys.rs`, `crates/app/tests/keys*.rs`, `crates/ui/tests/picture.rs` (zoom reset only)

## Depends on

124, 126 (merged). Parallel with 136. 137 edits labels, so merge first or rebase.

## Acceptance tests

- `number_key_jumps_to_its_tenth_of_the_file`
- `zero_key_jumps_to_the_first_frame`
- `number_jump_keeps_the_play_state`
- `alt_number_solos_the_channel`
- `shift_zero_resets_the_zoom`
- `number_keys_do_nothing_on_live_input`
- `number_keys_do_nothing_while_typing`
