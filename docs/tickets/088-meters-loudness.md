# 088 Revise the meters and the loudness cells

## Goal

The meters and loudness read cleanly at every size, and the loudness says which span it covers, including the range.

## Design

- SOLO, MUTE and MONITOR are one joined control; RESET is a separate button at the right.
- Bars are at most 40 px wide, 2 px apart. The scale has dBFS under it, and labels do not overlap at the 120 px minimum. Channel numbers alternate between two rows above 16 channels. The track bracket sits 4 px under the numbers.
- Loudness: caption lines "LOUDNESS · CH 1+2" and "INTEGRATED · FROM …" or "INTEGRATED · IN … TO OUT …", then a 2 x 2 grid with the unit in a fixed slot.
- With a range, INTEGRATED and TRUE PEAK count only IN to OUT, clear when a point moves and at each pass through IN.
- Spare height is shared between the bars and the tab content.
- Revision section C, Right column.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/meters.rs`, `crates/ui/src/panels/loudness.rs`
- `crates/meters/src/` (range reset of integrated and true peak)
- `crates/ui/src/shell.rs` (height share)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md` (`meter-bar-max`), `docs/SPEC.md` 6.2, 7.5, 7.6

## Depends on

086 for the range part; the rest needs nothing.

## Parallel with

087, 089.

## Acceptance tests

- `reset_is_apart_from_the_modes`
- `meter_bar_is_at_most_40_px_wide`
- `meter_scale_has_unit`
- `scale_labels_do_not_overlap_at_min_height`
- `channel_numbers_stagger_above_16_channels`
- `loudness_cells_fit_at_min_column`
- `loudness_caption_names_the_span`
- `loudness_caption_names_in_and_out_with_a_range`
- `integrated_counts_only_inside_the_range`
- `integrated_clears_when_a_point_moves`
