# 152 Let the operator move and resize the scope overlay in the window

## Goal

The scope overlay over the picture in the normal (not fullscreen) view moves and resizes like it does in fullscreen, so it never has to cover the part of the picture the operator is checking.

## What the operator sees

Today the windowed overlay is fixed at the bottom left of the picture at 320 x 200 px (`scope_overlay::overlay_rect`), and its area is not interactable. Only the fullscreen overlay has the strip, drag, snap and resize grip (SPEC section 6, fullscreen; ticket 140).

## Design

- Use the same floating frame as the fullscreen overlay: the strip with grip dots, the drag, the corner snap with the glide, the resize grip, and HIDE. Do not write a second copy; move the frame code out of the fullscreen path to a shared widget if it is not one already.
- The overlay stays inside the picture area. When the window or the drawer resizes, it keeps its corner and clamps its size.
- The windowed and the fullscreen overlay keep separate positions and sizes, because the picture areas differ a lot. Neither is saved, like the other scope choices.
- It starts at the bottom left, as now.
- Update SPEC 7.16.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/scope_overlay.rs`
- `crates/ui/src/shell.rs` (only to share the floating frame)
- `crates/ui/src/model.rs` / view state (windowed overlay rect)
- `docs/SPEC.md` 7.16

## Depends on

151 (same files).

## Parallel with

153, 154.

## Acceptance tests

- `windowed_scope_overlay_drags`
- `windowed_scope_overlay_snaps_to_a_corner`
- `windowed_scope_overlay_resizes_to_its_minimum`
- `windowed_scope_overlay_stays_in_the_picture_on_resize`
- `windowed_and_fullscreen_overlays_keep_their_own_rects`
