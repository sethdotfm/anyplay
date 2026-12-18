# 157 Render the picture only when mpv has a new frame, and read scopes without a stall

## Goal

The UI thread does not redraw the video or stall the GPU when nothing in the picture changed. Hover, meters and the timeline stay cheap with a 4K file paused or playing.

## Cause

From a code read (not measured):

- `crates/app/src/video.rs` calls `rc.update()` and drops the result, then calls `render_gl` on every egui paint. Paints come from pointer hover, the 16 ms meter wake, the spinner and timeline timers. So a full mpv render of a paused 4K frame runs on each of them.
- `read_scope` reads back the frame with a blocking `glReadPixels` (480 x 270) every 50 ms while a scope shows, allocates a new buffer for each read, and `app.rs` bins it on the UI thread. It reads on a timer, not when a new frame comes.

## Design

- Render only when `update()` has `MPV_RENDER_UPDATE_FRAME`, or the FBO is new or resized, or a pan, zoom or LUT change needs a redraw. Otherwise blit the FBO from the last render. Check that mpv raises the flag for each case that changes the picture (pan, zoom, LUT, pause, step, seek).
- Read the scope frame only after a render that drew a new frame, and at most every 50 ms.
- Read through two pixel buffer objects (PBO) in turn: start the read of this frame, map the one from the last frame. Reuse the buffers.
- Bin on a worker thread. The UI takes the latest result.
- `--trace` counts renders and scope reads per second. Use it to prove the change.

Source: efficiency review of 2026-12-17 after operator feedback. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/video.rs` (render gate, scope read)
- `crates/app/src/app.rs` (scope binning hand-off)
- `crates/player/src/render.rs` (update flags)

## Depends on

156 or before it; they share `video.rs`. Do them one after the other.

## Parallel with

155, 158.

## Acceptance tests

- `paused_frame_renders_once` (hover for 1 s while paused: one render)
- `new_frame_renders` 
- `zoom_and_lut_change_render`
- `scope_reads_only_new_frames`
- `scope_read_uses_reused_buffers`
- `scope_binning_off_the_ui_thread`
