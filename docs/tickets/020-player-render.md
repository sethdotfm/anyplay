# 020 Player: OpenGL render context

## Goal

Create and free mpv's OpenGL render context, expose `render(fbo, width, height)` and the update callback, in the form that the spike proved.

## Owns

- `crates/player/src/render.rs`
- `crates/player/examples/render_window.rs` (a minimal eframe window that shows a file, for manual checks)

## Depends on

001, 019

## Parallel with

021, 022, 023, UI tickets.

## Acceptance tests

- `render_context_free_before_destroy`: Unit. The type system or a debug assertion prevents core destroy while a render context lives.
- `render_example_shows_frame`: Long, macOS, needs a display. The example opens `h264_709.mp4`, reads back the pixel block of frame 0, and exits 0. CI runs it on macOS if a GL context is available and reports skip if not.
- `render_update_callback_wakes`: The update callback calls the waker that the caller gave, from mpv's thread, with no lock held.

## Notes

- Windows cannot run the example in CI. Say so in the commit message.
