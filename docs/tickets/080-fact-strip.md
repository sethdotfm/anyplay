# 080 Add the fact strip

## Goal

The facts that decide accept or reject are on screen with no press.

## Design

- A 48 px strip under the top bar with eight cells: CODEC, FRAME SIZE, FRAME RATE, SCAN, COLOR, AUDIO, DURATION, BIT RATE, with tags (ALPHA, VFR LIKELY, VFR, ASSUMED, HDR · TONE-MAPPED). Widths are in the revision table.
- A press on a cell opens the related tab.
- `anyplay-probe` gets a fixed table of short codec names, at most 20 characters.
- A value the header does not give shows "--" in `status-idle` (no data, revision section H) (grey in live mode and the empty state). After ANALYZE FILE a cell shows the analyzed value.
- The video badges leave the picture. The top bar goes from 56 to 48 px to make room.
- Revision section C, Fact strip.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- a new `crates/ui/src/panels/fact_strip.rs`, `crates/ui/src/shell.rs` (regions)
- `crates/ui/src/model.rs` (fact strip model), `crates/app/src/app.rs` (view model only)
- `crates/probe/src/` (short codec name table)
- the badge code, `crates/ui/src/theme.rs`, `DESIGN.md` (`fact-strip`, `fact-cell`, top bar height), `docs/SPEC.md` 7.2 and 7.9

## Depends on

079 for the shorter top bar layout.

## Parallel with

082. 081 uses the strip; land 080 first.

## Acceptance tests

- `codec_short_name_is_at_most_20_characters`
- `fact_strip_shows_header_facts`
- `fact_strip_fits_longest_values_at_1280`
- `fact_cell_press_opens_related_tab`
- `color_cell_shows_assumed_tag`
- `picture_has_no_badges`
