# 107 Show all metadata and find it by fuzzy match

## Goal

The METADATA tab shows everything that ffprobe reports, and the FIND box ranks and highlights fuzzy matches.

## Design

- Extract the whole probe: format, streams, side data (mastering display, content light, display matrix), disposition, chapters and timecode tracks, and every tag. `crates/probe/src/parse.rs` takes only `tags` now.
- Group by section with the section name as a heading row, and keep long values readable (wrap, copy on click).
- FIND: a fuzzy finder. Characters match in order but not next to each other (`mdsp` finds `mastering_display`). Rank by contiguous runs and word starts, show the best first, and highlight the matched characters.
- Matching is a pure function in a crate with no libmpv dependency.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/probe/src/parse.rs`, `crates/probe/src/model.rs`
- `crates/ui/src/panels/metadata_tab.rs`
- `crates/ui/src/fuzzy.rs` (new)
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 7.9

## Depends on

105 (shared shell).

## Parallel with

106.

## Acceptance tests

- `probe_reads_side_data_and_disposition`
- `probe_reads_chapters`
- `probe_reads_timecode_tracks`
- `probe_reads_mastering_display_and_content_light`
- `metadata_tab_groups_by_section`
- `fuzzy_matches_characters_in_order`
- `fuzzy_ranks_contiguous_runs_above_scattered_ones`
- `fuzzy_ranks_word_starts_above_mid_word`
- `fuzzy_returns_the_matched_positions`
- `find_box_highlights_matched_characters`
- `find_box_shows_nothing_for_no_match`
