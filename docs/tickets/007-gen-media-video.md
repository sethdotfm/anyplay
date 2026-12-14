# 007 Video, color and container test files

## Goal

Add the picture, color tag and container files to the generator.

## Owns

- `xtask/media/video.toml`

## Depends on

006

## Parallel with

any ticket that does not edit `xtask/media/`.

## Acceptance tests

- `gen_media_video_set`: The run creates: `h264_709.mp4` (tagged BT.709 limited), `h264_untagged.mp4` (no color tags), `h264_wrong_tags.mov` (BT.601 content tagged BT.2020), `hevc10_hdr10.mkv` and `.mp4` (PQ, BT.2020, mastering display and MaxCLL side data), `hevc_hlg.mov`, `prores422hq.mov`, `prores_uhd.mov`, `h264.avi`, `h264.mxf`, `vfr.mkv`, `tc_df_2997.mov` (start timecode 10:00:00;00), `tc_ndf_25.mxf` (start 01:00:00:00, reel name), `gop_30.mp4` (fixed keyframe interval 30, constant bitrate target), `truncated.mp4` (cut in the middle of the media data), `not_media.txt`.
- `gen_media_frame_numbers`: `h264_709.mp4` and `prores422hq.mov` burn the frame number into the picture and into a known pixel block, so player tests can read which frame is shown.
- `gen_media_video_manifest`: Each entry records frame count, frame rate, keyframe interval, color tags and timecode for the tests to assert on.
