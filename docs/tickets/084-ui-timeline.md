# 084 Revise the timeline

## Goal

The timeline shows every fault where it happened, says what it is on hover, and uses one time base.

## Design

- Band 52 px, track 36 px, 12 px above the track for the IN and OUT caps of ticket 086.
- Ruler labels in file timecode (HH:MM:SS without timecode). The elapsed time leaves the band; a TO END readout (104 px) sits at the right.
- The playhead tag shows only during a scrub.
- Fault marks are 12 px high on the top edge, from start to end for a range, never under 4 px; marks use `lamp-error` and `lamp-warn`, and error draws over warn. Hover opens a box with kind, data and time or range (several when marks overlap). A press seeks to the start.
- Hover on a mark outlines its sidebar entry and scrolls it into view; hover on an entry outlines its marks, through one shared hovered-event value.
- Revision section C, Timeline band.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/timeline.rs`
- `crates/ui/src/shell.rs` (band height, hovered event)
- `crates/ui/src/theme.rs`, `DESIGN.md` (timeline tokens, `mark-tip`, `timeline-to-end`), `docs/SPEC.md` 7.7

## Depends on

082. 083 for the link test from the sidebar side.

## Parallel with

085.

## Acceptance tests

- `ruler_labels_use_file_timecode`
- `to_end_readout_has_minus_sign`
- `playhead_tag_shows_only_during_scrub`
- `fault_range_is_drawn_from_start_to_end`
- `fault_mark_is_at_least_4_px_wide`
- `mark_hover_shows_kind_data_and_time`
- `mark_press_goes_to_its_start`
- `mark_hover_highlights_sidebar_entry`
- `entry_hover_highlights_its_marks`
