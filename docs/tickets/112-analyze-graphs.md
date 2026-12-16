# 112 Make the analyze graphs bigger and add audio over time

## Goal

The analyze graphs are large, labeled on both axes, and show the stats under a hover crosshair, for video and for audio over time.

## Design

- Make the analyze graph bigger, with a crosshair that follows the pointer and shows the stats at that point (time, value, unit, and the channel for audio).
- Analyze audio over time with the same graph type: per-channel peak and loudness (momentary) over time from ANALYZE.
- Label both axes with units (time in timecode or seconds, values in dBFS, LUFS or the video unit). Do not leave an axis unlabeled.
- The time axis follows the video while it plays. A separate play-position crosshair follows playback. The user's hover crosshair draws on top and wins when both are visible.
- The audio series come from the loudness scan and the packet scan that ANALYZE already runs (`crates/meters/src/scan.rs`); extend the scan output with a time series, and keep the scan cancellable through `anyplay-jobs`.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/analyze_graph.rs` (or the current graph file)
- `crates/meters/src/scan.rs` (time series)
- `crates/app/src/measure.rs`
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md` 8

## Depends on

087 is merged (analyze range). 099 (same timeline area).

## Parallel with

none.

## Acceptance tests

- `analyze_graph_is_larger_than_before`
- `graph_axes_have_labels_and_units`
- `hover_crosshair_shows_stats_at_the_point`
- `audio_series_have_one_line_per_channel`
- `scan_returns_a_peak_and_loudness_time_series`
- `play_crosshair_follows_the_playhead`
- `hover_crosshair_draws_over_the_play_crosshair`
- `time_axis_follows_the_video_while_playing`
- `audio_over_time_matches_the_scan_totals` (long)
