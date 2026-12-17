# 101 Click the picture to pause, scroll to zoom

## Goal

A click on the picture pauses or plays, and the scroll wheel zooms around the pointer with a minimap that shows the framing.

## Design

- Single click on the picture toggles pause. A drag does not (use an 8 px threshold). Double click resets zoom to fit, and so does the key `0`.
- Scroll zooms around the pointer, from fit (1x) up to 16x, in steps of about 10% per wheel notch. While zoomed, a drag pans.
- While zoomed, a minimap sits in the lower right corner of the picture: a small copy outline with a rectangle for the visible part. A press or drag on the minimap moves the frame.
- The zoom applies in the render callback (`crates/app/src/app.rs`, the `PaintCallback`) and in the alpha views. Zoom resets when a new file opens.
- This ticket needs a click rule in `shell.rs`; it must not trigger on the picture overlays of tickets 102 and 103.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/app.rs` (picture rect and callback)
- `crates/ui/src/shell.rs` (picture input)
- `crates/ui/src/panels/picture.rs` (new, minimap)
- `crates/player/src/` (render zoom and pan)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md` 7.1

## Depends on

Nothing.

## Parallel with

102, 103, 104 touch the picture; do them in order.

## Acceptance tests

- `picture_click_toggles_pause`
- `picture_drag_does_not_toggle_pause`
- `scroll_zooms_around_the_pointer`
- `zoom_is_limited_to_1x_and_16x`
- `zoomed_drag_pans_inside_the_picture`
- `minimap_shows_only_when_zoomed`
- `minimap_rectangle_matches_the_framing`
- `minimap_drag_moves_the_frame`
- `double_click_and_zero_key_reset_zoom`
- `zoom_resets_when_a_file_opens`
