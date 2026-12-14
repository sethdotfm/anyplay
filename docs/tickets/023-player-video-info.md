# 023 Player: video values, faults and display options

## Goal

Read what the COLOR and VIDEO tabs need from mpv after the first frame (color values used, HDR values, decoder name, dropped frames, decode errors), and apply the hardware decode, ICC and tone-mapping options.

## Owns

- `crates/player/src/video_info.rs`
- `crates/player/tests/video_info.rs`

## Depends on

007, 010, 019

## Parallel with

020, 021, 022.

## Acceptance tests

- `untagged_file_reports_used_values`: Long. `h264_untagged.mp4` reports the matrix, primaries, transfer and range that mpv used, and the merge from ticket 010 marks them ASSUMED.
- `tagged_file_matches_tags`: Long. `h264_709.mp4` reports BT.709 limited, with no ASSUMED.
- `hdr10_values_from_first_frame`: Long. `hevc10_hdr10.mkv` reports mastering display and MaxCLL equal to the manifest, and the tone-mapped flag.
- `truncated_file_reports_decode_error`: Long. `truncated.mp4` played to its end gives a decode error or read error event, and the core is still destroyable.
- `hwdec_option_applies`: Long, macOS. With hardware decode on, the decoder name contains `videotoolbox`. With it off, it does not.
- `icc_off_by_default`: The options have `icc-profile-auto=no` unless the setting is on.
- `dropped_frame_counter`: The counter reads mpv's frame-drop properties and resets on request.
