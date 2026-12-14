# 045 App: header probe, tabs, jobs and faults

## Goal

Run the header probe on open, feed the tabs, run both jobs from MEASURE FILE, and build the full fault list of SPEC 9.

## Owns

- `crates/app/src/info.rs`, `crates/app/src/measure.rs`, `crates/app/src/faults.rs`
- Edits `crates/app/src/session.rs`

## Depends on

011, 013, 014, 023, 032, 035, 036, 037, 038, 044

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `open_does_not_start_jobs`: Unit, fake tools. After open, the only child started is the header probe.
- `picture_does_not_wait_for_probe`: Unit. First frame with a probe still running gives Ready with empty tabs.
- `probe_failure_gives_fault`: Unit. A probe timeout gives the STATS NOT AVAILABLE fault and playback continues.
- `measure_starts_two_jobs`: Unit. `MeasureFile` starts the packet scan and the loudness scan. With no audio it starts one.
- `measure_cancel_kills_both`: Long. Cancel leaves `live_children()` at 0 within 200 ms.
- `measure_one_fails_other_continues`: Unit. A failed loudness scan gives MEASUREMENT FAILED and the packet results still arrive.
- `fault_list_complete`: Unit. For each row of SPEC 9, a session state that triggers it produces the fault with the right level and strip flag.
- `color_assumed_fault`: Long. `h264_untagged.mp4` gives the COLOR ASSUMED fault. `h264_709.mp4` gives none.
- `normal_file_has_no_faults`: Long. `h264_709.mp4` with normal audio gives an empty fault list after 3 s of playback.
- `copy_json_to_clipboard`: `CopyText` puts the text on the clipboard.
