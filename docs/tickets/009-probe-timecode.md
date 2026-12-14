# 009 Probe: timecode math

## Goal

Convert between playhead time, frame number and timecode, with drop-frame, and find the start timecode in a `MediaInfo`.

## Owns

- `crates/probe/src/timecode.rs`

## Depends on

002

## Parallel with

008, 010 and all other pure-logic tickets.

## Acceptance tests

- `tc_ndf_round_trip`: Frame to timecode to frame is the identity at 23.976, 24, 25, 30, 50 and 60 fps for the first 24 hours (sampled).
- `tc_df_2997_known_values`: Frame 1800 at 29.97 DF is 00:01:00;02. Frame 17982 is 00:10:00;00. Frame 107892 is 01:00:00;00.
- `tc_df_5994_known_values`: The matching values at 59.94 DF.
- `tc_parse_separator`: A semicolon or period before the frames means drop-frame. A colon means non-drop.
- `tc_start_lookup_order`: Timecode track tag wins over video track tag, which wins over container tag.
- `tc_wraps_at_24h`: A timecode past 23:59:59:ff wraps to 00:00:00:00.
- `frame_number_from_time`: `round((t - first) x rate)` with rational rates has no off-by-one at 1001-based rates over 10 hours.

## Notes

- Use rational frame rates. No floating point in the conversions.
