# 015 Meters: tap text parser

## Goal

Parse the `ametadata=mode=print` text stream into `TapFrame` values: pts, and for each channel peak and RMS, and for each loudness source M, S, I and true peak.

## Owns

- `crates/meters/src/parse.rs`
- `crates/meters/tests/fixtures/tap_*.txt` (captured output)

## Depends on

002

## Parallel with

all pure-logic tickets.

## Acceptance tests

- `tap_parse_16ch_frame`: A captured frame with 16 channels gives 16 peak and RMS values and the right pts.
- `tap_parse_minus_inf`: `-inf` parses as silence.
- `tap_parse_split_reads`: Feeding the fixture one byte at a time gives the same frames as feeding it whole.
- `tap_parse_r128_keys`: Loudness and true peak keys parse and attach to the right source.
- `tap_parse_skips_unknown_keys`: Unknown keys and damaged lines are skipped and counted, with no panic.
- `tap_parse_fuzz_no_panic`: 10,000 random byte strings do not panic (proptest).

## Notes

- Use the spike's captured files in `spike/media/m*.txt` as the first fixtures.
- The parser allocates nothing for each frame after warm-up.
