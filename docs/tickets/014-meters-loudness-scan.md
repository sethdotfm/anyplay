# 014 Meters: loudness scan job

## Goal

Run the bundled ffmpeg over all audio with the same measuring filters as the tap, and return whole-file values for each channel and each loudness source.

## Owns

- `crates/meters/src/scan.rs`
- `crates/meters/tests/loudness_scan.rs`

## Depends on

003, 006, 012, 015, 017

## Parallel with

013, 019 to 023, UI tickets.

## Acceptance tests

- `scan_integrated_matches_reference`: Long. Integrated loudness and true peak for `sine_m20_stereo.mov` and `surround_51.mov` are within 0.1 of the manifest's reference values.
- `scan_finds_silent_channel`: Long. `mono16_one_silent.mxf` reports channel 7 as having no signal and no other.
- `scan_finds_clip_times`: Long. `clipped.wav` reports clips with times inside the clipped part.
- `scan_no_audio`: `no_audio.mp4` returns the no-audio result with no child process.
- `scan_cancel`: Long. Cancel ends the child within 200 ms.

## Notes

- If the spike rejected the tap, this ticket's ffmpeg command is also the base of the fallback meter source.
