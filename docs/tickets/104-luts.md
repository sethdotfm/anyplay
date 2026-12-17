# 104 Load LUTs and built-in color transforms

## Goal

The operator loads a .cube 3D LUT, or picks a built-in transform for a log or HDR source, and sees the active LUT in the COLOR tab.

## Design

- Path decision first (shared with 093): mpv's `--lut` needs the libplacebo renderer (`gpu-next`); FFmpeg's `lut3d` works through `vf`. Write the finding in `docs/adr/0012-lut-path.md`, pick one, and build on it. If you pick `lut3d`, ticket 093 adds the filter.
- Settings panel: LUT, with LOAD and CLEAR. COLOR tab shows the active LUT name or `NONE`. A LUT is a view aid: the facts, the scans and the meters do not change.
- Built-in transforms, generated from the published formulas, no vendor files: S-Log3 to Rec.709, LogC3 to Rec.709, V-Log to Rec.709, C-Log3 to Rec.709. PQ and HLG to SDR use mpv's tone mapping.
- A bad .cube file (wrong size, no `LUT_3D_SIZE`, non-numeric row) shows a fault text and leaves the old LUT in place.
- Parse the .cube file in a crate with no libmpv dependency (`crates/probe` or a new small module in `crates/ui`), so the tests run in the fast group.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/player/src/options.rs`, `crates/player/src/` (apply the LUT)
- `crates/probe/src/` (cube parser, transforms)
- `crates/ui/src/panels/settings.rs`, `crates/ui/src/panels/color.rs`
- `crates/app/src/settings.rs`
- `docs/adr/0012-lut-path.md`, `docs/SPEC.md` 7.7

## Depends on

093 for the filter path. 101, 102, 103 for the picture files.

## Parallel with

none.

## Acceptance tests

- `cube_parser_reads_a_valid_lut`
- `cube_parser_rejects_a_missing_size`
- `cube_parser_rejects_a_short_table`
- `cube_parser_rejects_a_non_numeric_row`
- `slog3_transform_matches_the_published_value_at_18_percent_grey`
- `logc3_transform_matches_the_published_value_at_18_percent_grey`
- `vlog_transform_matches_the_published_value_at_18_percent_grey`
- `clog3_transform_matches_the_published_value_at_18_percent_grey`
- `color_tab_names_the_active_lut`
- `bad_lut_keeps_the_old_one_and_shows_a_fault`
- `lut_changes_the_rendered_frame` (long)
- `lut_does_not_change_the_meters` (long)
