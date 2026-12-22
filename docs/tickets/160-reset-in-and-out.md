# 160 Reset IN and OUT with an X beside each flag

## Goal

The operator can reset IN or OUT with one sure press on an X beside its flag.

## What the operator sees

RESET IN and RESET OUT are "weird and finicky". From the code (`timeline.rs`, `clear_buttons` and `caps_input`):

- They are 12 px high (`TIMELINE_CAP_HEIGHT`) with 3 px side padding, the size of the caps. Every other button is 36 px or more (`CONTROL_H`). A 12 px target is hard to hit, above all on a Windows display at 100 % scale.
- They come and go, and RESET IN moves. They are laid out from the right, OUT first, so RESET IN jumps left when OUT gets set and back when it is reset.
- In the fullscreen band (`compact`), the to-end readout is gone, so the buttons sit over the right end of the track, on top of the OUT cap when OUT is near the end.
- They are drawn by hand, not with the shared `Button`. They have no pressed state, no key hint, and a hover fill only.
- The caps also reset on a double press, and a single press opens the timecode field. The first press of a double press opens the field, and the second closes it and resets, so the field flashes. A slow double press opens the field and leaves the point set.

## Design

- An X icon beside each set flag resets it. IN's X sits just right of the IN cap and OUT's X just left of the OUT cap, so each X moves with its flag and never sits on the other one's place. Draw it as an icon (two strokes), not as text, in the same color as its cap. Its hit area is at least 24 x 24 px, larger than the drawn icon. A press on X resets that point. The cap itself still drags and opens the field. Hover text on X: `RESET IN` or `RESET OUT`, with the key (Option+I, Option+O).
- When IN and OUT are close, the two X icons would sit between the caps. Then IN's X goes left of the IN cap and OUT's X right of the OUT cap.
- Remove the separate RESET IN and RESET OUT buttons from the strip.
- Remove the double press reset on a cap. The single press opens the field at once, with no wait for a possible second press. The other ways to reset stay: `×`, drag to the end, a typed value at the end, Option+I, Option+O, X.
- Keep the strip height. If 12 px is too small to read the X, raise `TIMELINE_CAP_HEIGHT` with the design owner (DESIGN.md and theme.rs in one commit).
- Same behavior in the window and in the fullscreen band.
- Update SPEC (the IN and OUT bullets of the timeline section).

Source: operator feedback of 2026-12-17: the buttons "look small and still cumbersome", and should be "X" icons by each IN and OUT flag. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/timeline.rs` (`caps_input`, `cap_geometry`, `clear_buttons`, the cap painting)
- `crates/ui/src/theme.rs`, `DESIGN.md` (only if the cap height changes)
- `docs/SPEC.md`

## Depends on

153 and 154 edit `timeline.rs`. Land after them, or before both; not at the same time.

## Parallel with

150, 151, 152, 155, 156, 157, 159.

## Acceptance tests

- `set_flag_shows_an_x_beside_it`
- `x_hit_area_is_at_least_24px`
- `press_on_x_resets_only_that_point`
- `press_on_cap_opens_the_field_at_once`
- `double_press_on_cap_does_not_reset`
- `x_moves_with_its_flag`
- `close_flags_put_their_x_outside`
- `fullscreen_band_x_does_not_overlap_the_caps`
- `strip_has_no_separate_reset_buttons`
