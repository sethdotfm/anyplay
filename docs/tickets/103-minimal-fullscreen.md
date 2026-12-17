# 103 Add a minimal fullscreen mode

## Goal

The operator goes fullscreen with the picture only; the transport band shows on demand, and the meters float over the picture.

## Design

- Key F and Cmd+Ctrl+F (macOS) or F11 (Windows) toggle fullscreen. Escape leaves it (Escape rule of 105).
- Fullscreen shows the picture and the transport band. A pin button on the band keeps it visible. Unpinned, the band hides after 2 s with no pointer move and shows on a move.
- The meters become a transparent overlay. Default position: top left. The operator drags it, and it snaps to the nearest corner when released within 48 px of one. A hide button on the overlay hides it; a key (M) brings it back.
- The overlay shows the meters and no tabs. The window minimum size of 1280x720 does not apply in fullscreen.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/app.rs` (viewport)
- `crates/ui/src/shell.rs` (fullscreen layout)
- `crates/ui/src/panels/meters.rs` (overlay mode)
- `crates/app/src/keys.rs`
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md` 7

## Depends on

101, 102.

## Parallel with

104.

## Acceptance tests

- `fullscreen_key_toggles_the_viewport`
- `escape_leaves_fullscreen`
- `fullscreen_shows_picture_and_transport_only`
- `unpinned_band_hides_after_2_s`
- `pin_keeps_the_band_visible`
- `band_shows_on_pointer_move`
- `meter_overlay_defaults_top_left`
- `meter_overlay_snaps_to_the_nearest_corner`
- `meter_overlay_hide_and_show`
- `overlay_has_no_tabs`
