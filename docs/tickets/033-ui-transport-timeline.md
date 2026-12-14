# 033 UI: timeline and transport band

## Goal

Draw the timeline with fault marks, the timecode readout, the transport buttons and the speed readout (SPEC 4.3, 4.4, 7.7).

## Owns

- `crates/ui/src/panels/timeline.rs`, `crates/ui/src/panels/transport.rs`
- `crates/ui/tests/transport.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `transport_buttons_return_actions`: Each of the seven buttons returns its action.
- `transport_active_button_is_selected`: When playing, PLAY has the selected style and STOP does not.
- `timeline_press_returns_seek`: A press at 25% of the track returns a seek to 25% of the duration.
- `timeline_drag_returns_scrub`: A drag returns scrub actions and ends with a final seek.
- `timeline_fault_marks`: Faults at known times draw marks at the right x positions with the caution or warning token.
- `readout_shows_df`: A drop-frame timecode shows a semicolon and "DF".
- `readout_approximate_mark`: An approximate frame number has "~". An exact one does not.
- `readout_units`: The frame rate has "fps" and the speed has the multiplication sign.
- `transport_disabled_in_live`: With the live model, the transport buttons are disabled and the readout shows time since open.
