# 134 Touch up the audio section

## Goal

The meters, the mode row and the loudness cells look finished and behave the way the operator expects when they press, drag and snap.

## Design

- The operator said the general audio UI needs touchup. Before changing code, run a design review of the meters panel, the mode row (with the 129 volume fader), the route tags, the loudness section and the meter height drag handle against `DESIGN.md` (the `impeccable` skill's critique mode works for this) and list the findings in the PR body with before and after screenshots.
- Known items to check: the drag and snap of the meter height handle (it should follow the pointer with no lag and snap to the equal share within a few px, with a short motion from 132), alignment of the scale, numbers and bars, the hit targets of the channel bars, how SOLO, MUTE and MONITOR read in both themes, and text that crowds at the 440 px column.
- The operator has no single complaint: "Just feels unpolished." So the review decides the list. Aim for the finish of the rest of the app (spacing on the 4 px grid, aligned baselines, consistent control heights, clear pressed and hover states, no crowding), not new features.
- Ask the operator through the PR for any specific complaint you cannot see in the screenshots.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/meters.rs`, `crates/ui/src/panels/loudness.rs`
- `crates/ui/src/shell.rs` (only the meter height handle)
- `DESIGN.md` (only the meters section, if a token must change)

## Depends on

129 (mode row and fader), 132 (motion tokens), 133 (`shell.rs`). Start after they land.

## Acceptance tests

- `meter_height_handle_snaps_to_the_equal_share`
- `meter_height_handle_follows_the_pointer`
- `meters_panel_fits_at_440_px_in_both_themes`
- Plus a named test for each defect the review fixes.
