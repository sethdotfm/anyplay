# 156 Make entering and leaving fullscreen smooth

## Goal

F, F11 and the FULLSCREEN button change the view with no stall and no dropped picture frames, on macOS and Windows.

## Cause

A code read (not measured) found no mpv core or render context restart on fullscreen. The cost is in the paint path while the window size changes on every frame of the OS transition:

1. `ensure_fbo` (`crates/app/src/video.rs`) frees and makes a new texture and FBO each time the size changes. During the transition that is a full-screen texture (33 MB at 4K) every frame. The scope FBO does the same.
2. `render_gl` (`crates/player/src/render.rs`) does not set `MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME = 0` or call `report_swap`, so each render may wait for mpv's frame deadline on the UI thread.
3. A shown scope does a blocking `glReadPixels` every 50 ms, which stalls the GPU in the middle of the transition. 157 fixes the read itself.
4. `fullscreen_commands` (`app.rs`) changes the minimum size before and after the mode switch, which may add a resize step. On macOS the Spaces animation runs on the main thread.

## Design

Measure first: the longest frame and the count of frames over 33 ms from the key press to the end of the transition, with a UHD file playing, on both systems. Use the `--trace` frame log.

- Keep the FBO while the size changes: allocate in 256 px steps and only grow, set viewport and scissor to the real size. Free the extra size 1 s after the size stops changing.
- Pass `BLOCK_FOR_TARGET_TIME = 0` and call `report_swap` after the egui swap. Measure before and after.
- Skip the scope read while the size is changing.
- Send one viewport command for the min size and the mode, if winit allows it.
- Keep the motion that ticket 133 set (fades and slides with the menu tokens).

Source: operator feedback of 2026-12-17 ("opening and closing fullscreen is brutal"). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/video.rs` (`ensure_fbo`, the paint viewport)
- `crates/player/src/render.rs`, `crates/player/src/sys.rs`
- `crates/app/src/app.rs` (`fullscreen_commands`)

## Depends on

Nothing. Merge with 157, which also edits `video.rs`: do one after the other.

## Parallel with

155, 158.

## Acceptance tests

- `fbo_does_not_reallocate_while_shrinking`
- `fbo_grows_in_steps`
- `render_does_not_block_for_target_time`
- `scope_read_skips_while_resizing`
- `fullscreen_toggle_frame_times` (bench: no frame over 50 ms with UHD playing, record both systems)
