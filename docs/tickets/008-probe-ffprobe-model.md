# 008 Probe: ffprobe JSON model and parser

## Goal

Parse `ffprobe -show_format -show_streams -show_chapters -of json` output into typed `MediaInfo` (container, tracks, tags, side data, raw JSON kept for COPY AS JSON).

## Owns

- `crates/probe/src/model.rs`, `crates/probe/src/parse.rs`
- `crates/probe/tests/fixtures/*.json` (ffprobe output captured as text)

## Depends on

002

## Parallel with

009, 010, 012, 015, 016, 024, 025, 026, 028, 029.

## Acceptance tests

- `parse_mov_prores_16ch`: Fixture with one video track and one 16-channel track gives the right codec, profile, frame size, rates, channel count and layout.
- `parse_mxf_16_mono`: 16 mono tracks become 16 audio tracks with global channel numbers 1 to 16.
- `parse_missing_fields_are_none`: MKV fixture with no per-track bit rate gives `None`, not zero.
- `parse_vfr_likely`: `r_frame_rate` different from `avg_frame_rate` sets the VFR-likely flag.
- `parse_hdr_side_data`: Mastering display and content light level side data parse into typed values with units.
- `parse_keeps_every_tag`: Every tag in the fixture appears in the tag tree, in file order.
- `parse_rejects_garbage`: Truncated JSON and non-JSON return an error and do not panic.

## Notes

- Until ticket 003 lands, capture fixtures with a Homebrew ffprobe and note its version in the fixture directory.
- Pure code. No process, no file I/O beyond the tests.
