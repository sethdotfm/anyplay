# 140 Put the fullscreen controls in the band and add the timeline

## Goal

In fullscreen the operator finds every control in the transport band, the band shows where the playhead is, and the scopes can float over the picture like the meters.

## Design

Operator feedback of 2026-12-16, on a fullscreen screenshot:

- PIN, METERS and FULLSCREEN hang over the right end of the band as loose buttons. Move them into the band itself, at its right end, at the band's control height.
- PIN becomes a pin icon (a new `Icon::Pin` in `widgets/button.rs`), latched (`latch`) while the band is pinned. Its hover text keeps the label PIN and says what it does.
- Add a SCOPES toggle beside METERS. It shows and hides a floating scope overlay in fullscreen.
- The scope overlay in fullscreen has the same style and behaviour as the meter overlay: the same surface, rim and soft shadow (138), the same grip strip with dots, drag and corner snap with the glide (133), HIDE, and it stays above the band. The two overlays do not snap into the same corner: the second one takes the next free corner. Reuse the meter overlay code; do not write a second one. Today minimal fullscreen draws no scope (`shell.rs`), so a hidden scope overlay must still bin no frame (`scopes_do_no_work_while_hidden`).
- Use the unused width of the band for the timeline: the playhead, IN and OUT, and the time readout, between the transport buttons and the controls at the right end. It works like the windowed timeline (scrub, marks); reuse `panels/timeline.rs`, do not copy it.
- The band still hides 2 s after the last pointer move unless pinned, with the 133 motion.
- All of it fits at 1280 px wide.

## Owns

- `crates/ui/src/shell.rs` (the fullscreen band and the fullscreen overlays only)
- `crates/ui/src/panels/transport.rs` (the fullscreen band layout)
- `crates/ui/src/panels/scope_overlay.rs`
- `crates/ui/src/widgets/button.rs` (the pin icon)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (new labels only)
- `docs/SPEC.md` 7.1 fullscreen lines

Ticket 134 is editing the meter overlay's inside (`panels/meters.rs` and the meter overlay in `shell.rs`). Coordinate through the lead session; merge `review/wave-11` before the PR if 134 lands first.

## Depends on

133 (fullscreen motion and band buttons), 138 (overlay rim and shadow). Both landed.

## Acceptance tests

- `fullscreen_band_holds_pin_meters_scopes_and_fullscreen`
- `pin_is_an_icon_and_latches_while_pinned`
- `scopes_toggle_shows_a_floating_scope_overlay`
- `scope_overlay_drags_and_snaps_like_the_meter_overlay`
- `two_overlays_never_share_a_corner`
- `fullscreen_band_has_a_timeline`
- `fullscreen_band_fits_at_1280`
- `scopes_do_no_work_while_hidden` stays green
