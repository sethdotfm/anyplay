# 087 Analyze the range

## Goal

The operator analyzes only the part of a long file that matters, for example 10 minutes of a multi-hour ProRes file.

## Design

- The jobs take an optional start and end and pass them to the tools (ffprobe and ffmpeg read intervals and seek), so only IN to OUT is read.
- The ANALYZE RANGE row turns on with a range and shows the range length. Results carry "ANALYZED · IN … TO OUT …" in their caption. Faults found get marks and sidebar entries.
- The fact strip and the "~" frame mark do not change, because they describe the whole file.
- Revision section C, Top bar and IN and OUT points.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/jobs/src/`, `crates/probe/src/` (packet scan range), `crates/meters/src/` (loudness scan range)
- `crates/ui/src/panels/top_bar.rs` (range row only), the tab captions
- `crates/app/src/` (job wiring)
- `docs/SPEC.md` 8

## Depends on

086, 079.

## Parallel with

088.

## Acceptance tests

- `analyze_range_row_is_disabled_with_no_range`
- `analyze_menu_shows_range_length`
- `range_job_passes_in_and_out_to_the_tool`
- `range_results_caption_names_in_and_out`
- `range_analysis_keeps_the_approximate_frame_mark`
- `range_analysis_does_not_change_the_fact_strip`
- `analyze_range_reads_only_the_range` (long)
