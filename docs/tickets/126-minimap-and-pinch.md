# 126 Move the minimap off the picture and zoom by pinch

## Goal

The operator sees the whole picture while zoomed, knows the zoom factor, and zooms with the trackpad.

## Design

- The minimap leaves the picture. It sits outside the video rect, in the lower part of the left column under the alarm list, and shows only while zoomed. If the left column cannot hold it at the minimum window, put it in the picture area's black surround, never over the picture. Record the choice in SPEC 7.1.
- The minimap shows the zoom factor as text (for example `4.0×`), in the data font, neutral color.
- On the minimap: the wheel zooms about the point under the pointer (mapped to picture coordinates), pinch zooms the same way, a press or drag moves the view (as now), and a double click goes back to fit.
- On the picture: pinch to zoom on macOS (egui `zoom_delta`), anchored at the pointer, with the same 1x to 16x limits as the wheel. Pinch must not also scroll.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/picture.rs` (input and minimap)
- `crates/ui/src/panels/alarm_sidebar.rs` (only the space the minimap needs)
- `crates/ui/src/shell.rs` (only the minimap placement)
- `docs/SPEC.md` 7.1 (zoom and minimap paragraphs)

## Depends on

Nothing.

## Parallel with

124, 125, 128.

## Acceptance tests

- `minimap_is_outside_the_video_rect`
- `minimap_shows_the_zoom_factor`
- `minimap_wheel_zooms_about_the_pointer`
- `minimap_pinch_zooms`
- `minimap_double_click_goes_back_to_fit`
- `pinch_zooms_the_picture_about_the_pointer`
- `pinch_respects_the_zoom_limits`
