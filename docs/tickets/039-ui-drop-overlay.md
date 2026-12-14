# 039 UI: drop overlay

## Goal

Draw the drop overlay and return which zone took the drop (SPEC 7.10).

## Owns

- `crates/ui/src/panels/drop_overlay.rs`
- `crates/ui/tests/drop_overlay.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `overlay_hidden_without_hover`: No hovered file gives no overlay.
- `overlay_one_zone_when_empty`: The empty model with a hovered file shows one zone, "PLAY IN THIS WINDOW".
- `overlay_two_zones_with_session`: The normal-file model shows two equal zones with their labels and help lines.
- `overlay_hover_selects_zone`: The zone under the pointer position that the model gives has the selection style.
- `drop_left_returns_open_here`: A drop with the pointer in the left zone returns `Action::OpenFile(path)`.
- `drop_right_returns_new_window`: A drop in the right zone returns `Action::OpenInNewWindow(path)`.
- `drop_many_files`: A drop of three files returns the action for the first and `Action::Fault(OneFileOnly)`.
- `overlay_is_opaque`: The overlay uses the opaque dim of DESIGN.md, with no blur.

## Notes

- The pointer position during a drag comes in through the view model, because winit does not report it (ADR 0003). Ticket 046 supplies it.
