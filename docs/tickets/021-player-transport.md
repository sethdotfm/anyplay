# 021 Player: transport commands

## Goal

Play, stop, exact seek, frame step both ways, go to start and end, forward shuttle speeds, and backward shuttle by repeated seeks with no audio.

## Owns

- `crates/player/src/transport.rs`
- `crates/player/tests/transport.rs`

## Depends on

007, 019

## Parallel with

020, 022, 023.

## Acceptance tests

- `seek_is_frame_exact`: Long. Seek to the time of frame 100 of `h264_709.mp4`, render to an offscreen target or read `estimated-frame-number`, and get frame 100. Same for `prores422hq.mov`.
- `frame_step_forward_and_back`: Long. From frame 100, one step forward gives 101 and two steps back give 99.
- `go_to_end_shows_last_frame`: Long. The playhead stops on the last frame and does not close the file.
- `shuttle_forward_speeds`: L presses give 1, 2, 4, 8 and stay at 8. Audio is on at 1 and 2 and off above.
- `shuttle_backward_moves_back`: Long. After 1 s of backward shuttle at 1x from 5 s, the playhead is between 3.7 and 4.3 s, and audio is off.
- `stop_cancels_shuttle`: STOP from any shuttle state gives speed 1 and stopped.
- `scrub_coalesces_seeks`: 100 seek requests in 100 ms give at most a few mpv seeks and end on the last requested time.

## Notes

- The shuttle state machine is pure and tested without mpv. The mpv calls are a thin layer.
