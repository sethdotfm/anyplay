# 038 UI: METADATA tab

## Goal

Draw the tag tree with FIND and COPY AS JSON (SPEC 7.8).

## Owns

- `crates/ui/src/panels/metadata_tab.rs`
- `crates/ui/tests/metadata_tab.rs`

## Depends on

031, 035

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `metadata_tree_groups`: Tags group under container, each track and chapters, in file order.
- `metadata_find_filters`: Typing "time" keeps `creation_time` and `timecode` rows and their parents, and hides the others. Match is case-blind on key and value.
- `metadata_find_no_result`: A FIND text with no match shows one line that says so.
- `metadata_copy_json`: COPY AS JSON returns `Action::CopyText` with the raw ffprobe JSON.
- `metadata_long_values_wrap`: A 2,000 character value wraps and does not widen the column.
- `metadata_1000_tags_fast`: A model with 1,000 tags draws a frame in under 4 ms (only visible rows are laid out).
