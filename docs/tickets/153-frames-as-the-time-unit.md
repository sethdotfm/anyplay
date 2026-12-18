# 153 Count time in frames on the timeline and the graphs

## Goal

Every time the UI shows for a file with a frame rate is a whole frame: ticks, labels, the playhead, the hover tag, the graphs. No label is ever one frame off, and no label shows decimals of a second.

## What the operator sees

- With the playhead on the last frame, every number on the timeline shows one frame off.
- In a 59.94 fps file the tick labels read `00:00:01:59`, `00:00:03:59`, `00:00:05:59`, where they should read whole seconds (photo of 2026-12-17).
- The analyze graphs show `HH:MM:SS.t` when zoomed in (`widgets/graph.rs`, `time_text`).

## Cause

- `timeline::ticks` and `major_times` place ticks at whole seconds (`k * step`). `ruler_label` then calls `timecode_at`, which counts frames from the play position: `floor((seconds - position) * rate + 1e-3)`. At 59.94 fps, 2.0 s is frame 119.88, and the floor gives frame 119, which is `01:59`.
- Each label is relative to `t.position`. When mpv reports a position that is not on a frame start (it clamps near the end, at EOF), every label moves by one frame together. That is the last-frame offset.

## Design

- Work in frame indices, not seconds. A file with a frame rate has frame 0 at its start time. A time on screen is a frame index, and the timecode of index `n` is the start timecode plus `n` frames (drop frame aware), with no reference to the play position.
- The play position is the index of the shown frame, from mpv's `estimated-frame-number` or `round((time-pos - start) * rate)`, never a floor of a raw time.
- Tick steps are whole frame counts. For a timecode file, the steps are whole timecode seconds and minutes (for example 60 frames at 59.94 NDF, so the label reads `:00` frames). Ticks sit at their frame's start.
- The graphs share the same model: the time axis is in frames, the labels are timecodes (or frame numbers when zoomed below one second), and zoom snaps to whole frames. `time_text` with tenths goes.
- A file with no frame rate (audio only) keeps whole seconds.
- Update SPEC: the timeline rules (section 7.x) and the analyze graph axis (8).

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/timeline.rs` (tick placement, `timecode_at`, `frames_between`, `frame_number_at`)
- `crates/ui/src/widgets/graph.rs` (the time axis)
- `crates/ui/src/clock.rs`
- `crates/app` where `Transport::position` and `frame_number` are filled
- `docs/SPEC.md`

## Depends on

Nothing.

## Parallel with

150, 151, 152. Before 154.

## Acceptance tests

- `tick_at_two_seconds_reads_two_seconds_at_59_94`
- `ticks_sit_on_frame_starts`
- `last_frame_labels_match_the_first_frame_labels` (the same tick label with the playhead on frame 0 and on the last frame)
- `timecode_at_does_not_depend_on_the_play_position`
- `drop_frame_ticks_skip_the_dropped_numbers`
- `graph_axis_shows_no_decimal_seconds`
- `graph_zoom_snaps_to_whole_frames`
- `audio_only_file_keeps_whole_seconds`
