# 065 Make the speed readout a control

## Goal

The operator sets the playback speed from the speed readout in the transport band.

## Design

- The readout becomes a button (DESIGN.md button states).
- Press and drag left or right: the speed changes in steps of 0.25x for each 12 px of travel. Range 0.25x to 4x forward. A drag that starts while playing backward keeps the sign. The drag starts only after 4 px of travel, so a press with a little movement is still a click.
- Click (press and release under 4 px): after the double-click time passes with no second press, a menu opens with 0.25x, 0.5x, 1x, 1.5x, 2x, 4x. Pick one to set it.
- Double click: speed goes to 1x and the menu does not open. egui reports a click before a double click, so the menu opening must wait for the double-click window.
- The new speed applies with `speed` on the core (audio pitch corrected by mpv). J, K, L shuttle keeps its own steps and the readout follows.

## Owns

- `crates/ui/src/panels/transport.rs`
- `crates/ui/src/action.rs` (`Action::SetSpeed(f32)`), `crates/ui/src/shell.rs` (`ViewState` speed menu and drag state)
- `crates/app/src/transport.rs`, `crates/app/src/app.rs` (the action only)
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`, `docs/SPEC.md` 4.3 and 7.7
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`

## Depends on

Nothing.

## Parallel with

All tickets. Rebase on `shell.rs` and `app.rs` conflicts.

## Acceptance tests

- `speed_drag_right_raises_speed_in_steps`
- `speed_drag_clamps_to_range`
- `speed_small_press_is_a_click`
- `speed_click_opens_menu_after_double_click_time`
- `speed_menu_pick_sets_speed`
- `speed_double_click_resets_to_1x_without_menu`
- `set_speed_action_sets_core_speed` (app, fake core)
- `shuttle_keys_update_speed_readout`
