# 040 UI: live input bar

## Goal

Draw the LIVE tag and the VIDEO IN, MODE and AUDIO IN selectors in the timeline band (SPEC 7.11).

## Owns

- `crates/ui/src/panels/live_bar.rs`
- `crates/ui/tests/live_bar.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `live_bar_replaces_timeline`: The live model shows the bar and no timeline.
- `live_bar_selectors_list_devices`: VIDEO IN lists the cameras of the model. AUDIO IN lists the audio inputs and "NO AUDIO".
- `live_bar_select_returns_action`: A new choice in any selector returns `Action::OpenCameraWith { camera, mode, audio }` with the other two unchanged.
- `live_bar_open_selector_requests_list`: Opening a selector returns `Action::RefreshDevices`.
- `live_bar_no_camera`: An empty camera list shows "NO CAMERA FOUND".
- `live_bar_rows_are_large`: Selector rows have the default button height.
