# 125 Center the speed dial on zero

## Goal

The speed dial reads like a shuttle: zero in the middle, backward speeds to the left, forward speeds to the right.

## Design

- The dial's ruler runs from -4x on the left through 0 in the center to +4x on the right. Ticks and labels mirror on both sides (long tick and label each 0.50x, short tick each 0.05x, as now).
- The thumb starts at the current signed speed. A drag left of center sets a backward speed (negative `SetSpeed`), right of center a forward one. Releasing at 0 (within the snap) holds the frame (pause) and changes nothing else.
- The snap, the hold and drag thresholds and the click preset cycle stay as SPEC 7.7 says. Update SPEC 7.7 to match.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/widgets/speed_dial.rs` and its tests
- `docs/SPEC.md` 7.7 (the dial paragraph only)

## Depends on

Nothing.

## Parallel with

124, 126, 128.

## Acceptance tests

- `dial_centers_zero`
- `dial_left_of_center_sets_a_backward_speed`
- `dial_right_of_center_sets_a_forward_speed`
- `dial_labels_mirror_on_both_sides`
- `dial_release_at_zero_pauses`
