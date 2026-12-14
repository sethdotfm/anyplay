# 017 Meters: filter graph strings

> Transport update from spike 001 (ADR 0004): the tap uses UDP on 127.0.0.1, not a FIFO or named pipe. Read every "pipe" in this ticket as that UDP socket. Exact option strings: `spike/RESULTS.md`.

## Goal

Build the `lavfi-complex` string from the audio track list, and the `af` string from the monitor pair, solo set and mute set.

## Owns

- `crates/meters/src/graph.rs`

## Depends on

001, 002

## Parallel with

all pure-logic tickets.

## Acceptance tests

- `graph_16_mono`: 16 mono tracks give 16 inputs into one amerge, then astats and ametadata with the pipe path escaped.
- `graph_mixed_layouts`: A stereo track and a 5.1 track each get ebur128 before the merge. Mono tracks do not.
- `graph_one_track`: One track needs no amerge.
- `graph_caps_at_32`: Channels past 32 are left out, and the result says how many.
- `pan_monitor_pair`: Pair (3, 4) gives a pan string with c0 from channel 3 and c1 from channel 4.
- `pan_solo_set`: Solo of channels 5 and 9 puts both on both outputs at equal gain, with a level that cannot clip.
- `pan_mute`: A muted channel of the pair gives silence on that side.
- `loudness_source_rule`: Pair inside one stereo or surround track selects the track source. Any other pair selects the pair source.
- `path_escaping`: A Windows pipe path and a path with spaces and colons are escaped for the filter syntax.

## Notes

- Use the exact filter options that the spike recorded.
