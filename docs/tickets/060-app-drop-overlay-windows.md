# 060 Keep the drop overlay working on Windows

## Goal

On Windows the drop overlay appears every time a file is dragged over the window, and shows the zone under the pointer.

## Problem

An operator reports that on Windows the drag-and-drop overlay sometimes stops working. Leads, in order of likelihood:

1. `drop::native_pointer` gives `None` when `inner_rect` is `None` or the conversion fails, so the zones never light up.
2. `pointer::in_window` scales native pixels by `1 / pixels_per_point` with the origin at the primary display. A window on a monitor left of or above the primary has negative coordinates, and a window on a monitor with a different DPI from the primary has a different scale.
3. winit does not send `HoveredFileCancelled` after some drags, so egui's `hovered_files` stays set, or the overlay state in `ViewState::drop_pointer` stays stale.

## Owns

- `crates/app/src/pointer.rs`
- `crates/app/src/drop.rs`
- `crates/app/tests/drop.rs` (new or existing)
- `crates/ui/src/panels/drop_overlay.rs` (only if the stale state is in the UI)

## Depends on

Nothing.

## Parallel with

All tickets.

## Acceptance tests

- `in_window_on_monitor_left_of_primary`: a cursor at negative x maps to the right point in the window.
- `in_window_on_mixed_dpi`: a window at 150 % on a second display beside a 100 % primary maps the cursor right.
- `drop_hover_ends_after_cancel`: after files hover and then leave with no drop, the next frame has no overlay.
- `drop_hover_without_pointer_still_shows_overlay`: with no native pointer the overlay shows and the drop opens the file in this window.
- A regression test named after the cause, once found.

## Notes

- Use the diagnosing-bugs loop. Most of this can be tested on any OS with pure functions; keep the Win32 calls thin.
- Ask the operator what happened just before it stopped (a second monitor, a cancelled drag, a drag from a zip) and record it.
