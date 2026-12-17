# 131 Tell a frame missing from the file from a frame the player dropped

## Goal

The operator knows whether a dropped frame is a fault of the recording or only of this playback. One is a reason to reject the file; the other is not.

## Design

- Two faults replace DROPPED FRAMES:
  - **Missing in the file** (a fault of the recording, caution): the packet scan of ANALYZE finds a gap in the video timestamps larger than 1.5 times the usual frame interval of a CFR track, or a frame count lower than duration times rate. Each gap is an event at its time, with the count of missing frames. Live input: frames the capture device or FFmpeg's input reports as lost.
  - **Dropped by the player** (not a fault of the file, info level, grey): mpv's frame drops and decoder drops while playing. Its text says it is the player, and the sidebar entry offers the hint the SPEC already gives (turn on hardware decode). It does not mark the timeline as a file fault.
- Pick the labels with the ASD-STE100 rules (for example `FRAMES MISSING IN FILE` and `PLAYER DROPPED FRAMES`). Every word goes through `approved_words.txt`.
- The VIDEO tab shows both counts on separate rows. RESET clears the player count; the file count stays, because it is a fact of the file.
- Update SPEC 7.x (the fault table and the VIDEO tab line) and the existing drop tests.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/probe/src/scan.rs` (gap detection)
- `crates/app/src/session.rs` (the drop log), `crates/app/src/faults.rs`, `crates/app/src/info.rs` (VIDEO tab rows)
- `crates/ui/src/model.rs` (`FaultKind`, `EventKind`), `crates/ui/src/panels/video_tab.rs`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` (fault table, VIDEO tab line)

## Depends on

128 (it reads the player drop counters for SLOW) and 129 (it edits `Session::reset_meters`). Start after both land.

## Parallel with

125, 126, 130.

## Acceptance tests

- `scan_finds_a_timestamp_gap_in_a_cfr_track`
- `scan_reports_no_gap_in_a_clean_file`
- `file_gap_is_a_caution_with_its_time_and_count`
- `player_drop_is_not_a_file_fault`
- `player_drop_entry_says_it_is_the_player`
- `video_tab_shows_file_and_player_drops_on_separate_rows`
- `reset_clears_player_drops_and_keeps_file_gaps`
- `file_with_cut_frames_reports_missing_frames` (long; make the sample by cutting frames out with the full ffmpeg)
