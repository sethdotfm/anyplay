# 042 App: window, picture and open

## Goal

The `anyplay` binary: an eframe window with the theme and fonts, the shell from `ui`, the mpv picture in the picture rectangle, and open by dialog and by command-line path. This is the first runnable app.

## Owns

- `crates/app/src/main.rs`, `crates/app/src/session.rs` (session state machine of SPEC 3), `crates/app/src/video.rs` (paint callback), `crates/app/src/cli.rs`
- `crates/app/tests/session.rs`

## Depends on

020, 028, 029, 031

## Parallel with

UI tickets and non-app tickets. App tickets 042 to 049 are serial.

## Acceptance tests

- `session_state_machine`: Unit. Empty to Opening to Ready on first frame. Load failure gives Failed. Open on Ready runs the release steps first. Tested with a fake player.
- `cli_parses_path`: `anyplay <path>` gives an open request. No argument gives Empty. Unknown flags print usage and exit 2.
- `app_opens_file_and_shows_frame`: Long, macOS, needs a display. `anyplay h264_709.mp4 --exit-after-first-frame` exits 0 after the pixel block of frame 0 is on screen.
- `app_reactive_when_empty`: Long, macOS, needs a display. In the Empty state for 5 s the app paints fewer than 5 frames.
- `app_first_frame_time_logged`: With `ANYPLAY_TRACE=1` the app prints open-to-first-frame in ms. Ticket 050 reads it.

## Notes

- Use the render form that the spike proved (paint callback or FBO texture).
- The session owns the player through a trait so that `session.rs` tests need no libmpv.
