# 098 Rework the speed control with a drag dial

## Goal

The speed control cycles presets with a click and opens a fine dial with a hold or a drag, modeled on the operator's blog player.

## Design

- Reference: `recon-speed.md` in the notes folder (summary below). Keep AnyPlay's range 0.25x to 4x with reverse and the fixed-width readout of 076.
- Click (release under 260 ms and under 8 px sideways): cycle the presets 1, 1.25, 1.5, 2, 0.75 (AnyPlay adds 0.5 and 4 between them, in the list in `labels.rs` or the model), wrapping. From an off-list speed, go to the next preset above it.
- Hold 260 ms, or move 8 px sideways: open a dial. The dial is a ruler with long ticks at each 0.5x and short ticks at each 0.05x, labels below, and a thumb. It is relative to the speed at press: dragging the dial width sweeps the full range. Within 0.03 of a quarter step the value snaps to it, otherwise it rounds to 0.01. Release commits.
- Double click resets to 1x. Hover shows a tip that names click, hold and double click. The click that ends a hold or drag does not cycle.
- The dial must not cover the timeline: it opens above the control or over the band's empty space, never over the ruler.
- Fix the readout: the text ` 1.00x` has a leading sign slot, so the digits sit right of center. Center by the visible text (ticket 105 adds the shared helper; if 105 is not merged, add a local test with pixel bounds).

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/transport.rs`
- `crates/ui/src/widgets/` (a new `speed_dial.rs`)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md` 7.3

## Depends on

097.

## Parallel with

099, 100 (do after).

## Acceptance tests

- `speed_click_cycles_the_presets`
- `speed_click_from_an_off_list_value_goes_to_the_next_above`
- `speed_hold_opens_the_dial`
- `speed_sideways_move_opens_the_dial`
- `speed_dial_is_relative_to_the_start_speed`
- `speed_dial_snaps_within_0_03_of_a_quarter_step`
- `speed_dial_rounds_to_0_01_elsewhere`
- `speed_double_click_resets_to_1x`
- `speed_hold_release_does_not_cycle`
- `speed_dial_does_not_cover_the_timeline`
- `speed_readout_digits_are_centered`
- `speed_hover_names_the_gestures`
