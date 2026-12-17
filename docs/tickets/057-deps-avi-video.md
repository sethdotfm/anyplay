# 057 Show the video of AVI files

## Goal

An AVI file that plays audio with no picture either shows its picture, or shows CANNOT PLAY THIS FILE with the codec name. It never plays sound over a blank picture.

## Problem

An operator reports AVI files that play audio but show no video. `h264.avi` from gen-media plays, so the failing files likely carry a video codec or fourcc that the pinned FFmpeg does not decode (`--disable-everything` keeps only the decoders in `deps/versions.toml`). The reference ffmpeg in Homebrew has every decoder and hides this. Reproduce against the pinned build in `target/deps`.

## Owns

- `deps/versions.toml` (decoders and parsers only)
- `xtask/src/gen_media.rs` (new AVI clips)
- `crates/app/src/session.rs` and `crates/app/src/faults.rs` (the video-decoder check only)
- `crates/player` tests for AVI
- `docs/SPEC.md` section 2 if the codec list grows

## Depends on

Nothing. Rebase after 056 if it merged first.

## Parallel with

All tickets except 056 (shared files).

## Acceptance tests

- `gen_media_makes_avi_set` (xtask unit test): AVI clips for MJPEG, DV, MPEG-4 Part 2 (XVID fourcc), MS-MPEG4 v3 (DIV3), uncompressed (rawvideo BGR24 and UYVY), H.264 and DNxHD, each with PCM audio.
- Long `avi_clips_show_video`: each clip reaches the first video frame with a nonzero frame size from the render context.
- `video_track_without_decoder_is_cannot_play` (app unit test, no media): a header probe that has a video track whose codec is not decodable gives the CANNOT PLAY THIS FILE fault with the codec name, even when the audio plays.
- Long `pinned_ffmpeg_decodes_avi_set`: the pinned ffprobe and ffmpeg decode one frame of each clip.

## Notes

- Ask the operator for `ffprobe -show_streams` output (codec_name, codec_tag_string) of one failing file if the generated set does not reproduce it. Record the answer in the commit body.
- Likely candidates: `mpeg2video` (AVI from DV capture tools), `huffyuv`, `ffvhuff`, `utvideo`, `cinepak`, `indeo`, `wmv`. Add a decoder only when an operator file needs it, and name that need in the commit body with the size change.
