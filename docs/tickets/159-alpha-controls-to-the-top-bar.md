# 159 Move the alpha controls off the picture, into the top bar

## Goal

Nothing on the picture looks like a button unless it is one, and the picture area shows only the picture.

## What the operator sees

- The ALPHA badge at the top left of the picture (`panels/picture.rs`, SPEC 7.15) looks like a button but does nothing when clicked.
- The ALPHA VIEW switch (FILL, KEY, SPLIT) at the top right of the picture (`panels/alpha_view.rs`) covers part of the picture.

## Design

- Remove the ALPHA badge from the picture. The CODEC cell of the fact strip already has the tag ALPHA (7.9), so the operator still sees that the track has alpha.
- Move the ALPHA VIEW switch to the top bar, at the right, before FULLSCREEN and SETTINGS. It shows only for a track with alpha, as now. The name and summary give up the width it takes; they already shorten to fit.
- The A key still goes to the next view, from anywhere, as now.
- Fullscreen hides the top bar. There the A key works, and a short notice in the band names the new view (for example `ALPHA VIEW: KEY`). Open point for the design owner: a switch in the band instead.
- The picture keeps the safe-area guides, the error text and the zoom minimap as its only overlays (SPEC 7.1 layout table).
- Update SPEC 7.15, the layout table row for the picture and the top bar, and the ALPHA VIEW row of the key table.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/alpha_view.rs` (the switch, now drawn in the top bar; `video_rects` stays)
- `crates/ui/src/panels/picture.rs` (remove the badge)
- `crates/ui/src/panels/top_bar.rs`
- `crates/ui/src/labels.rs` (only if a label goes unused)
- `docs/SPEC.md`

## Depends on

Nothing.

## Parallel with

All of S16 and S17 except 152, which also changes what floats over the picture; either order works.

## Acceptance tests

- `picture_has_no_alpha_badge`
- `alpha_view_switch_is_in_the_top_bar`
- `alpha_view_switch_hidden_without_alpha`
- `a_key_cycles_alpha_view`
- `fullscreen_a_key_names_the_new_view`
- `top_bar_fits_at_1280_with_the_alpha_switch` (long name and summary)
