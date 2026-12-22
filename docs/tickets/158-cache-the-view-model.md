# 158 Stop rebuilding the whole view model every frame

## Goal

The per-frame UI work does not grow with the number of events, and steady playback makes few allocations.

## Cause

From a code read (not measured), each egui frame:

- `app.rs` `view_model_for` calls `session.file_view` (`session.rs`), which sorts the video gaps, builds gap, clip and drop events, sorts and joins them, groups occurrences, sorts and dedups the marks, and builds the info tabs and fact strip. All of it again, even when nothing changed.
- `scopes_view` (`app.rs`) clones `ScopeData`: about 490 KB for a waveform and 1.5 MB for a parade, so up to 90 MB/s at 60 Hz while a scope shows.
- `alarm_sidebar::entries` builds a `String` per entry and paints every row with no culling.
- `timeline::mark_boxes` rebuilds over all events, and `event_key` clones a `Vec` per box.
- `keys::shortcut_rows`, `settings.view()`, `recent_streams.clone()` run with the settings closed.
- `mpv_player.rs` `video_report` reads about 25 mpv properties every frame, for as long as a color tag stays `auto` or `unknown`. For some files that is forever.
- `audio.rs` `step_meters` returns true whenever playing, even with no new tap data, which keeps the 16 ms wake.
- `graph.rs` smooths and finds the maxima of each series (up to 4000 points) every frame.

## Design

- Give `Session` a generation counter that moves when measure, report, drops, player faults or the file change. Cache `FileView` and the parts built from it (sidebar entries, timeline boxes) by that counter.
- Put `ScopeData` in an `Arc` in the view model.
- Build the settings and shortcut views only while the settings panel shows.
- Stop reading the color tags after 2 s from the first frame, or after two reads that agree, and keep what mpv said.
- `step_meters` returns true only when a meter value changed.
- Cache the smoothed graph series by (series, window).
- Virtualize the sidebar list (`show_rows`).
- Add a debug count of allocations per frame (a counting allocator under `--trace`) so a later change that adds per-frame work shows up.

Source: efficiency review of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/app.rs` (`view_model_for`, `scopes_view`), `crates/app/src/session.rs` (`file_view`, the counter)
- `crates/app/src/mpv_player.rs` (`video_report`), `crates/app/src/audio.rs` (`step_meters`)
- `crates/ui/src/panels/alarm_sidebar.rs`, `crates/ui/src/panels/timeline.rs` (`mark_boxes`, `event_key`), `crates/ui/src/widgets/graph.rs`
- `crates/ui/src/model.rs` (`Arc<ScopeData>`)

## Depends on

147 and 148 edit `alarm_sidebar.rs`; 153 edits `timeline.rs` and `graph.rs`. Land after them.

## Parallel with

155, 156, 157.

## Acceptance tests

- `file_view_rebuilds_only_on_a_new_generation`
- `scope_data_is_shared_not_copied`
- `settings_view_builds_only_while_open`
- `color_tags_stop_reading_after_they_settle`
- `meters_wake_only_on_change`
- `steady_playback_allocations_per_frame` (bench: record the number, then cap it)
