# 170 Replace the LOG TO 709 slots with the operator's LUTs

## Goal

An operator puts their four most used LUTs in the LOG TO 709 row and gets each one with one press, in every window and after a restart. A window that is already open gets the change when its SETTINGS opens.

## Design

- REPLACE shows after CLEAR in the LUT row while a `.cube` file is in use or a slot holds one. Otherwise it is hidden, and LOAD and CLEAR never move.
- REPLACE lists the four slots by full name, so the operator sees what the press replaces. A press puts the file in the slot, latches the segment and saves at once. There is no confirm step: the `.cube` files are not touched, and RESET ALL brings the built-ins back. RESET ALL works with no file in use, for a slot whose file is gone.
- A segment is 80 px, so it shows the start of the file name without `.cube`, or the part that differs when two names start the same. The hover text and the accessible name are the full name.
- `lut_slots` in `settings.json` has four entries, each `null` or a file. A file directly in the `LUTs` folder is saved by name (ADR 0015), any other by full path.
- Each window saves the whole settings file from its own copy, so a save takes the slots from the file unless it is REPLACE or RESET ALL.
- The SETTINGS button now reads the `LUTs` folder and the slots, as Cmd+, does. Before, LOAD listed no files after a press on the button.
- The LUT in use stays unsaved (ADR 0012).

Source: operator request of 2026-12-22.

## Owns

- `crates/app/src/lut.rs`, `crates/app/src/settings.rs`, `crates/app/src/app.rs` (LUT actions)
- `crates/ui/src/panels/settings_panel.rs`, `crates/ui/src/widgets/segment.rs`, `crates/ui/src/widgets/mod.rs` (`Elide::End`), `crates/ui/src/action.rs`, `crates/ui/src/model.rs`, `crates/ui/src/shell.rs`, `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `docs/SPEC.md`, `docs/adr/0012-*.md`, `README.md`
- Tests: `crates/ui/tests/settings_panel.rs`, `crates/app/tests/settings.rs`, unit tests in `crates/app/src/lut.rs`

## Acceptance tests

- `replace_shows_for_a_loaded_file`
- `replace_puts_the_loaded_file_in_the_chosen_slot`
- `replace_offers_reset_all_once_a_slot_holds_a_file`
- `a_replaced_slot_shows_its_file_and_keeps_its_width`
- `a_loaded_file_replaces_a_slot`
- `reset_brings_the_built_ins_back_and_keeps_the_picture`
- `a_slot_with_a_missing_file_keeps_the_old_lut_and_shows_a_fault`
- `lut_slots_are_saved_and_follow_the_folder`
- `damaged_lut_slots_give_the_built_ins`
- `another_window_does_not_undo_the_lut_slots`
- `slots_from_another_window_keep_the_picture`
- `reset_all_works_when_the_file_of_a_slot_is_gone`
- `slots_with_similar_names_show_where_they_differ`
