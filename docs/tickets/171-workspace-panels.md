# 171 Move, dock, float and hide the panels

## Goal

The operator arranges the window for the job: the meters under the picture, the scopes on the second monitor, no METADATA tab. The default layout does not change.

## Design

`docs/design/workspace-panels.md`. Source: issue #169.

- The layout is a pure model (`workspace.rs`). `dock.rs` draws it and runs the drags and the floating windows.
- SETTINGS, WORKSPACE has DOCK, FLOAT and HIDE for each unit that may leave the window, and RESTORE DEFAULTS.
- The layout is saved for each computer.

Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/workspace.rs`, `crates/ui/src/dock.rs`, `crates/ui/src/shell.rs`, `crates/ui/src/panels/tabs.rs`, `crates/ui/src/panels/settings_panel.rs`
- `crates/ui/src/panels/meters.rs` (the solo keys as a function), `crates/ui/src/panels/picture.rs` (where the minimap goes)
- `crates/app/src/workspace.rs`, `crates/app/src/app.rs`, `crates/app/src/settings.rs`
- `crates/ui/src/action.rs`, `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `docs/design/workspace-panels.md`, `docs/SPEC.md`, `docs/GLOSSARY.md`, `docs/adr/0007-one-process-per-window.md`
- Tests: `crates/ui/tests/workspace.rs`, `crates/ui/tests/dock.rs`, `crates/app/tests/workspace.rs`, `crates/app/tests/settings.rs`

## Acceptance tests

- `default_workspace_gives_the_old_regions`
- `units_move_between_groups_and_sides`
- `every_side_takes_a_unit_and_the_areas_stay_whole`
- `a_side_can_be_empty_and_the_picture_takes_its_room`
- `the_alarms_and_the_timeline_always_show`
- `a_unit_comes_back_where_it_was`
- `reveal_finds_a_unit_wherever_it_is`
- `normalize_repairs_any_layout`
- `any_order_of_moves_keeps_every_unit`
- `sizes_stop_at_the_minimum`
- `the_pointer_picks_a_target`
- `a_press_on_a_tab_moves_nothing`
- `a_tab_drag_reorders_the_strip`
- `a_grip_drag_groups_a_unit_with_the_tabs`
- `a_grip_drag_docks_on_each_side`
- `a_tab_docks_beside_the_picture_also_with_no_file`
- `escape_stops_a_drag`
- `a_drag_with_no_room_does_nothing`
- `a_drop_on_the_picture_floats_the_unit`
- `a_show_tab_finds_the_unit_wherever_it_is`
- `a_fact_press_finds_its_unit_wherever_it_is`
- `scopes_are_read_only_while_one_shows`
- `settings_hide_float_and_restore`
- `a_side_edge_resizes_and_resets`
- `fullscreen_hides_its_meters_while_they_float`
- `keys_of_a_floating_window_go_to_the_main_one`
- `a_text_field_in_a_floating_window_keeps_its_keys`
- `command_w_closes_only_the_floating_window`
- `workspace_round_trips_through_json`
- `damaged_workspace_loses_no_unit`
- `an_older_settings_file_opens_with_the_default_workspace`
- `each_computer_keeps_its_own_workspace`
- `a_window_on_no_monitor_docks_after_two_seconds`
