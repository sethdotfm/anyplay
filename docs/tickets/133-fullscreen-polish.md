# 133 Smooth the fullscreen view and give it a button

## Goal

Going into and out of fullscreen, and showing or hiding its controls, feels smooth. The operator finds fullscreen and the hidden meters without knowing the keys.

## Design

- Enter and leave fullscreen with the motion of 132: the chrome fades out (in), and the transport band and the meter overlay fade and slide in from their edges. Use the duration tokens of 132. No frame shows a half-laid-out window.
- The transport band's auto-hide (2 s after the last pointer move) fades the band out and in instead of popping. The meter overlay's HIDE and the M key fade it too.
- A FULLSCREEN button with a fullscreen glyph (four corner brackets; the leave glyph points inward) in the top bar next to SETTINGS, and in the fullscreen transport band to leave. Hover text gives the keys.
- Hidden meters: when the overlay is hidden in fullscreen, a METERS button in the band brings it back (the M key still works). The operator could not find how to show them.
- The meter overlay drag and snap: the overlay follows the pointer with no lag, shows a drag affordance on its top strip, and animates the last few pixels into the corner when it snaps (48 px rule, SPEC 7.1). It never snaps under the transport band.
- Update SPEC 7.1 and the shortcuts list.

Source: operator feedback of 2026-12-16 (batch 2): "make that feel a little less clunky", "add a Fullscreen icon", "how can I show the hidden audio meters", "the drag and snap ... needs touchup". Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/shell.rs` (the fullscreen layout, band hide, meter overlay drag and snap)
- `crates/ui/src/panels/top_bar.rs` (the FULLSCREEN button)
- `crates/ui/src/panels/transport.rs` (only the fullscreen band buttons)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only), `docs/SPEC.md` 7.1

## Depends on

124 (transport panel), 126 and 130 (edits in `shell.rs`), 132 (motion tokens). Start after they land.

## Acceptance tests

- `fullscreen_button_in_the_top_bar_enters_fullscreen`
- `fullscreen_band_button_leaves_fullscreen`
- `hidden_meters_show_again_from_a_band_button`
- `band_auto_hide_fades_and_takes_no_input_when_hidden`
- `meter_overlay_snaps_into_the_corner_with_an_animation`
- `meter_overlay_never_snaps_under_the_band`
- `fullscreen_enter_and_leave_animate_with_the_motion_tokens`
