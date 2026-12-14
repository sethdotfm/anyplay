# 013 Probe: packet scan job

## Goal

Run ffprobe over every packet header with no decode, and build the bit rate graph, keyframe interval, exact frame count, exact frame times and the VFR fact, with progress.

## Owns

- `crates/probe/src/scan.rs`
- `crates/probe/tests/packet_scan.rs`
- `crates/probe/tests/fixtures/packets_*.csv`

## Depends on

007, 011, 012

## Parallel with

014, 019 to 023, UI tickets.

## Acceptance tests

- `scan_parse_lines`: Fixture CSV lines parse. Bad lines are counted and skipped.
- `scan_bitrate_buckets`: Packets with known sizes give the right bits for each second for each track.
- `scan_gop_30`: Long. `gop_30.mp4` gives keyframe interval minimum, usual and maximum of 30.
- `scan_prores_all_intra`: Long. `prores422hq.mov` gives keyframe interval 1.
- `scan_exact_frame_count`: Long. Frame count equals the manifest for every video file.
- `scan_vfr_fact`: Long. `vfr.mkv` is VARIABLE. `h264_709.mp4` is CONSTANT.
- `scan_frame_number_lookup`: A time maps to the exact frame number by search in the sorted frame times.
- `scan_progress_and_cancel`: Long. Progress rises from 0 to 100. Cancel in the middle ends the child within 200 ms and keeps partial results out of the final value.

## Notes

- Memory: 8 bytes for each video frame time, and one bucket for each second for each track.
